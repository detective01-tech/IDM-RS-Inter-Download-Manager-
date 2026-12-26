use crate::engine::{
    build_client, probe_url, run_download, EngineEvent, ProgressSnapshot, RequestHeaders,
};
use crate::limiter::SpeedLimiter;
use crate::media::run_media_download;
use crate::model::{
    AppSettings, Category, CompletionAction, DownloadStatus, DownloadTask, MediaFormat,
    PersistedState, ProbeResult,
};
use crate::storage::{load_state, save_state};
use chrono::Local;
use std::collections::HashMap;
use std::fs;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};
use tokio::runtime::Runtime;
use tokio::sync::mpsc;
use uuid::Uuid;

struct ActiveHandle {
    cancel: Arc<AtomicBool>,
    limiter: SpeedLimiter,
}

pub enum UiProbeEvent {
    Done(Result<ProbeResult, String>),
}

pub struct DownloadManager {
    pub rt: Arc<Runtime>,
    pub tasks: Vec<DownloadTask>,
    pub settings: AppSettings,
    pub global_limiter: SpeedLimiter,
    active: HashMap<Uuid, ActiveHandle>,
    event_tx: mpsc::UnboundedSender<EngineEvent>,
    event_rx: mpsc::UnboundedReceiver<EngineEvent>,
    persist_tx: std::sync::mpsc::SyncSender<PersistedState>,
    last_persist: Instant,
    dirty: bool,
}

impl DownloadManager {
    pub fn new(rt: Arc<Runtime>) -> Self {
        let mut persisted = load_state();
        // Reset any previously active downloads to Paused on startup and clear stale popup flags.
        for task in &mut persisted.tasks {
            if task.status.is_active() {
                task.status = DownloadStatus::Paused;
            }
            task.show_progress_window = false;
            task.speed_bps = 0;
            task.status_detail.clear();
        }

        let global_limiter = SpeedLimiter::new(
            persisted.settings.speed_limiter_enabled,
            persisted.settings.speed_limit_kbps,
        );
        let (event_tx, event_rx) = mpsc::unbounded_channel();

        // Offload state serialization + disk I/O to a background thread so UI never stalls.
        let (persist_tx, persist_rx) = std::sync::mpsc::sync_channel::<PersistedState>(4);
        let _ = std::thread::Builder::new()
            .name("idm-rs-persist".to_string())
            .spawn(move || {
                while let Ok(mut latest) = persist_rx.recv() {
                    // Drain any queued newer snapshots to avoid redundant writes
                    while let Ok(newer) = persist_rx.try_recv() {
                        latest = newer;
                    }
                    let _ = save_state(&latest);
                }
            });

        Self {
            rt,
            tasks: persisted.tasks,
            settings: persisted.settings,
            global_limiter,
            active: HashMap::new(),
            event_tx,
            event_rx,
            persist_tx,
            last_persist: Instant::now(),
            dirty: false,
        }
    }

    pub fn probe_async(
        &self,
        url: String,
        headers: RequestHeaders,
        tx: mpsc::UnboundedSender<UiProbeEvent>,
    ) {
        let settings = self.settings.clone();
        self.rt.spawn(async move {
            let res = match build_client(&settings) {
                Ok(client) => probe_url(&client, &url, &headers).await,
                Err(e) => Err(e),
            };
            let _ = tx.send(UiProbeEvent::Done(res));
        });
    }

    #[allow(clippy::too_many_arguments)]
    pub fn add_task(
        &mut self,
        url: String,
        file_name: String,
        save_dir: PathBuf,
        category: Category,
        description: String,
        probe: Option<ProbeResult>,
        referer: Option<String>,
        cookies: Option<String>,
        user_agent: Option<String>,
        media_format: Option<MediaFormat>,
        auth_user: Option<String>,
        auth_password: Option<String>,
        start_now: bool,
    ) -> Uuid {
        let now = Local::now();
        let (total_size, resumable, mime_type, etag, last_modified) = match probe {
            Some(p) => (p.total_size, p.resumable, p.mime_type, p.etag, p.last_modified),
            None => (None, true, None, None, None),
        };

        let id = Uuid::new_v4();
        let task = DownloadTask {
            id,
            url,
            file_name,
            save_dir: save_dir.clone(),
            category,
            description,
            total_size,
            downloaded: 0,
            resumable,
            status: if start_now {
                DownloadStatus::Queued
            } else {
                DownloadStatus::Paused
            },
            error_message: None,
            last_try: now,
            created_at: now,
            max_connections: self.settings.default_max_connections.max(1),
            segments: Vec::new(),
            mime_type,
            etag,
            last_modified,
            referer,
            cookies,
            user_agent,
            media_format,
            auth_user,
            auth_password,
            per_task_limit_enabled: false,
            per_task_limit_kbps: 512,
            on_complete: CompletionAction::Nothing,
            show_progress_window: start_now && self.settings.show_progress_on_start,
            speed_bps: 0,
            status_detail: String::new(),
        };

        if self.settings.remember_last_category_path {
            self.settings.category_dirs.insert(category, save_dir);
        }

        self.tasks.insert(0, task);
        self.dirty = true;
        self.persist_async();

        if start_now {
            self.start_task(id);
        }
        id
    }

    pub fn start_task(&mut self, id: Uuid) {
        if self.active.contains_key(&id) {
            return;
        }
        let Some(idx) = self.tasks.iter().position(|t| t.id == id) else {
            return;
        };
        if self.tasks[idx].status == DownloadStatus::Complete {
            return;
        }

        self.tasks[idx].status = DownloadStatus::Connecting;
        self.tasks[idx].error_message = None;
        self.tasks[idx].last_try = Local::now();
        self.tasks[idx].status_detail = "Connecting...".to_string();
        let task_clone = self.tasks[idx].clone();

        let cancel = Arc::new(AtomicBool::new(false));
        let limiter = SpeedLimiter::new(
            task_clone.per_task_limit_enabled,
            task_clone.per_task_limit_kbps,
        );
        self.active.insert(
            id,
            ActiveHandle {
                cancel: cancel.clone(),
                limiter: limiter.clone(),
            },
        );

        let settings = self.settings.clone();
        let global_limiter = self.global_limiter.clone();
        let tx = self.event_tx.clone();
        self.rt.spawn(async move {
            if task_clone.media_format.is_some() {
                run_media_download(task_clone, settings, global_limiter, limiter, cancel, tx).await;
            } else {
                run_download(task_clone, settings, global_limiter, limiter, cancel, tx).await;
            }
        });
        self.dirty = true;
    }

    pub fn pause_task(&mut self, id: Uuid) {
        if let Some(handle) = self.active.get(&id) {
            handle.cancel.store(true, Ordering::Relaxed);
        } else if let Some(task) = self.tasks.iter_mut().find(|t| t.id == id) {
            if task.status == DownloadStatus::Queued || task.status.is_active() {
                task.status = DownloadStatus::Paused;
                task.speed_bps = 0;
                self.dirty = true;
            }
        }
    }

    pub fn pause_all(&mut self) {
        for handle in self.active.values() {
            handle.cancel.store(true, Ordering::Relaxed);
        }
        for task in &mut self.tasks {
            if task.status == DownloadStatus::Queued {
                task.status = DownloadStatus::Paused;
                self.dirty = true;
            }
        }
    }

    pub fn start_queue(&mut self) {
        let mut running = self.active.len();
        let max_c = self.settings.max_concurrent_downloads.max(1);
        let ids: Vec<Uuid> = self
            .tasks
            .iter()
            .filter(|t| matches!(t.status, DownloadStatus::Queued | DownloadStatus::Paused))
            .map(|t| t.id)
            .collect();
        for id in ids {
            if running >= max_c {
                break;
            }
            self.start_task(id);
            running += 1;
        }
    }

    pub fn redownload_task(&mut self, id: Uuid) {
        self.pause_task(id);
        if let Some(task) = self.tasks.iter_mut().find(|t| t.id == id) {
            let _ = fs::remove_file(task.part_path());
            task.downloaded = 0;
            task.segments.clear();
            task.error_message = None;
            task.status = DownloadStatus::Paused;
        }
        self.active.remove(&id);
        self.start_task(id);
    }

    pub fn remove_task(&mut self, id: Uuid, delete_file_from_disk: bool) {
        if let Some(handle) = self.active.remove(&id) {
            handle.cancel.store(true, Ordering::Relaxed);
        }
        if let Some(pos) = self.tasks.iter().position(|t| t.id == id) {
            let removed = self.tasks.remove(pos);
            if delete_file_from_disk {
                let _ = fs::remove_file(removed.final_path());
                let _ = fs::remove_file(removed.part_path());
            } else if removed.status != DownloadStatus::Complete {
                let _ = fs::remove_file(removed.part_path());
            }
            self.dirty = true;
            self.persist_async();
        }
    }

    pub fn delete_completed(&mut self) {
        let before = self.tasks.len();
        self.tasks.retain(|t| t.status != DownloadStatus::Complete);
        if self.tasks.len() != before {
            self.dirty = true;
            self.persist_async();
        }
    }

    pub fn update_global_speed_limit(&mut self, enabled: bool, limit_kbps: u64) {
        self.settings.speed_limiter_enabled = enabled;
        self.settings.speed_limit_kbps = limit_kbps.max(1);
        self.global_limiter.update(enabled, self.settings.speed_limit_kbps);
        self.dirty = true;
        self.persist_async();
    }

    pub fn update_task_speed_limit(&mut self, id: Uuid, enabled: bool, limit_kbps: u64) {
        let clamped = limit_kbps.max(1);
        if let Some(task) = self.tasks.iter_mut().find(|t| t.id == id) {
            task.per_task_limit_enabled = enabled;
            task.per_task_limit_kbps = clamped;
            self.dirty = true;
        }
        if let Some(handle) = self.active.get(&id) {
            handle.limiter.update(enabled, clamped);
        }
    }

    pub fn poll_events(&mut self) -> Vec<Uuid> {
        let mut newly_completed = Vec::new();
        while let Ok(ev) = self.event_rx.try_recv() {
            match ev {
                EngineEvent::Metadata {
                    id,
                    etag,
                    last_modified,
                } => {
                    if let Some(task) = self.tasks.iter_mut().find(|t| t.id == id) {
                        if etag.is_some() {
                            task.etag = etag;
                        }
                        if last_modified.is_some() {
                            task.last_modified = last_modified;
                        }
                        self.dirty = true;
                    }
                }
                EngineEvent::Progress(snap) => {
                    self.apply_snapshot(snap);
                }
                EngineEvent::Completed(snap) => {
                    let id = snap.id;
                    self.active.remove(&id);
                    self.apply_snapshot(snap);
                    if let Some(task) = self.tasks.iter_mut().find(|t| t.id == id) {
                        task.show_progress_window = false;
                        match task.on_complete {
                            CompletionAction::Nothing => {}
                            CompletionAction::OpenFile => {
                                let _ = open::that_detached(task.final_path());
                            }
                            CompletionAction::OpenFolder => {
                                let _ = open::that_detached(&task.save_dir);
                            }
                        }
                    }
                    newly_completed.push(id);
                    self.dirty = true;
                    self.persist_async();
                }
                EngineEvent::Paused(snap) => {
                    let id = snap.id;
                    self.active.remove(&id);
                    self.apply_snapshot(snap);
                    self.dirty = true;
                    self.persist_async();
                }
                EngineEvent::Failed(snap) => {
                    let id = snap.id;
                    self.active.remove(&id);
                    self.apply_snapshot(snap);
                    self.dirty = true;
                    self.persist_async();
                }
            }
        }

        if self.dirty && self.last_persist.elapsed() >= Duration::from_secs(6) {
            self.persist_async();
        }
        newly_completed
    }

    fn apply_snapshot(&mut self, snap: ProgressSnapshot) {
        if let Some(task) = self.tasks.iter_mut().find(|t| t.id == snap.id) {
            task.status = snap.status;
            task.total_size = snap.total_size.or(task.total_size);
            task.downloaded = snap.downloaded;
            task.resumable = snap.resumable;
            task.speed_bps = snap.speed_bps;
            task.status_detail = snap.status_detail;
            task.error_message = snap.error_message;
            if let Some(fname) = snap.file_name.filter(|s| !s.trim().is_empty()) {
                task.file_name = fname;
            }
            if !snap.segments.is_empty() {
                task.segments = snap.segments;
            }
            if snap.mime_type.is_some() {
                task.mime_type = snap.mime_type;
            }
            self.dirty = true;
        }
    }

    pub fn active_count(&self) -> usize {
        self.active.len()
    }

    pub fn total_speed_bps(&self) -> u64 {
        self.tasks
            .iter()
            .filter(|t| t.status.is_active())
            .map(|t| t.speed_bps)
            .sum()
    }

    pub fn persist_async(&mut self) {
        let state = PersistedState {
            tasks: self.tasks.clone(),
            settings: self.settings.clone(),
        };
        let _ = self.persist_tx.try_send(state);
        self.last_persist = Instant::now();
        self.dirty = false;
    }

    pub fn persist_now(&mut self) {
        let state = PersistedState {
            tasks: self.tasks.clone(),
            settings: self.settings.clone(),
        };
        let _ = save_state(&state);
        self.last_persist = Instant::now();
        self.dirty = false;
    }

    pub fn has_active(&self) -> bool {
        !self.active.is_empty()
    }
}
