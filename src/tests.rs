use crate::classify::{
    classify_filename, extract_filename_from_content_disposition, extract_filename_from_url,
    format_bytes, format_eta, is_valid_http_url, url_matches_capture_extensions,
};
use crate::engine::{
    parse_content_range_total, plan_initial_segments, run_download, EngineEvent,
};
use crate::ipc::{decode_native_message, encode_native_message, BrowserDownloadRequest, IpcRequest};
use crate::limiter::SpeedLimiter;
use crate::media::{
    format_args, is_video_site_url, parse_ytdlp_progress, ytdlp_progress_args,
    YtDlpProgressTracker,
};
use crate::model::{
    AppSettings, Category, CompletionAction, DownloadStatus, DownloadTask, MediaFormat,
    SegmentState, SegmentStatus,
};
use chrono::Local;
use std::sync::atomic::AtomicBool;
use std::sync::Arc;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpListener;
use tokio::sync::mpsc;
use uuid::Uuid;

#[test]
fn classify_extensions_and_mimes() {
    assert_eq!(classify_filename("ubuntu.iso", None), Category::Programs);
    assert_eq!(classify_filename("archive.tar.gz", None), Category::Compressed);
    assert_eq!(classify_filename("report.pdf", None), Category::Documents);
    assert_eq!(classify_filename("song.flac", None), Category::Music);
    assert_eq!(classify_filename("movie.mkv", None), Category::Video);
    assert_eq!(classify_filename("blob", Some("video/mp4")), Category::Video);
    assert_eq!(classify_filename("unknown.xyz", None), Category::General);
}

#[test]
fn parse_content_disposition_and_url_filename() {
    assert_eq!(
        extract_filename_from_content_disposition("attachment; filename=\"My File.zip\""),
        Some("My File.zip".to_string())
    );
    assert_eq!(
        extract_filename_from_content_disposition("attachment; filename*=UTF-8''hello%20world.pdf"),
        Some("hello world.pdf".to_string())
    );
    assert_eq!(
        extract_filename_from_url("https://example.com/files/archive%202.7z?token=abc"),
        "archive 2.7z"
    );
    assert_eq!(parse_content_range_total("bytes 0-0/1024"), Some(1024));
    assert_eq!(parse_content_range_total("bytes 0-0/*"), None);
}

#[test]
fn url_validation_and_formatting() {
    assert!(is_valid_http_url("https://example.com/test.zip"));
    assert!(!is_valid_http_url("ftp://example.com/test.zip"));
    assert!(!is_valid_http_url("not a url"));
    let exts = vec!["zip".to_string(), "mp4".to_string()];
    assert!(url_matches_capture_extensions("https://a.com/b.ZIP", &exts));
    assert!(!url_matches_capture_extensions("https://a.com/index.html", &exts));
    assert_eq!(format_bytes(1024), "1.00 KB");
    assert_eq!(format_eta(125), "2 min 5 sec");
}

#[test]
fn segment_planning_covers_exact_range() {
    let segs = plan_initial_segments(Some(2 * 1024 * 1024 + 37), true, 8);
    assert_eq!(segs.len(), 8);
    let mut cursor = 0u64;
    for s in &segs {
        assert_eq!(s.start, cursor);
        cursor = s.end.unwrap() + 1;
    }
    assert_eq!(cursor, 2 * 1024 * 1024 + 37);

    let single = plan_initial_segments(Some(1024), false, 8);
    assert_eq!(single.len(), 1);
    assert_eq!(single[0].end, Some(1023));
}

async fn spawn_mock_range_server(payload: Arc<Vec<u8>>, allow_range: bool) -> String {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    tokio::spawn(async move {
        loop {
            let Ok((mut socket, _)) = listener.accept().await else {
                break;
            };
            let data = payload.clone();
            tokio::spawn(async move {
                let mut buf = vec![0u8; 4096];
                let Ok(n) = socket.read(&mut buf).await else {
                    return;
                };
                if n == 0 {
                    return;
                }
                let req = String::from_utf8_lossy(&buf[..n]);
                let first_line = req.lines().next().unwrap_or("");
                let is_head = first_line.starts_with("HEAD ");

                let range_hdr = req
                    .lines()
                    .find(|l| l.to_ascii_lowercase().starts_with("range:"))
                    .and_then(|l| l.split_once(':'))
                    .map(|(_, v)| v.trim().to_string());

                if allow_range {
                    if let Some(r) = range_hdr.and_then(|s| s.strip_prefix("bytes=").map(String::from))
                    {
                        if let Some((start_s, end_s)) = r.split_once('-') {
                            let start = start_s.parse::<usize>().unwrap_or(0);
                            let end = end_s
                                .parse::<usize>()
                                .unwrap_or(data.len().saturating_sub(1))
                                .min(data.len().saturating_sub(1));
                            let slice = &data[start..=end];
                            let header = format!(
                                "HTTP/1.1 206 Partial Content\r\nAccept-Ranges: bytes\r\nContent-Range: bytes {}-{}/{}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                                start,
                                end,
                                data.len(),
                                slice.len()
                            );
                            let _ = socket.write_all(header.as_bytes()).await;
                            if !is_head {
                                let _ = socket.write_all(slice).await;
                            }
                            return;
                        }
                    }
                }

                let ar = if allow_range {
                    "Accept-Ranges: bytes\r\n"
                } else {
                    ""
                };
                let header = format!(
                    "HTTP/1.1 200 OK\r\n{ar}Content-Length: {}\r\nConnection: close\r\n\r\n",
                    data.len()
                );
                let _ = socket.write_all(header.as_bytes()).await;
                if !is_head {
                    let _ = socket.write_all(&data).await;
                }
            });
        }
    });
    format!("http://{addr}/payload.bin")
}

#[tokio::test]
async fn segmented_download_matches_payload_byte_for_byte() {
    let payload: Vec<u8> = (0..(1_500_000usize)).map(|i| (i % 251) as u8).collect();
    let url = spawn_mock_range_server(Arc::new(payload.clone()), true).await;

    let tmp_dir = std::env::temp_dir().join(format!("idm_rs_test_{}", Uuid::new_v4()));
    let task = DownloadTask {
        id: Uuid::new_v4(),
        url,
        file_name: "payload.bin".to_string(),
        save_dir: tmp_dir.clone(),
        category: Category::Programs,
        description: String::new(),
        total_size: None,
        downloaded: 0,
        resumable: false,
        status: DownloadStatus::Queued,
        error_message: None,
        last_try: Local::now(),
        created_at: Local::now(),
        max_connections: 4,
        segments: Vec::new(),
        mime_type: None,
        etag: None,
        last_modified: None,
        referer: None,
        cookies: None,
        user_agent: None,
        media_format: None,
        auth_user: None,
        auth_password: None,
        per_task_limit_enabled: false,
        per_task_limit_kbps: 512,
        on_complete: CompletionAction::Nothing,
        show_progress_window: false,
        speed_bps: 0,
        status_detail: String::new(),
    };

    let final_path = task.final_path();
    let (tx, mut rx) = mpsc::unbounded_channel();
    run_download(
        task,
        AppSettings::default(),
        SpeedLimiter::new(false, 1024),
        SpeedLimiter::new(false, 1024),
        Arc::new(AtomicBool::new(false)),
        tx,
    )
    .await;

    let mut completed = false;
    while let Ok(ev) = rx.try_recv() {
        if let EngineEvent::Completed(snap) = ev {
            assert_eq!(snap.downloaded as usize, payload.len());
            assert!(snap.resumable);
            assert!(snap.segments.len() >= 4);
            completed = true;
        }
    }
    assert!(completed, "Expected EngineEvent::Completed");
    let disk_bytes = std::fs::read(&final_path).unwrap();
    assert_eq!(disk_bytes, payload);
    let _ = std::fs::remove_dir_all(&tmp_dir);
}

#[tokio::test]
async fn non_range_server_falls_back_to_single_stream() {
    let payload: Vec<u8> = (0..400_000usize).map(|i| ((i * 7) % 256) as u8).collect();
    let url = spawn_mock_range_server(Arc::new(payload.clone()), false).await;

    let tmp_dir = std::env::temp_dir().join(format!("idm_rs_test_nr_{}", Uuid::new_v4()));
    let task = DownloadTask {
        id: Uuid::new_v4(),
        url,
        file_name: "single.bin".to_string(),
        save_dir: tmp_dir.clone(),
        category: Category::Programs,
        description: String::new(),
        total_size: None,
        downloaded: 0,
        resumable: false,
        status: DownloadStatus::Queued,
        error_message: None,
        last_try: Local::now(),
        created_at: Local::now(),
        max_connections: 8,
        segments: Vec::new(),
        mime_type: None,
        etag: None,
        last_modified: None,
        referer: None,
        cookies: None,
        user_agent: None,
        media_format: None,
        auth_user: None,
        auth_password: None,
        per_task_limit_enabled: false,
        per_task_limit_kbps: 512,
        on_complete: CompletionAction::Nothing,
        show_progress_window: false,
        speed_bps: 0,
        status_detail: String::new(),
    };

    let final_path = task.final_path();
    let (tx, mut rx) = mpsc::unbounded_channel();
    run_download(
        task,
        AppSettings::default(),
        SpeedLimiter::new(false, 1024),
        SpeedLimiter::new(false, 1024),
        Arc::new(AtomicBool::new(false)),
        tx,
    )
    .await;

    let mut completed = false;
    while let Ok(ev) = rx.try_recv() {
        if let EngineEvent::Completed(snap) = ev {
            assert_eq!(snap.segments.len(), 1);
            assert!(!snap.resumable);
            completed = true;
        }
    }
    assert!(completed, "Expected EngineEvent::Completed");
    assert_eq!(std::fs::read(&final_path).unwrap(), payload);
    let _ = std::fs::remove_dir_all(&tmp_dir);
}

#[tokio::test]
async fn speed_limiter_updates_and_throttles() {
    let limiter = SpeedLimiter::new(true, 100);
    assert!(limiter.is_enabled());
    assert_eq!(limiter.limit_kbps(), 100);

    // Exhaust initial token capacity (~50 KB) then verify next acquisition takes measurable time
    limiter.acquire(50 * 1024).await;
    let start = std::time::Instant::now();
    limiter.acquire(20 * 1024).await;
    assert!(
        start.elapsed().as_millis() >= 120,
        "Expected limiter to throttle download speed"
    );

    limiter.update(false, 500);
    assert!(!limiter.is_enabled());
    assert_eq!(limiter.limit_kbps(), 500);
    let instant_start = std::time::Instant::now();
    limiter.acquire(1024 * 1024).await;
    assert!(instant_start.elapsed().as_millis() < 50);
}

#[tokio::test]
async fn pause_and_resume_completes_byte_for_byte() {
    let payload: Vec<u8> = (0..1_200_000usize).map(|i| ((i * 13 + 7) % 256) as u8).collect();
    let url = spawn_mock_range_server(Arc::new(payload.clone()), true).await;
    let tmp_dir = std::env::temp_dir().join(format!("idm_rs_test_pr_{}", Uuid::new_v4()));

    let mut task = DownloadTask {
        id: Uuid::new_v4(),
        url,
        file_name: "resume.bin".to_string(),
        save_dir: tmp_dir.clone(),
        category: Category::Programs,
        description: String::new(),
        total_size: Some(payload.len() as u64),
        downloaded: 0,
        resumable: true,
        status: DownloadStatus::Queued,
        error_message: None,
        last_try: Local::now(),
        created_at: Local::now(),
        max_connections: 4,
        segments: plan_initial_segments(Some(payload.len() as u64), true, 4),
        mime_type: None,
        etag: None,
        last_modified: None,
        referer: None,
        cookies: None,
        user_agent: None,
        media_format: None,
        auth_user: None,
        auth_password: None,
        per_task_limit_enabled: false,
        per_task_limit_kbps: 512,
        on_complete: CompletionAction::Nothing,
        show_progress_window: false,
        speed_bps: 0,
        status_detail: String::new(),
    };

    // Simulate a partially downloaded file paused mid-way across 4 segments
    std::fs::create_dir_all(&tmp_dir).unwrap();
    let part_path = task.part_path();
    let final_path = task.final_path();
    let mut partial = vec![0u8; payload.len()];
    for seg in &mut task.segments {
        let take = 100_000usize;
        let s = seg.start as usize;
        partial[s..s + take].copy_from_slice(&payload[s..s + take]);
        seg.downloaded = take as u64;
    }
    task.downloaded = 400_000;
    std::fs::write(&part_path, &partial).unwrap();

    let (tx, mut rx) = mpsc::unbounded_channel();
    run_download(
        task,
        AppSettings::default(),
        SpeedLimiter::new(false, 1024),
        SpeedLimiter::new(false, 1024),
        Arc::new(AtomicBool::new(false)),
        tx,
    )
    .await;

    let mut completed = false;
    while let Ok(ev) = rx.try_recv() {
        if let EngineEvent::Completed(snap) = ev {
            assert_eq!(snap.downloaded as usize, payload.len());
            completed = true;
        }
    }
    assert!(completed, "Expected resumed download to complete");
    assert_eq!(std::fs::read(&final_path).unwrap(), payload);
    let _ = std::fs::remove_dir_all(&tmp_dir);
}

#[test]
fn native_messaging_frame_and_ipc_json_roundtrip() {
    let req = IpcRequest::AddDownload(BrowserDownloadRequest {
        url: "https://example.com/file.zip".to_string(),
        filename: Some("file.zip".to_string()),
        referrer: Some("https://example.com/".to_string()),
        cookies: Some("sid=abc123".to_string()),
        user_agent: Some("CustomUA/1.0".to_string()),
        mime_type: Some("application/zip".to_string()),
        total_size: Some(4096),
        media_format: None,
        title: None,
    });
    let json = serde_json::to_vec(&req).unwrap();
    let framed = encode_native_message(&json);
    let decoded = decode_native_message(&framed).unwrap();
    assert_eq!(decoded, json.as_slice());
    let parsed: IpcRequest = serde_json::from_slice(decoded).unwrap();
    match parsed {
        IpcRequest::AddDownload(d) => {
            assert_eq!(d.cookies.as_deref(), Some("sid=abc123"));
            assert_eq!(d.total_size, Some(4096));
        }
        _ => panic!("Expected AddDownload"),
    }
}

#[test]
fn youtube_url_detection_and_ytdlp_progress_parsing() {
    assert!(is_video_site_url("https://www.youtube.com/watch?v=dQw4w9WgXcQ"));
    assert!(is_video_site_url("https://youtu.be/dQw4w9WgXcQ"));
    assert!(is_video_site_url("https://www.youtube.com/shorts/abc123"));
    assert!(is_video_site_url("https://vimeo.com/123456"));
    assert!(!is_video_site_url("https://example.com/file.zip"));

    let (dl, total, speed, st) =
        parse_ytdlp_progress("IDMRS_PROG|1048576|5242880|512000.5|downloading").unwrap();
    assert_eq!(dl, 1_048_576);
    assert_eq!(total, Some(5_242_880));
    assert_eq!(speed, 512_000);
    assert_eq!(st, "downloading");

    let mp3_args = format_args(MediaFormat::AudioMp3, true);
    assert!(mp3_args.contains(&"mp3".to_string()));
    let hd_args = format_args(MediaFormat::Video1080, true);
    assert!(hd_args.iter().any(|a| a.contains("1080")));
    assert!(hd_args.iter().any(|a| a.contains("vcodec^=avc1") && a.contains("acodec^=mp4a")));
    let best_args = format_args(MediaFormat::VideoBest, true);
    assert!(best_args.iter().any(|a| a.starts_with("bv*[vcodec^=avc1]+ba[acodec^=mp4a]")));
    let uhd_args = format_args(MediaFormat::Video2160, true);
    assert!(uhd_args.iter().any(|a| a.contains("2160") && a.contains("vcodec^=vp09")));
    assert!(crate::media::is_mp4_compatible_audio(Some("mp4a.40.2")));
    assert!(!crate::media::is_mp4_compatible_audio(Some("opus")));
    let relaxed = crate::media::format_args_with_mode(MediaFormat::Video1080, true, true);
    assert!(relaxed.iter().any(|a| a == "bv*+ba/b"));
    assert!(
        crate::media::friendly_ytdlp_error("Requested format is not available")
            .contains("Best Quality")
    );
    assert_eq!(MediaFormat::from_wire_str("video_1440"), Some(MediaFormat::Video1440));
    assert_eq!(MediaFormat::from_wire_str("4k"), Some(MediaFormat::Video2160));
}

#[tokio::test]
async fn custom_cookies_and_user_agent_sent_to_server() {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    let captured = Arc::new(tokio::sync::Mutex::new(String::new()));
    let cap_clone = captured.clone();

    tokio::spawn(async move {
        if let Ok((mut sock, _)) = listener.accept().await {
            let mut buf = vec![0u8; 4096];
            if let Ok(n) = sock.read(&mut buf).await {
                *cap_clone.lock().await = String::from_utf8_lossy(&buf[..n]).to_string();
            }
            let body = b"hello browser";
            let resp = format!(
                "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                body.len()
            );
            let _ = sock.write_all(resp.as_bytes()).await;
            let _ = sock.write_all(body).await;
        }
    });

    let tmp_dir = std::env::temp_dir().join(format!("idm_rs_test_hdr_{}", Uuid::new_v4()));
    let task = DownloadTask {
        id: Uuid::new_v4(),
        url: format!("http://{addr}/protected.bin"),
        file_name: "protected.bin".to_string(),
        save_dir: tmp_dir.clone(),
        category: Category::Programs,
        description: String::new(),
        total_size: Some(13),
        downloaded: 0,
        resumable: false,
        status: DownloadStatus::Queued,
        error_message: None,
        last_try: Local::now(),
        created_at: Local::now(),
        max_connections: 1,
        segments: Vec::new(),
        mime_type: None,
        etag: None,
        last_modified: None,
        referer: Some("https://site.test/dl".to_string()),
        cookies: Some("auth=secret_token".to_string()),
        user_agent: Some("MyBrowser/130.0".to_string()),
        media_format: None,
        auth_user: None,
        auth_password: None,
        per_task_limit_enabled: false,
        per_task_limit_kbps: 512,
        on_complete: CompletionAction::Nothing,
        show_progress_window: false,
        speed_bps: 0,
        status_detail: String::new(),
    };

    let (tx, _rx) = mpsc::unbounded_channel();
    run_download(
        task,
        AppSettings::default(),
        SpeedLimiter::new(false, 1024),
        SpeedLimiter::new(false, 1024),
        Arc::new(AtomicBool::new(false)),
        tx,
    )
    .await;

    let raw_req = captured.lock().await.to_ascii_lowercase();
    assert!(raw_req.contains("cookie: auth=secret_token"));
    assert!(raw_req.contains("user-agent: mybrowser/130.0"));
    assert!(raw_req.contains("referer: https://site.test/dl"));
    let _ = std::fs::remove_dir_all(&tmp_dir);
}

#[test]
fn batch_pattern_and_grabber_link_extraction() {
    let imgs = crate::ui::batch_dialog::expand_batch_pattern(
        "https://example.com/pic_[01-03].jpg",
    )
    .unwrap();
    assert_eq!(
        imgs,
        vec![
            "https://example.com/pic_01.jpg",
            "https://example.com/pic_02.jpg",
            "https://example.com/pic_03.jpg",
        ]
    );
    let letters =
        crate::ui::batch_dialog::expand_batch_pattern("https://example.com/part_[a-c].zip")
            .unwrap();
    assert_eq!(letters.len(), 3);

    let base = url::Url::parse("https://example.com/dir/index.html").unwrap();
    let html = r#"<a href="movie.mp4">V</a><a href="/files/archive.rar">R</a><a href="page.html">P</a>"#;
    let found = crate::ui::grabber_dialog::extract_links_from_html(&base, html);
    assert_eq!(found.len(), 2);
    assert_eq!(found[0].file_name, "movie.mp4");
    assert_eq!(found[1].file_name, "archive.rar");
}

#[test]
fn duplicate_link_keys_and_numbered_names() {
    use crate::ui::duplicate_dialog::{numbered_file_name, url_key};

    // Same YouTube video via different link shapes / playlist params => same key
    let a = url_key("https://www.youtube.com/watch?v=abc123XYZ&list=RDxyz&index=19");
    assert_eq!(a, "yt:abc123XYZ");
    assert_eq!(url_key("https://youtu.be/abc123XYZ?t=42"), a);
    assert_eq!(url_key("https://m.youtube.com/shorts/abc123XYZ"), a);
    // Fragments, www. and trailing slash don't hide duplicates; different files differ
    assert_eq!(
        url_key("https://www.Example.com/files/a.zip#part"),
        url_key("https://example.com/files/a.zip/")
    );
    assert_ne!(
        url_key("https://example.com/files/a.zip"),
        url_key("https://example.com/files/b.zip")
    );

    let dir = std::env::temp_dir().join(format!("idmrs_dup_{}", Uuid::new_v4()));
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("movie.mp4"), b"x").unwrap();
    std::fs::write(dir.join("movie_1.mp4"), b"x").unwrap();
    std::fs::write(dir.join("movie_2.mp4.idmpart"), b"x").unwrap();
    assert_eq!(numbered_file_name(&dir, "movie.mp4", &[]), "movie_3.mp4");
    assert_eq!(numbered_file_name(&dir, "README", &[]), "README_1");
    let _ = std::fs::remove_dir_all(dir);
}

#[tokio::test]
async fn rate_limited_server_backs_off_and_completes_byte_for_byte() {
    use std::sync::atomic::{AtomicUsize, Ordering};

    let payload: Vec<u8> = (0..(2 * 1024 * 1024)).map(|i| (i * 17 % 251) as u8).collect();
    let data = Arc::new(payload.clone());
    let in_flight = Arc::new(AtomicUsize::new(0));
    let saw_429 = Arc::new(AtomicUsize::new(0));

    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    let data_srv = data.clone();
    let in_flight_srv = in_flight.clone();
    let saw_429_srv = saw_429.clone();

    tokio::spawn(async move {
        loop {
            let Ok((mut socket, _)) = listener.accept().await else {
                break;
            };
            let data = data_srv.clone();
            let in_flight = in_flight_srv.clone();
            let saw_429 = saw_429_srv.clone();
            tokio::spawn(async move {
                let mut buf = vec![0u8; 4096];
                let Ok(n) = socket.read(&mut buf).await else {
                    return;
                };
                if n == 0 {
                    return;
                }
                let req = String::from_utf8_lossy(&buf[..n]);
                let first_line = req.lines().next().unwrap_or("");
                if first_line.starts_with("HEAD ") {
                    let hdr = format!(
                        "HTTP/1.1 200 OK\r\nAccept-Ranges: bytes\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                        data.len()
                    );
                    let _ = socket.write_all(hdr.as_bytes()).await;
                    return;
                }

                // Allow at most 2 concurrent Range downloads; reject burst with HTTP 429
                let cur = in_flight.fetch_add(1, Ordering::AcqRel) + 1;
                if cur > 2 {
                    in_flight.fetch_sub(1, Ordering::AcqRel);
                    saw_429.fetch_add(1, Ordering::AcqRel);
                    let _ = socket
                        .write_all(
                            b"HTTP/1.1 429 Too Many Requests\r\nRetry-After: 0\r\nContent-Length: 0\r\nConnection: close\r\n\r\n",
                        )
                        .await;
                    return;
                }

                let range_hdr = req
                    .lines()
                    .find(|l| l.to_ascii_lowercase().starts_with("range:"))
                    .and_then(|l| l.split_once(':'))
                    .map(|(_, v)| v.trim().to_string());
                if let Some(r) = range_hdr.and_then(|s| s.strip_prefix("bytes=").map(String::from)) {
                    if let Some((s, e)) = r.split_once('-') {
                        let start = s.parse::<usize>().unwrap_or(0);
                        let end = e
                            .parse::<usize>()
                            .unwrap_or(data.len() - 1)
                            .min(data.len() - 1);
                        let slice = &data[start..=end];
                        let header = format!(
                            "HTTP/1.1 206 Partial Content\r\nAccept-Ranges: bytes\r\nContent-Range: bytes {start}-{end}/{}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                            data.len(),
                            slice.len()
                        );
                        let _ = socket.write_all(header.as_bytes()).await;
                        // Hold long enough for staggered workers (50ms apart) to hit HTTP 429
                        tokio::time::sleep(std::time::Duration::from_millis(250)).await;
                        let _ = socket.write_all(slice).await;
                    }
                }
                in_flight.fetch_sub(1, Ordering::AcqRel);
            });
        }
    });

    let dir = std::env::temp_dir().join(format!("idmrs_429_{}", Uuid::new_v4()));
    std::fs::create_dir_all(&dir).unwrap();
    let task = DownloadTask {
        id: Uuid::new_v4(),
        url: format!("http://{addr}/big.bin"),
        file_name: "big.bin".to_string(),
        save_dir: dir.clone(),
        category: Category::General,
        description: String::new(),
        status: DownloadStatus::Connecting,
        total_size: Some(payload.len() as u64),
        downloaded: 0,
        resumable: true,
        mime_type: None,
        etag: None,
        last_modified: None,
        error_message: None,
        created_at: Local::now(),
        last_try: Local::now(),
        segments: Vec::new(),
        max_connections: 8,
        referer: None,
        cookies: None,
        user_agent: None,
        media_format: None,
        auth_user: None,
        auth_password: None,
        per_task_limit_enabled: false,
        per_task_limit_kbps: 512,
        on_complete: CompletionAction::Nothing,
        show_progress_window: false,
        speed_bps: 0,
        status_detail: String::new(),
    };
    let mut settings = AppSettings::default();
    settings.default_max_connections = 8;
    settings.retry_attempts = 4;

    let (tx, mut rx) = mpsc::unbounded_channel();
    run_download(
        task,
        settings,
        SpeedLimiter::new(false, 512),
        SpeedLimiter::new(false, 512),
        Arc::new(AtomicBool::new(false)),
        tx,
    )
    .await;

    let mut completed = false;
    while let Ok(ev) = rx.try_recv() {
        if let EngineEvent::Completed(_) = ev {
            completed = true;
        }
    }
    assert!(completed, "Expected rate-limited download to succeed");
    assert!(saw_429.load(Ordering::Acquire) > 0, "Expected server to emit 429");
    let got = std::fs::read(dir.join("big.bin")).unwrap();
    assert_eq!(got, payload);
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn ytdlp_progress_flags_template_and_multistream_tracking() {
    let args = ytdlp_progress_args();
    assert!(args.iter().any(|a| a == "--progress"));
    assert!(args.iter().any(|a| a == "--newline"));
    let tmpl = args
        .iter()
        .find(|a| a.contains("IDMRS_PROG|"))
        .expect("progress template missing");
    assert!(
        tmpl.contains("%(progress.total_bytes,progress.total_bytes_estimate)s"),
        "must use comma fallback in yt-dlp template, got: {tmpl}"
    );
    assert!(!tmpl.contains("total_bytes|progress.total_bytes_estimate"));

    assert_eq!(
        parse_ytdlp_progress("\rIDMRS_PROG|1024000|22780000|512000.5|downloading"),
        Some((1_024_000, Some(22_780_000), 512_000, "downloading".to_string()))
    );
    assert_eq!(
        parse_ytdlp_progress("IDMRS_PROG|512000|NA|NA|downloading"),
        Some((512_000, None, 0, "downloading".to_string()))
    );

    // Separate video (18 MB) + audio (4.78 MB) streams sum cleanly against known total 22.78 MB
    let mut tr = YtDlpProgressTracker::new(0, Some(22_780_000), true);
    let (dl1, tot1, spd1, st1) = tr.on_event(9_000_000, Some(18_000_000), 3_000_000, "downloading");
    assert_eq!((dl1, tot1, spd1), (9_000_000, Some(22_780_000), 3_000_000));
    assert_eq!(st1, "Receiving video stream...");

    let (dl2, tot2, _, st2) = tr.on_event(18_000_000, Some(18_000_000), 0, "finished");
    assert_eq!((dl2, tot2), (18_000_000, Some(22_780_000)));
    assert_eq!(st2, "Starting audio stream...");

    let (dl3, tot3, _, st3) = tr.on_event(2_000_000, Some(4_780_000), 1_500_000, "downloading");
    assert_eq!((dl3, tot3), (20_000_000, Some(22_780_000)));
    assert_eq!(st3, "Receiving audio stream...");

    let (dl4, tot4, _, st4) = tr.on_event(4_780_000, Some(4_780_000), 0, "finished");
    assert_eq!((dl4, tot4), (22_780_000, Some(22_780_000)));
    assert_eq!(st4, "Merging / converting media...");
}

#[test]
fn browser_extension_id_normalization_and_settings_compat() {
    use crate::browser_setup::{is_chromium_host_manifest_valid, normalize_extension_id};
    assert_eq!(
        normalize_extension_id("  IHGPMDKGPHLDOEIDLAPIAHKAGIAFLBKJ  "),
        "ihgpmdkgphldoeidlapiahkagiaflbkj"
    );
    assert_eq!(
        normalize_extension_id("chrome-extension://ihgpmdkgphldoeidlapiahkagiaflbkj/popup.html"),
        "ihgpmdkgphldoeidlapiahkagiaflbkj"
    );

    let fake_bin = std::env::temp_dir().join(format!("idmrs_host_test_{}", Uuid::new_v4()));
    std::fs::write(&fake_bin, b"ok").unwrap();
    let valid_json = serde_json::json!({
        "name": "com.idmrs.host",
        "path": fake_bin.to_string_lossy(),
        "allowed_origins": ["chrome-extension://ihgpmdkgphldoeidlapiahkagiaflbkj/"]
    })
    .to_string();
    assert!(is_chromium_host_manifest_valid(&valid_json));
    let empty_origins = serde_json::json!({
        "name": "com.idmrs.host",
        "path": fake_bin.to_string_lossy(),
        "allowed_origins": []
    })
    .to_string();
    assert!(!is_chromium_host_manifest_valid(&empty_origins));
    let _ = std::fs::remove_file(&fake_bin);
    assert!(!is_chromium_host_manifest_valid(&valid_json));

    // Older state.json without browser_setup_prompted still deserializes cleanly
    let json = serde_json::to_value(AppSettings::default()).unwrap();
    let mut map = json.as_object().unwrap().clone();
    map.remove("browser_setup_prompted");
    map.remove("browser_setup_skip_missing");
    let loaded: AppSettings = serde_json::from_value(serde_json::Value::Object(map)).unwrap();
    assert!(!loaded.browser_setup_prompted);
    assert!(!loaded.browser_setup_skip_missing);
}

#[test]
fn media_proxy_cookies_and_error_helpers() {
    use crate::media::{
        friendly_ytdlp_error, pick_best_ytdlp_error, proxy_url_from_settings,
        write_netscape_cookies,
    };
    use crate::model::ProxyMode;

    let mut s = AppSettings::default();
    assert_eq!(proxy_url_from_settings(&s), None);
    s.proxy_mode = ProxyMode::Socks5;
    s.proxy_host = "127.0.0.1".to_string();
    s.proxy_port = 1080;
    s.proxy_user = "alice".to_string();
    s.proxy_pass = "pw".to_string();
    assert_eq!(
        proxy_url_from_settings(&s).as_deref(),
        Some("socks5h://alice:pw@127.0.0.1:1080")
    );

    let cf = write_netscape_cookies(
        "https://www.youtube.com/watch?v=abc",
        "SID=123; SAPISID=xyz; invalid_entry",
    )
    .expect("cookie file created");
    let content = std::fs::read_to_string(&cf.path).unwrap();
    assert!(content.contains(".youtube.com\tTRUE\t/\tTRUE\t0\tSID\t123"));
    assert!(content.contains("SAPISID\txyz"));
    let saved_path = cf.path.clone();
    drop(cf);
    assert!(!saved_path.exists(), "TempCookieFile must delete on drop");

    let lines = vec![
        "ERROR: [youtube] X6qF2t9fmQ: Video unavailable. The uploader has not made this video available in your country".to_string(),
        "You might want to use a VPN or a proxy server (with --proxy)".to_string(),
    ];
    let picked = pick_best_ytdlp_error(&lines);
    assert!(picked.contains("not made this video available"));
    assert!(friendly_ytdlp_error(&picked).contains("Geo-blocked"));
    assert!(
        friendly_ytdlp_error("Sign in to confirm you're not a bot").contains("bot verification")
    );
    // Ensure ASCII arrows (->) are used so egui never renders missing-glyph boxes
    assert!(!friendly_ytdlp_error("geo-restricted").contains('→'));
    assert!(!friendly_ytdlp_error("HTTP 403 Forbidden").contains('→'));
    assert!(!friendly_ytdlp_error("Requested format is not available").contains('→'));

    // Verify JS runtime arg pairs are well-formed when any runtime (deno/node/qjs/bun) is present
    let js_args = crate::media::ytdlp_js_runtime_args();
    assert_eq!(js_args.len() % 2, 0);
    for pair in js_args.chunks_exact(2) {
        assert_eq!(pair[0], "--js-runtimes");
        assert!(pair[1].contains(':'), "expected runtime:path, got {}", pair[1]);
    }
}

#[test]
fn extracts_real_filename_from_signed_cdn_redirects_and_detects_uuid() {
    use crate::classify::{extract_filename_from_url, looks_like_opaque_filename};

    assert!(looks_like_opaque_filename("9b592107-2b22-49de-ad6a-fb1148aadd19"));
    assert!(looks_like_opaque_filename("download.bin"));
    assert!(looks_like_opaque_filename("a1b2c3d4e5f60718293a4b5c"));
    assert!(!looks_like_opaque_filename("idm-rs_0.9.0_amd64.deb"));
    assert!(!looks_like_opaque_filename("movie.mp4"));

    let gh_url = "https://release-assets.githubusercontent.com/github-production-release-asset/12345/9b592107-2b22-49de-ad6a-fb1148aadd19?response-content-disposition=attachment%3B+filename%3Didm-rs_0.9.0_amd64.deb&X-Amz-Algorithm=AWS4-HMAC-SHA256";
    assert_eq!(extract_filename_from_url(gh_url), "idm-rs_0.9.0_amd64.deb");

    let s3_url = "https://cdn.example.com/objects/9b592107-2b22-49de-ad6a-fb1148aadd19?filename=setup-installer.exe";
    assert_eq!(extract_filename_from_url(s3_url), "setup-installer.exe");
}

#[test]
fn sha256_vectors_and_file_hash() {
    use crate::checksum::{sha256_bytes, sha256_file};

    assert_eq!(
        sha256_bytes(b""),
        "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855"
    );
    assert_eq!(
        sha256_bytes(b"abc"),
        "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
    );
    assert_eq!(
        sha256_bytes(b"abcdbcdecdefdefgefghfghighijhijkijkljklmklmnlmnomnopnopq"),
        "248d6a61d20638b8e5c026930c3e6039a33ce45964ff2167f6ecedd419db06c1"
    );

    let tmp = std::env::temp_dir().join(format!("idmrs_sha_{}", Uuid::new_v4()));
    let big = vec![b'A'; 300_000];
    std::fs::write(&tmp, &big).unwrap();
    assert_eq!(sha256_file(&tmp).unwrap(), sha256_bytes(&big));
    let _ = std::fs::remove_file(&tmp);
}

#[test]
fn segment_cover_integrity_and_if_range_tokens() {
    use crate::engine::{choose_if_range_token, verify_segments_cover};
    use crate::model::{SegmentState, SegmentStatus};

    // Strong ETag preferred; weak ETag falls back to Last-Modified
    assert_eq!(
        choose_if_range_token(Some("\"abc123\""), Some("Wed, 21 Oct 2026 07:28:00 GMT")).as_deref(),
        Some("\"abc123\"")
    );
    assert_eq!(
        choose_if_range_token(Some("W/\"weak\""), Some("Wed, 21 Oct 2026 07:28:00 GMT")).as_deref(),
        Some("Wed, 21 Oct 2026 07:28:00 GMT")
    );
    assert_eq!(choose_if_range_token(Some("W/\"weak\""), None), None);

    // Valid contiguous cover (even unsorted due to dynamic work-stealing)
    let ok_segs = vec![
        SegmentState {
            id: 3,
            start: 500,
            end: Some(999),
            downloaded: 500,
            speed_bps: 0,
            status: SegmentStatus::Done,
        },
        SegmentState {
            id: 1,
            start: 0,
            end: Some(499),
            downloaded: 500,
            speed_bps: 0,
            status: SegmentStatus::Done,
        },
    ];
    assert!(verify_segments_cover(&ok_segs, 1000).is_ok());

    // Gap at byte 500 must fail
    let mut gapped = ok_segs.clone();
    gapped[0].start = 501;
    gapped[0].downloaded = 499;
    assert!(verify_segments_cover(&gapped, 1000).is_err());

    // Wrong total length must fail
    assert!(verify_segments_cover(&ok_segs, 1001).is_err());
}

#[test]
fn parallel_stream_connection_allocation() {
    use crate::media::split_stream_connections;

    let (v8, a8) = split_stream_connections(90_000_000, 15_000_000, 8);
    assert_eq!(v8 + a8, 8);
    assert!(v8 >= 6 && a8 >= 2);

    // Realistic 210 MB YouTube episode (183 MB video + 27 MB audio): audio still gets >= 2 conns!
    let (vep, aep) = split_stream_connections(183_410_000, 27_080_000, 8);
    assert_eq!(vep + aep, 8);
    assert_eq!((vep, aep), (6, 2));

    let (v16, a16) = split_stream_connections(100_000_000, 20_000_000, 16);
    assert_eq!(v16 + a16, 16);
    assert!(v16 >= 12 && a16 >= 2);

    assert_eq!(split_stream_connections(100, 20, 1), (1, 1));
}

#[tokio::test]
async fn googlevideo_burst_cap_and_single_segment_resume_fanout() {
    use crate::engine::googlevideo_request_cap;

    assert_eq!(
        googlevideo_request_cap("https://rr3---sn-abc.googlevideo.com/videoplayback?itag=140", Some(32_000_000)),
        Some(1024 * 1024)
    );
    assert_eq!(
        googlevideo_request_cap("https://rr3---sn-abc.googlevideo.com/videoplayback?itag=137", Some(180_000_000)),
        Some(4 * 1024 * 1024)
    );
    assert_eq!(
        googlevideo_request_cap("https://example.com/archive.zip", Some(32_000_000)),
        None
    );

    // Resuming a saved 1-segment stream with max_connections=4 must fan out immediately across >= 4 segments!
    let payload: Vec<u8> = (0..1_600_000usize).map(|i| ((i * 29 + 3) % 256) as u8).collect();
    let url = spawn_mock_range_server(Arc::new(payload.clone()), true).await;
    let tmp_dir = std::env::temp_dir().join(format!("idm_rs_fanout_{}", Uuid::new_v4()));
    std::fs::create_dir_all(&tmp_dir).unwrap();

    let single_seg = vec![SegmentState {
        id: 1,
        start: 0,
        end: Some(payload.len() as u64 - 1),
        downloaded: 200_000,
        speed_bps: 0,
        status: SegmentStatus::Paused,
    }];
    let task = DownloadTask {
        id: Uuid::new_v4(),
        url,
        file_name: "audio_resume.m4a".to_string(),
        save_dir: tmp_dir.clone(),
        category: Category::Music,
        description: String::new(),
        total_size: Some(payload.len() as u64),
        downloaded: 200_000,
        resumable: true,
        status: DownloadStatus::Queued,
        error_message: None,
        last_try: Local::now(),
        created_at: Local::now(),
        max_connections: 4,
        segments: single_seg,
        mime_type: None,
        etag: None,
        last_modified: None,
        referer: None,
        cookies: None,
        user_agent: None,
        media_format: None,
        auth_user: None,
        auth_password: None,
        per_task_limit_enabled: false,
        per_task_limit_kbps: 512,
        on_complete: CompletionAction::Nothing,
        show_progress_window: false,
        speed_bps: 0,
        status_detail: String::new(),
    };
    let mut partial = vec![0u8; payload.len()];
    partial[..200_000].copy_from_slice(&payload[..200_000]);
    std::fs::write(task.part_path(), &partial).unwrap();

    let final_path = task.final_path();
    let (tx, mut rx) = mpsc::unbounded_channel();
    run_download(
        task,
        AppSettings::default(),
        SpeedLimiter::new(false, 1024),
        SpeedLimiter::new(false, 1024),
        Arc::new(AtomicBool::new(false)),
        tx,
    )
    .await;

    let mut final_segs = 0usize;
    while let Ok(ev) = rx.try_recv() {
        if let EngineEvent::Completed(snap) = ev {
            final_segs = snap.segments.len();
        }
    }
    assert!(final_segs >= 4, "Expected startup fan-out to >= 4 segments, got {final_segs}");
    assert_eq!(std::fs::read(&final_path).unwrap(), payload);
    let _ = std::fs::remove_dir_all(&tmp_dir);
}

#[test]
fn windows_extension_path_avoids_downloads_and_syncs_permanently() {
    use crate::browser_setup::{
        is_permanent_windows_ext_dir, is_volatile_dir, sync_extension_to_dir,
    };
    use std::path::Path;

    let local_app = Path::new(r"C:\Users\Alice\AppData\Local");
    assert!(is_volatile_dir(Path::new(r"C:\Users\Alice\Downloads\idm-rs\extension")));
    assert!(is_volatile_dir(Path::new(r"C:\Users\Alice\Desktop\idm-rs\extension")));
    assert!(is_volatile_dir(Path::new("/home/alice/Downloads/idm-rs/extension")));
    assert!(!is_volatile_dir(Path::new(
        r"C:\Users\Alice\AppData\Local\Programs\IDM-RS\extension"
    )));

    // Installed inside permanent C: software folder -> keep directly
    assert!(is_permanent_windows_ext_dir(
        Path::new(r"C:\Users\Alice\AppData\Local\Programs\IDM-RS\extension"),
        Some(local_app),
    ));
    // Extracted into Downloads or a separate D: drive -> must mirror to permanent C: AppData
    assert!(!is_permanent_windows_ext_dir(
        Path::new(r"C:\Users\Alice\Downloads\idm-rs-0.9.8-windows-x64\extension"),
        Some(local_app),
    ));
    assert!(!is_permanent_windows_ext_dir(
        Path::new(r"D:\net downloader manager\IDM-RS\extension"),
        Some(local_app),
    ));

    let tmp_root = std::env::temp_dir().join(format!("idm_rs_ext_sync_{}", Uuid::new_v4()));
    let src = tmp_root.join("Downloads").join("extension");
    let dst = tmp_root.join("AppData").join("idm-rs").join("extension");
    std::fs::create_dir_all(src.join("icons")).unwrap();
    std::fs::write(src.join("manifest.json"), r#"{"version":"0.9.8"}"#).unwrap();
    std::fs::write(src.join("icons").join("icon.png"), b"png").unwrap();

    let synced = sync_extension_to_dir(&src, &dst).expect("sync should succeed");
    assert_eq!(synced, dst);
    assert_eq!(
        std::fs::read_to_string(dst.join("manifest.json")).unwrap(),
        r#"{"version":"0.9.8"}"#
    );
    assert_eq!(
        std::fs::read(dst.join("icons").join("icon.png")).unwrap(),
        b"png"
    );

    // Updating manifest.json in source re-syncs automatically
    std::fs::write(src.join("manifest.json"), r#"{"version":"0.9.9"}"#).unwrap();
    sync_extension_to_dir(&src, &dst).expect("re-sync should succeed");
    assert_eq!(
        std::fs::read_to_string(dst.join("manifest.json")).unwrap(),
        r#"{"version":"0.9.9"}"#
    );
    let _ = std::fs::remove_dir_all(&tmp_root);
}
