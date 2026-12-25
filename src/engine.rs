use crate::classify::{
    classify_filename, extract_filename_from_content_disposition, extract_filename_from_url,
};
use crate::limiter::SpeedLimiter;
use crate::model::{
    AppSettings, DownloadStatus, DownloadTask, ProbeResult, ProxyMode, SegmentState, SegmentStatus,
};
use futures_util::StreamExt;
use reqwest::header::{
    ACCEPT_RANGES, CONTENT_DISPOSITION, CONTENT_LENGTH, CONTENT_RANGE, CONTENT_TYPE, COOKIE, RANGE,
    REFERER, RETRY_AFTER, USER_AGENT,
};
use reqwest::{Client, Proxy, StatusCode};
use std::collections::VecDeque;
use std::fs::{self, File, OpenOptions};
#[cfg(unix)]
use std::os::unix::fs::FileExt;
#[cfg(windows)]
use std::os::windows::fs::FileExt;
use std::path::Path;

fn write_at_all(file: &File, buf: &[u8], offset: u64) -> std::io::Result<()> {
    #[cfg(unix)]
    {
        file.write_all_at(buf, offset)
    }
    #[cfg(windows)]
    {
        let mut written = 0usize;
        while written < buf.len() {
            let n = file.seek_write(&buf[written..], offset + written as u64)?;
            if n == 0 {
                return Err(std::io::Error::new(
                    std::io::ErrorKind::WriteZero,
                    "failed to write whole buffer",
                ));
            }
            written += n;
        }
        Ok(())
    }
}

fn replace_file(from: &Path, to: &Path) -> std::io::Result<()> {
    #[cfg(windows)]
    if to.exists() {
        let _ = fs::remove_file(to);
    }
    fs::rename(from, to)
}
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};
use tokio::sync::{mpsc, Mutex};
use tokio::task::JoinSet;
use uuid::Uuid;

const MIN_SEGMENT_SIZE: u64 = 256 * 1024;
const MIN_SPLIT_REMAINING: u64 = 512 * 1024;
/// Max time to wait for a server to answer a segment request before retrying.
const RESPONSE_TIMEOUT: Duration = Duration::from_secs(15);
/// If a connection delivers no data for this long, drop it and reconnect from the same offset.
const STALL_TIMEOUT: Duration = Duration::from_secs(20);
/// Max time for the initial metadata probe (HEAD / Range 0-0).
const PROBE_TIMEOUT: Duration = Duration::from_secs(12);

#[derive(Debug, Clone)]
pub struct ProgressSnapshot {
    pub id: Uuid,
    pub status: DownloadStatus,
    pub total_size: Option<u64>,
    pub downloaded: u64,
    pub resumable: bool,
    pub speed_bps: u64,
    pub status_detail: String,
    pub error_message: Option<String>,
    pub segments: Vec<SegmentState>,
    pub mime_type: Option<String>,
    pub file_name: Option<String>,
}

#[derive(Debug, Clone)]
pub enum EngineEvent {
    Progress(ProgressSnapshot),
    Completed(ProgressSnapshot),
    Paused(ProgressSnapshot),
    Failed(ProgressSnapshot),
}

pub fn build_client(settings: &AppSettings) -> Result<Client, String> {
    let mut builder = Client::builder()
        .user_agent(&settings.user_agent)
        .connect_timeout(Duration::from_secs(20))
        .redirect(reqwest::redirect::Policy::limited(10));

    if settings.proxy_mode != ProxyMode::None && !settings.proxy_host.trim().is_empty() {
        let scheme = match settings.proxy_mode {
            ProxyMode::Http => "http",
            ProxyMode::Socks5 => "socks5h",
            ProxyMode::None => unreachable!(),
        };
        let proxy_url = format!(
            "{}://{}:{}",
            scheme,
            settings.proxy_host.trim(),
            settings.proxy_port
        );
        let mut proxy = Proxy::all(&proxy_url).map_err(|e| format!("Invalid proxy: {e}"))?;
        if !settings.proxy_user.is_empty() {
            proxy = proxy.basic_auth(&settings.proxy_user, &settings.proxy_pass);
        }
        builder = builder.proxy(proxy);
    }

    builder
        .build()
        .map_err(|e| format!("Failed to build HTTP client: {e}"))
}

#[derive(Debug, Clone, Default)]
pub struct RequestHeaders {
    pub referer: Option<String>,
    pub cookies: Option<String>,
    pub user_agent: Option<String>,
    pub auth_user: Option<String>,
    pub auth_password: Option<String>,
}

fn apply_request_headers(
    mut req: reqwest::RequestBuilder,
    headers: &RequestHeaders,
) -> reqwest::RequestBuilder {
    if let Some(r) = headers.referer.as_deref().filter(|s| !s.is_empty()) {
        req = req.header(REFERER, r);
    }
    if let Some(c) = headers.cookies.as_deref().filter(|s| !s.is_empty()) {
        req = req.header(COOKIE, c);
    }
    if let Some(ua) = headers.user_agent.as_deref().filter(|s| !s.is_empty()) {
        req = req.header(USER_AGENT, ua);
    }
    if let Some(user) = headers.auth_user.as_deref().filter(|s| !s.is_empty()) {
        req = req.basic_auth(user, Some(headers.auth_password.as_deref().unwrap_or("")));
    }
    req
}

pub async fn probe_url(
    client: &Client,
    raw_url: &str,
    req_headers: &RequestHeaders,
) -> Result<ProbeResult, String> {
    // Try HEAD first.
    let head_req = apply_request_headers(client.head(raw_url), req_headers);

    let mut final_url = raw_url.to_string();
    let mut total_size: Option<u64> = None;
    let mut resumable = false;
    let mut mime_type: Option<String> = None;
    let mut file_name: Option<String> = None;

    let mut need_range_probe = true;
    if let Ok(resp) = head_req.send().await {
        if resp.status().is_success() {
            final_url = resp.url().to_string();
            let headers = resp.headers();
            if let Some(cd) = headers.get(CONTENT_DISPOSITION).and_then(|v| v.to_str().ok()) {
                file_name = extract_filename_from_content_disposition(cd);
            }
            if let Some(ct) = headers.get(CONTENT_TYPE).and_then(|v| v.to_str().ok()) {
                mime_type = Some(ct.split(';').next().unwrap_or(ct).trim().to_string());
            }
            if let Some(cl) = headers
                .get(CONTENT_LENGTH)
                .and_then(|v| v.to_str().ok())
                .and_then(|s| s.parse::<u64>().ok())
            {
                total_size = Some(cl);
            }
            if let Some(ar) = headers.get(ACCEPT_RANGES).and_then(|v| v.to_str().ok()) {
                if ar.to_ascii_lowercase().contains("bytes") {
                    resumable = true;
                    if total_size.is_some() {
                        need_range_probe = false;
                    }
                }
            }
        }
    }

    // Fallback or verify Range support with GET bytes=0-0.
    if need_range_probe {
        let get_req = apply_request_headers(
            client.get(&final_url).header(RANGE, "bytes=0-0"),
            req_headers,
        );

        let resp = get_req
            .send()
            .await
            .map_err(|e| format!("Connection failed: {e}"))?;
        if !resp.status().is_success() && resp.status() != StatusCode::PARTIAL_CONTENT {
            return Err(format!("HTTP {}", resp.status()));
        }
        final_url = resp.url().to_string();
        let headers = resp.headers();

        if file_name.is_none() {
            if let Some(cd) = headers.get(CONTENT_DISPOSITION).and_then(|v| v.to_str().ok()) {
                file_name = extract_filename_from_content_disposition(cd);
            }
        }
        if mime_type.is_none() {
            if let Some(ct) = headers.get(CONTENT_TYPE).and_then(|v| v.to_str().ok()) {
                mime_type = Some(ct.split(';').next().unwrap_or(ct).trim().to_string());
            }
        }

        if resp.status() == StatusCode::PARTIAL_CONTENT {
            resumable = true;
            if let Some(cr) = headers.get(CONTENT_RANGE).and_then(|v| v.to_str().ok()) {
                total_size = parse_content_range_total(cr).or(total_size);
            }
        } else {
            if let Some(cl) = headers
                .get(CONTENT_LENGTH)
                .and_then(|v| v.to_str().ok())
                .and_then(|s| s.parse::<u64>().ok())
            {
                total_size = Some(cl);
            }
            if let Some(ar) = headers.get(ACCEPT_RANGES).and_then(|v| v.to_str().ok()) {
                if ar.to_ascii_lowercase().contains("bytes") {
                    resumable = true;
                }
            }
        }
    }

    let resolved_name = file_name.unwrap_or_else(|| extract_filename_from_url(&final_url));
    let category = classify_filename(&resolved_name, mime_type.as_deref());

    Ok(ProbeResult {
        final_url,
        file_name: resolved_name,
        total_size,
        resumable,
        mime_type,
        category,
    })
}

pub fn parse_content_range_total(header_val: &str) -> Option<u64> {
    let (_, total_part) = header_val.split_once('/')?;
    let trimmed = total_part.trim();
    if trimmed == "*" {
        return None;
    }
    trimmed.parse::<u64>().ok()
}

pub fn plan_initial_segments(total_size: Option<u64>, resumable: bool, max_conns: usize) -> Vec<SegmentState> {
    let max_conns = max_conns.max(1);
    match (total_size, resumable) {
        (Some(0), _) => vec![SegmentState {
            id: 1,
            start: 0,
            end: Some(0),
            downloaded: 0,
            speed_bps: 0,
            status: SegmentStatus::Done,
        }],
        (Some(total), true) if max_conns > 1 && total >= MIN_SEGMENT_SIZE => {
            let num_segs = max_conns.min((total / MIN_SEGMENT_SIZE).max(1) as usize);
            let base = total / num_segs as u64;
            let rem = total % num_segs as u64;
            let mut cursor = 0u64;
            let mut segs = Vec::with_capacity(num_segs);
            for idx in 0..num_segs {
                let extra = if (idx as u64) < rem { 1 } else { 0 };
                let len = base + extra;
                let end = cursor + len - 1;
                segs.push(SegmentState {
                    id: idx + 1,
                    start: cursor,
                    end: Some(end),
                    downloaded: 0,
                    speed_bps: 0,
                    status: SegmentStatus::Pending,
                });
                cursor = end + 1;
            }
            segs
        }
        (Some(total), _) => vec![SegmentState {
            id: 1,
            start: 0,
            end: Some(total - 1),
            downloaded: 0,
            speed_bps: 0,
            status: SegmentStatus::Pending,
        }],
        (None, _) => vec![SegmentState {
            id: 1,
            start: 0,
            end: None,
            downloaded: 0,
            speed_bps: 0,
            status: SegmentStatus::Pending,
        }],
    }
}

struct SharedState {
    segments: Vec<SegmentState>,
    next_seg_id: usize,
    total_size: Option<u64>,
    resumable: bool,
    mime_type: Option<String>,
    status: DownloadStatus,
    status_detail: String,
    error_message: Option<String>,
}

impl SharedState {
    fn downloaded_total(&self) -> u64 {
        self.segments.iter().map(|s| s.downloaded).sum()
    }

    fn speed_total(&self) -> u64 {
        self.segments
            .iter()
            .filter(|s| matches!(s.status, SegmentStatus::Receiving))
            .map(|s| s.speed_bps)
            .sum()
    }

    fn snapshot(&self, id: Uuid) -> ProgressSnapshot {
        ProgressSnapshot {
            id,
            status: self.status,
            total_size: self.total_size,
            downloaded: self.downloaded_total(),
            resumable: self.resumable,
            speed_bps: self.speed_total(),
            status_detail: self.status_detail.clone(),
            error_message: self.error_message.clone(),
            segments: self.segments.clone(),
            mime_type: self.mime_type.clone(),
            file_name: None,
        }
    }

    /// Splits the largest remaining active segment in half for dynamic work-stealing.
    fn try_split_largest(&mut self) -> Option<usize> {
        if !self.resumable {
            return None;
        }
        let mut best_idx: Option<usize> = None;
        let mut best_rem: u64 = 0;
        for (idx, seg) in self.segments.iter().enumerate() {
            if !matches!(seg.status, SegmentStatus::Receiving | SegmentStatus::Connecting) {
                continue;
            }
            if let Some(rem) = seg.remaining() {
                if rem >= MIN_SPLIT_REMAINING && rem > best_rem {
                    best_rem = rem;
                    best_idx = Some(idx);
                }
            }
        }
        let idx = best_idx?;
        let old_end = self.segments[idx].end?;
        let cur_offset = self.segments[idx].current_offset();
        let half = (old_end - cur_offset + 1) / 2;
        let split_end = cur_offset + half - 1;
        let new_start = split_end + 1;
        if new_start > old_end {
            return None;
        }

        self.segments[idx].end = Some(split_end);
        let new_id = self.next_seg_id;
        self.next_seg_id += 1;
        self.segments.push(SegmentState {
            id: new_id,
            start: new_start,
            end: Some(old_end),
            downloaded: 0,
            speed_bps: 0,
            status: SegmentStatus::Pending,
        });
        Some(self.segments.len() - 1)
    }
}

pub async fn run_download(
    task: DownloadTask,
    settings: AppSettings,
    global_limiter: SpeedLimiter,
    task_limiter: SpeedLimiter,
    cancel_flag: Arc<AtomicBool>,
    event_tx: mpsc::UnboundedSender<EngineEvent>,
) {
    run_download_impl(task, settings, global_limiter, task_limiter, cancel_flag, event_tx, false)
        .await;
}

/// Same as [`run_download`] but skips the extra metadata probe when size & Range support are
/// already verified (e.g. YouTube CDN streams resolved by yt-dlp) — connections start instantly.
pub async fn run_download_prevalidated(
    task: DownloadTask,
    settings: AppSettings,
    global_limiter: SpeedLimiter,
    task_limiter: SpeedLimiter,
    cancel_flag: Arc<AtomicBool>,
    event_tx: mpsc::UnboundedSender<EngineEvent>,
) {
    run_download_impl(task, settings, global_limiter, task_limiter, cancel_flag, event_tx, true)
        .await;
}

async fn run_download_impl(
    task: DownloadTask,
    settings: AppSettings,
    global_limiter: SpeedLimiter,
    task_limiter: SpeedLimiter,
    cancel_flag: Arc<AtomicBool>,
    event_tx: mpsc::UnboundedSender<EngineEvent>,
    skip_probe: bool,
) {
    let task_id = task.id;
    let client = match build_client(&settings) {
        Ok(c) => c,
        Err(err) => {
            let _ = event_tx.send(EngineEvent::Failed(ProgressSnapshot {
                id: task_id,
                status: DownloadStatus::Error,
                total_size: task.total_size,
                downloaded: task.downloaded,
                resumable: task.resumable,
                speed_bps: 0,
                status_detail: "Error".to_string(),
                error_message: Some(err),
                segments: task.segments,
                mime_type: task.mime_type,
                file_name: None,
            }));
            return;
        }
    };

    let mut total_size = task.total_size;
    let mut resumable = task.resumable;
    let mut mime_type = task.mime_type.clone();
    let mut target_url = task.url.clone();

    let req_headers = RequestHeaders {
        referer: task.referer.clone(),
        cookies: task.cookies.clone(),
        user_agent: task.user_agent.clone(),
        auth_user: task.auth_user.clone(),
        auth_password: task.auth_password.clone(),
    };

    // Emit initial Connecting state
    let initial_shared = SharedState {
        segments: task.segments.clone(),
        next_seg_id: task.segments.iter().map(|s| s.id).max().unwrap_or(0) + 1,
        total_size,
        resumable,
        mime_type: mime_type.clone(),
        status: DownloadStatus::Connecting,
        status_detail: "Connecting...".to_string(),
        error_message: None,
    };
    let _ = event_tx.send(EngineEvent::Progress(initial_shared.snapshot(task_id)));

    // Probe if metadata missing or fresh start (bounded so a slow server can't freeze "Connecting")
    let need_probe = total_size.is_none() || (task.segments.is_empty() && !skip_probe);
    if need_probe {
        let probe_res =
            match tokio::time::timeout(PROBE_TIMEOUT, probe_url(&client, &task.url, &req_headers))
                .await
            {
                Ok(r) => r,
                Err(_) => Err("Server did not respond in time".to_string()),
            };
        match probe_res {
            Ok(probe) => {
                target_url = probe.final_url;
                total_size = probe.total_size;
                resumable = probe.resumable;
                mime_type = probe.mime_type;
            }
            Err(_) if total_size.is_some() && resumable => {
                // Size & resume support already known — start connections right away; workers retry.
            }
            Err(err) => {
                let mut fail_snap = initial_shared.snapshot(task_id);
                fail_snap.status = DownloadStatus::Error;
                fail_snap.error_message = Some(err);
                fail_snap.status_detail = "Connection failed".to_string();
                let _ = event_tx.send(EngineEvent::Failed(fail_snap));
                return;
            }
        }
    }

    if cancel_flag.load(Ordering::Relaxed) {
        let mut paused = initial_shared.snapshot(task_id);
        paused.status = DownloadStatus::Paused;
        paused.total_size = total_size;
        paused.resumable = resumable;
        paused.mime_type = mime_type;
        let _ = event_tx.send(EngineEvent::Paused(paused));
        return;
    }

    // Prepare save directory and part file
    if let Err(e) = fs::create_dir_all(&task.save_dir) {
        let mut fail_snap = initial_shared.snapshot(task_id);
        fail_snap.status = DownloadStatus::Error;
        fail_snap.error_message = Some(format!("Cannot create folder: {e}"));
        let _ = event_tx.send(EngineEvent::Failed(fail_snap));
        return;
    }

    let part_path = task.part_path();
    let final_path = task.final_path();

    let file = match OpenOptions::new()
        .read(true)
        .write(true)
        .create(true)
        .truncate(false)
        .open(&part_path)
    {
        Ok(f) => f,
        Err(e) => {
            let mut fail_snap = initial_shared.snapshot(task_id);
            fail_snap.status = DownloadStatus::Error;
            fail_snap.error_message = Some(format!("Cannot open temp file: {e}"));
            let _ = event_tx.send(EngineEvent::Failed(fail_snap));
            return;
        }
    };

    if let Some(total) = total_size {
        if let Ok(meta) = file.metadata() {
            if meta.len() < total {
                if let Err(e) = file.set_len(total) {
                    let mut fail_snap = initial_shared.snapshot(task_id);
                    fail_snap.status = DownloadStatus::Error;
                    fail_snap.error_message = Some(format!("Disk preallocation failed: {e}"));
                    let _ = event_tx.send(EngineEvent::Failed(fail_snap));
                    return;
                }
            }
        }
    }

    let max_conns = if resumable && total_size.is_some() {
        task.max_connections.max(1)
    } else {
        1
    };

    let mut segments = if !task.segments.is_empty() && resumable {
        task.segments.clone()
    } else {
        // Non-resumable download restarts cleanly from byte 0
        if !resumable {
            let _ = file.set_len(0);
        }
        plan_initial_segments(total_size, resumable, max_conns)
    };

    for seg in &mut segments {
        if seg.is_complete() {
            seg.status = SegmentStatus::Done;
        } else {
            seg.status = SegmentStatus::Pending;
        }
        seg.speed_bps = 0;
    }

    // Handle zero-byte file directly
    if total_size == Some(0) {
        let _ = file.sync_all();
        drop(file);
        let _ = replace_file(&part_path, &final_path);
        let snap = ProgressSnapshot {
            id: task_id,
            status: DownloadStatus::Complete,
            total_size: Some(0),
            downloaded: 0,
            resumable,
            speed_bps: 0,
            status_detail: "Complete".to_string(),
            error_message: None,
            segments,
            mime_type,
            file_name: None,
        };
        let _ = event_tx.send(EngineEvent::Completed(snap));
        return;
    }

    let shared = Arc::new(Mutex::new(SharedState {
        next_seg_id: segments.iter().map(|s| s.id).max().unwrap_or(0) + 1,
        segments,
        total_size,
        resumable,
        mime_type,
        status: DownloadStatus::Downloading,
        status_detail: "Receiving data...".to_string(),
        error_message: None,
    }));
    let file = Arc::new(file);

    // Spawn throttled snapshot reporter
    let reporter_done = Arc::new(AtomicBool::new(false));
    let reporter_shared = shared.clone();
    let reporter_tx = event_tx.clone();
    let reporter_flag = reporter_done.clone();
    let reporter_handle = tokio::spawn(async move {
        let mut ticker = tokio::time::interval(Duration::from_millis(120));
        loop {
            ticker.tick().await;
            if reporter_flag.load(Ordering::Relaxed) {
                break;
            }
            let snap = reporter_shared.lock().await.snapshot(task_id);
            let _ = reporter_tx.send(EngineEvent::Progress(snap));
        }
    });

    let effective_max_conns = Arc::new(AtomicUsize::new(max_conns.max(1)));
    let active_workers = Arc::new(AtomicUsize::new(0));
    let mut queued_segments: VecDeque<usize> = VecDeque::new();
    let mut join_set: JoinSet<Result<WorkerOutcome, String>> = JoinSet::new();
    let pending_indices: Vec<usize> = {
        let guard = shared.lock().await;
        guard
            .segments
            .iter()
            .enumerate()
            .filter(|(_, s)| !s.is_complete())
            .map(|(i, _)| i)
            .collect()
    };

    for (pos, seg_idx) in pending_indices.into_iter().enumerate() {
        spawn_segment_worker(
            &mut join_set,
            seg_idx,
            Duration::from_millis((pos as u64) * 50),
            client.clone(),
            target_url.clone(),
            req_headers.clone(),
            settings.retry_attempts,
            global_limiter.clone(),
            task_limiter.clone(),
            cancel_flag.clone(),
            shared.clone(),
            file.clone(),
            effective_max_conns.clone(),
            active_workers.clone(),
        );
    }

    let mut fatal_error: Option<String> = None;

    while let Some(res) = join_set.join_next().await {
        match res {
            Ok(Ok(WorkerOutcome::Done)) => {
                if !cancel_flag.load(Ordering::Relaxed) && fatal_error.is_none() {
                    // First drain segments queued due to HTTP 429 rate limits before splitting further
                    while join_set.len() < effective_max_conns.load(Ordering::Relaxed) {
                        if let Some(next_idx) = queued_segments.pop_front() {
                            spawn_segment_worker(
                                &mut join_set,
                                next_idx,
                                Duration::from_millis(80),
                                client.clone(),
                                target_url.clone(),
                                req_headers.clone(),
                                settings.retry_attempts,
                                global_limiter.clone(),
                                task_limiter.clone(),
                                cancel_flag.clone(),
                                shared.clone(),
                                file.clone(),
                                effective_max_conns.clone(),
                                active_workers.clone(),
                            );
                        } else if let Some(idx) = shared.lock().await.try_split_largest() {
                            spawn_segment_worker(
                                &mut join_set,
                                idx,
                                Duration::from_millis(0),
                                client.clone(),
                                target_url.clone(),
                                req_headers.clone(),
                                settings.retry_attempts,
                                global_limiter.clone(),
                                task_limiter.clone(),
                                cancel_flag.clone(),
                                shared.clone(),
                                file.clone(),
                                effective_max_conns.clone(),
                                active_workers.clone(),
                            );
                        } else {
                            break;
                        }
                    }
                }
            }
            Ok(Ok(WorkerOutcome::RateLimited(seg_idx))) => {
                if !cancel_flag.load(Ordering::Relaxed) && fatal_error.is_none() {
                    // Park segment in queue; healthy workers will finish and hand their slot over!
                    queued_segments.push_back(seg_idx);
                    if join_set.is_empty() {
                        if let Some(next_idx) = queued_segments.pop_front() {
                            spawn_segment_worker(
                                &mut join_set,
                                next_idx,
                                Duration::from_millis(1200),
                                client.clone(),
                                target_url.clone(),
                                req_headers.clone(),
                                settings.retry_attempts,
                                global_limiter.clone(),
                                task_limiter.clone(),
                                cancel_flag.clone(),
                                shared.clone(),
                                file.clone(),
                                effective_max_conns.clone(),
                                active_workers.clone(),
                            );
                        }
                    }
                }
            }
            Ok(Err(err)) => {
                if !cancel_flag.load(Ordering::Relaxed) {
                    fatal_error = Some(err);
                    cancel_flag.store(true, Ordering::Relaxed);
                }
            }
            Err(join_err) => {
                if !cancel_flag.load(Ordering::Relaxed) {
                    fatal_error = Some(format!("Worker panicked: {join_err}"));
                    cancel_flag.store(true, Ordering::Relaxed);
                }
            }
        }
    }

    reporter_done.store(true, Ordering::Relaxed);
    let _ = reporter_handle.await;
    let _ = file.sync_all();

    let mut final_guard = shared.lock().await;
    for seg in &mut final_guard.segments {
        seg.speed_bps = 0;
    }

    if let Some(err) = fatal_error {
        final_guard.status = DownloadStatus::Error;
        final_guard.error_message = Some(err);
        final_guard.status_detail = "Error".to_string();
        let snap = final_guard.snapshot(task_id);
        let _ = event_tx.send(EngineEvent::Failed(snap));
        return;
    }

    if cancel_flag.load(Ordering::Relaxed) {
        final_guard.status = DownloadStatus::Paused;
        final_guard.status_detail = "Paused".to_string();
        for seg in &mut final_guard.segments {
            if !seg.is_complete() {
                seg.status = SegmentStatus::Paused;
            }
        }
        let snap = final_guard.snapshot(task_id);
        let _ = event_tx.send(EngineEvent::Paused(snap));
        return;
    }

    // Verify completion
    let all_done = final_guard.segments.iter().all(|s| s.is_complete());
    if all_done {
        let dl_total = final_guard.downloaded_total();
        if final_guard.total_size.is_none() {
            final_guard.total_size = Some(dl_total);
        }
        drop(final_guard);
        drop(file);

        if let Err(e) = replace_file(&part_path, &final_path) {
            let mut g = shared.lock().await;
            g.status = DownloadStatus::Error;
            g.error_message = Some(format!("Failed to finalize file: {e}"));
            let _ = event_tx.send(EngineEvent::Failed(g.snapshot(task_id)));
            return;
        }

        let mut g = shared.lock().await;
        g.status = DownloadStatus::Complete;
        g.status_detail = "Complete".to_string();
        let _ = event_tx.send(EngineEvent::Completed(g.snapshot(task_id)));
    } else {
        final_guard.status = DownloadStatus::Error;
        final_guard.error_message = Some("Download ended prematurely".to_string());
        let snap = final_guard.snapshot(task_id);
        let _ = event_tx.send(EngineEvent::Failed(snap));
    }
}

enum WorkerOutcome {
    Done,
    RateLimited(usize),
}

struct ActiveWorkerGuard(Arc<AtomicUsize>);
impl Drop for ActiveWorkerGuard {
    fn drop(&mut self) {
        self.0.fetch_sub(1, Ordering::AcqRel);
    }
}

fn step_down_concurrency(effective_max: &AtomicUsize) -> usize {
    let mut cur = effective_max.load(Ordering::Relaxed);
    while cur > 1 {
        let next = (cur / 2).max(1);
        match effective_max.compare_exchange(cur, next, Ordering::AcqRel, Ordering::Relaxed) {
            Ok(_) => return next,
            Err(actual) => cur = actual,
        }
    }
    1
}

#[allow(clippy::too_many_arguments)]
fn spawn_segment_worker(
    join_set: &mut JoinSet<Result<WorkerOutcome, String>>,
    seg_idx: usize,
    initial_delay: Duration,
    client: Client,
    url: String,
    req_headers: RequestHeaders,
    retry_attempts: u32,
    global_limiter: SpeedLimiter,
    task_limiter: SpeedLimiter,
    cancel_flag: Arc<AtomicBool>,
    shared: Arc<Mutex<SharedState>>,
    file: Arc<File>,
    effective_max_conns: Arc<AtomicUsize>,
    active_workers: Arc<AtomicUsize>,
) {
    active_workers.fetch_add(1, Ordering::AcqRel);
    join_set.spawn(async move {
        let _active_guard = ActiveWorkerGuard(active_workers.clone());
        if !initial_delay.is_zero() {
            tokio::time::sleep(initial_delay).await;
        }
        let max_retries = retry_attempts.max(1);
        let mut attempt = 0u32;

        loop {
            if cancel_flag.load(Ordering::Relaxed) {
                return Ok(WorkerOutcome::Done);
            }

            let (start_offset, target_end, use_range) = {
                let mut g = shared.lock().await;
                let resumable = g.resumable;
                let seg = &mut g.segments[seg_idx];
                if seg.is_complete() {
                    seg.status = SegmentStatus::Done;
                    seg.speed_bps = 0;
                    return Ok(WorkerOutcome::Done);
                }
                seg.status = SegmentStatus::Connecting;
                seg.speed_bps = 0;
                (seg.current_offset(), seg.end, resumable && seg.end.is_some())
            };

            let mut req = apply_request_headers(client.get(&url), &req_headers);
            if use_range {
                if let Some(end) = target_end {
                    req = req.header(RANGE, format!("bytes={start_offset}-{end}"));
                }
            }

            let send_res = match tokio::time::timeout(RESPONSE_TIMEOUT, req.send()).await {
                Ok(r) => r.map_err(|e| format!("{e}")),
                Err(_) => Err("No response from server — retrying".to_string()),
            };
            let resp = match send_res {
                Ok(r) => r,
                Err(msg) => {
                    attempt += 1;
                    if cancel_flag.load(Ordering::Relaxed) {
                        return Ok(WorkerOutcome::Done);
                    }
                    let mut g = shared.lock().await;
                    g.segments[seg_idx].status = SegmentStatus::Error(msg.clone());
                    g.segments[seg_idx].speed_bps = 0;
                    drop(g);
                    if attempt >= max_retries {
                        return Err(msg);
                    }
                    tokio::time::sleep(Duration::from_millis((500u64 << attempt.min(4)).min(8000)))
                        .await;
                    continue;
                }
            };

            let status = resp.status();
            if use_range && start_offset > 0 && status == StatusCode::OK {
                let msg = "Server ignored Range header (HTTP 200 OK)".to_string();
                let mut g = shared.lock().await;
                g.segments[seg_idx].status = SegmentStatus::Error(msg.clone());
                return Err(msg);
            }
            if status == StatusCode::TOO_MANY_REQUESTS || status == StatusCode::SERVICE_UNAVAILABLE
            {
                let retry_after_secs = resp
                    .headers()
                    .get(RETRY_AFTER)
                    .and_then(|v| v.to_str().ok())
                    .and_then(|s| s.trim().parse::<u64>().ok())
                    .map(|s| s.min(15));
                let new_cap = step_down_concurrency(&effective_max_conns);
                let running_now = active_workers.load(Ordering::Acquire);

                // If other healthy connections are already downloading, yield this slot and queue
                // this segment cleanly so the whole download keeps flowing instead of crashing!
                if running_now > 1 && running_now > new_cap {
                    let mut g = shared.lock().await;
                    g.segments[seg_idx].status = SegmentStatus::Pending;
                    g.segments[seg_idx].speed_bps = 0;
                    g.status_detail = format!(
                        "Rate limited — auto-reduced to {new_cap} connection(s)"
                    );
                    return Ok(WorkerOutcome::RateLimited(seg_idx));
                }

                attempt += 1;
                if attempt >= max_retries {
                    if running_now > 1 {
                        let mut g = shared.lock().await;
                        g.segments[seg_idx].status = SegmentStatus::Pending;
                        g.segments[seg_idx].speed_bps = 0;
                        return Ok(WorkerOutcome::RateLimited(seg_idx));
                    }
                    let msg = format!("HTTP {status}");
                    let mut g = shared.lock().await;
                    g.segments[seg_idx].status = SegmentStatus::Error(msg.clone());
                    return Err(msg);
                }

                let wait = retry_after_secs
                    .map(Duration::from_secs)
                    .unwrap_or_else(|| Duration::from_millis((1500u64 << attempt.min(3)).min(8000)));
                {
                    let mut g = shared.lock().await;
                    g.segments[seg_idx].status = SegmentStatus::Pending;
                    g.segments[seg_idx].speed_bps = 0;
                }
                tokio::time::sleep(wait).await;
                continue;
            }
            if !status.is_success() && status != StatusCode::PARTIAL_CONTENT {
                attempt += 1;
                let msg = format!("HTTP {status}");
                let mut g = shared.lock().await;
                g.segments[seg_idx].status = SegmentStatus::Error(msg.clone());
                drop(g);
                if status.is_client_error() {
                    return Err(msg);
                }
                if attempt >= max_retries {
                    return Err(msg);
                }
                tokio::time::sleep(Duration::from_millis((500u64 << attempt.min(4)).min(8000)))
                    .await;
                continue;
            }

            // Reset retry counter once connection succeeded
            attempt = 0;
            {
                let mut g = shared.lock().await;
                g.segments[seg_idx].status = SegmentStatus::Receiving;
                g.status = DownloadStatus::Downloading;
                g.status_detail = "Receiving data...".to_string();
            }

            let mut stream = resp.bytes_stream();
            let mut window_start = Instant::now();
            let mut window_bytes = 0u64;
            let mut last_data = Instant::now();
            let stream_err: Option<String>;

            loop {
                if cancel_flag.load(Ordering::Relaxed) {
                    return Ok(WorkerOutcome::Done);
                }

                let next = tokio::select! {
                    item = stream.next() => item,
                    _ = tokio::time::sleep(Duration::from_millis(250)) => {
                        if cancel_flag.load(Ordering::Relaxed) {
                            return Ok(WorkerOutcome::Done);
                        }
                        // Frozen connection: drop it and reconnect from the current offset
                        if last_data.elapsed() >= STALL_TIMEOUT {
                            stream_err = Some("Connection stalled — reconnecting".to_string());
                            break;
                        }
                        // Decay speed if stalled
                        let elapsed = window_start.elapsed().as_secs_f64();
                        if elapsed >= 0.75 {
                            let bps = (window_bytes as f64 / elapsed) as u64;
                            let mut g = shared.lock().await;
                            g.segments[seg_idx].speed_bps = bps;
                            window_start = Instant::now();
                            window_bytes = 0;
                        }
                        continue;
                    }
                };

                match next {
                    Some(Ok(chunk)) => {
                        if chunk.is_empty() {
                            continue;
                        }
                        global_limiter.acquire(chunk.len()).await;
                        task_limiter.acquire(chunk.len()).await;
                        last_data = Instant::now();
                        if cancel_flag.load(Ordering::Relaxed) {
                            return Ok(WorkerOutcome::Done);
                        }

                        // Check current dynamic boundary under lock before writing.
                        let (write_offset, write_len, reached_end) = {
                            let g = shared.lock().await;
                            let seg = &g.segments[seg_idx];
                            let offset = seg.current_offset();
                            if let Some(end) = seg.end {
                                if offset > end {
                                    (offset, 0, true)
                                } else {
                                    let allowed = (end - offset + 1).min(chunk.len() as u64) as usize;
                                    let done = offset + allowed as u64 > end;
                                    (offset, allowed, done)
                                }
                            } else {
                                (offset, chunk.len(), false)
                            }
                        };

                        if write_len > 0 {
                            if let Err(e) = write_at_all(&file, &chunk[..write_len], write_offset) {
                                let msg = format!("Disk write error: {e}");
                                let mut g = shared.lock().await;
                                g.segments[seg_idx].status = SegmentStatus::Error(msg.clone());
                                return Err(msg);
                            }

                            window_bytes += write_len as u64;
                            let elapsed = window_start.elapsed().as_secs_f64();
                            let new_speed = if elapsed >= 0.25 {
                                let s = (window_bytes as f64 / elapsed) as u64;
                                window_start = Instant::now();
                                window_bytes = 0;
                                Some(s)
                            } else {
                                None
                            };

                            let mut g = shared.lock().await;
                            let seg = &mut g.segments[seg_idx];
                            seg.downloaded += write_len as u64;
                            if let Some(s) = new_speed {
                                seg.speed_bps = s;
                            }
                            if reached_end {
                                seg.status = SegmentStatus::Done;
                                seg.speed_bps = 0;
                            }
                        } else if reached_end {
                            let mut g = shared.lock().await;
                            g.segments[seg_idx].status = SegmentStatus::Done;
                            g.segments[seg_idx].speed_bps = 0;
                        }

                        if reached_end {
                            return Ok(WorkerOutcome::Done);
                        }
                    }
                    Some(Err(e)) => {
                        stream_err = Some(format!("{e}"));
                        break;
                    }
                    None => {
                        // EOF reached
                        let mut g = shared.lock().await;
                        let seg = &mut g.segments[seg_idx];
                        if seg.end.is_none() || seg.is_complete() {
                            seg.status = SegmentStatus::Done;
                            seg.speed_bps = 0;
                            return Ok(WorkerOutcome::Done);
                        }
                        stream_err = Some("Connection closed early".to_string());
                        break;
                    }
                }
            }

            if let Some(msg) = stream_err {
                attempt += 1;
                let mut g = shared.lock().await;
                g.segments[seg_idx].status = SegmentStatus::Error(msg.clone());
                g.segments[seg_idx].speed_bps = 0;
                drop(g);
                if attempt >= max_retries || cancel_flag.load(Ordering::Relaxed) {
                    return if cancel_flag.load(Ordering::Relaxed) {
                        Ok(WorkerOutcome::Done)
                    } else {
                        Err(msg)
                    };
                }
                tokio::time::sleep(Duration::from_millis((500u64 << attempt.min(4)).min(8000)))
                    .await;
            }
        }
    });
}
