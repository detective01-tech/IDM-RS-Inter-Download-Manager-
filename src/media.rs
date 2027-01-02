use crate::classify::sanitize_filename;
use crate::engine::{
    run_download_prevalidated, run_download_prevalidated_with_cap, EngineEvent, ProgressSnapshot,
};
use crate::limiter::SpeedLimiter;
use crate::model::{
    AppSettings, DownloadStatus, DownloadTask, MediaFormat, ProxyMode, SegmentState, SegmentStatus,
};
use serde_json::Value;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::Arc;
use tokio::io::{AsyncBufReadExt, BufReader};
use tokio::process::Command;
use tokio::sync::{mpsc, Notify, Semaphore};
use url::Url;

/// Limits simultaneous `yt-dlp -J` metadata probes so rapid multi-clicks don't peg CPU/RAM
/// or immediately trigger YouTube rate/bot limits.
static MEDIA_PROBE_SEMAPHORE: Semaphore = Semaphore::const_new(2);

/// Builds a `--proxy` URL from `AppSettings` when manual HTTP/SOCKS5 proxy is enabled.
pub fn proxy_url_from_settings(settings: &AppSettings) -> Option<String> {
    if settings.proxy_mode == ProxyMode::None || settings.proxy_host.trim().is_empty() {
        return None;
    }
    let scheme = match settings.proxy_mode {
        ProxyMode::Http => "http",
        ProxyMode::Socks5 => "socks5h",
        ProxyMode::None => return None,
    };
    let host = settings.proxy_host.trim();
    let port = settings.proxy_port;
    let user = settings.proxy_user.trim();
    let pass = settings.proxy_pass.trim();
    if !user.is_empty() {
        Some(format!("{scheme}://{user}:{pass}@{host}:{port}"))
    } else {
        Some(format!("{scheme}://{host}:{port}"))
    }
}

/// RAII temporary Netscape cookie file deleted automatically when dropped.
pub struct TempCookieFile {
    pub path: PathBuf,
}

impl Drop for TempCookieFile {
    fn drop(&mut self) {
        let _ = fs::remove_file(&self.path);
    }
}

/// Converts a browser `Cookie:` header string into a temporary Netscape-format cookies file
/// scoped to the target URL's registrable domain (`chmod 0600` on Unix).
pub fn write_netscape_cookies(url: &str, cookie_header: &str) -> Option<TempCookieFile> {
    let parsed = Url::parse(url.trim()).ok()?;
    let host = parsed.host_str()?.to_ascii_lowercase();
    let domain = if host == "youtu.be" || host.ends_with(".youtube.com") || host == "youtube.com" {
        ".youtube.com".to_string()
    } else {
        host.clone()
    };
    let include_sub = if domain.starts_with('.') { "TRUE" } else { "FALSE" };
    let secure = if parsed.scheme() == "https" { "TRUE" } else { "FALSE" };

    let mut out = String::from("# Netscape HTTP Cookie File\n");
    let mut count = 0usize;
    for pair in cookie_header.split(';') {
        let pair = pair.trim();
        let Some((name, val)) = pair.split_once('=') else {
            continue;
        };
        let name = name.trim();
        let val = val.trim();
        if name.is_empty() {
            continue;
        }
        out.push_str(&format!("{domain}\t{include_sub}\t/\t{secure}\t0\t{name}\t{val}\n"));
        count += 1;
    }
    if count == 0 {
        return None;
    }

    let path = std::env::temp_dir().join(format!("idmrs_cookies_{}.txt", uuid::Uuid::new_v4()));
    fs::write(&path, out).ok()?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = fs::set_permissions(&path, fs::Permissions::from_mode(0o600));
    }
    Some(TempCookieFile { path })
}

/// Picks the most informative stderr error line instead of trailing hints like "use a VPN".
pub fn pick_best_ytdlp_error(stderr_lines: &[String]) -> String {
    if let Some(err) = stderr_lines.iter().rev().find(|l| l.contains("ERROR:")) {
        return err
            .trim()
            .trim_start_matches("ERROR:")
            .trim()
            .to_string();
    }
    stderr_lines
        .iter()
        .rev()
        .find(|l| !l.trim().is_empty())
        .map(|s| s.trim().to_string())
        .unwrap_or_default()
}

/// Translates common `yt-dlp` failures into clear, actionable messages for users.
pub fn friendly_ytdlp_error(raw: &str) -> String {
    let lower = raw.to_ascii_lowercase();
    if lower.contains("not made this video available in your country")
        || lower.contains("geo-restricted")
        || lower.contains("use a vpn")
    {
        "Geo-blocked in this region — browser VPN extensions don't cover desktop apps; use a system VPN or Options -> Proxy".to_string()
    } else if lower.contains("sign in to confirm") || lower.contains("not a bot") {
        "YouTube requested bot verification — refresh YouTube while signed in, wait a minute, and click Resume".to_string()
    } else if lower.contains("403") || lower.contains("forbidden") {
        "HTTP 403 Forbidden — click Resume, or Options -> Browser -> Update yt-dlp".to_string()
    } else if lower.contains("requested format is not available")
        || lower.contains("no video formats found")
    {
        "Requested quality unavailable on this stream — click Resume, choose Best Quality (MP4), or update yt-dlp in Options -> Browser"
            .to_string()
    } else {
        raw.to_string()
    }
}

fn is_forbidden_error(err: &str) -> bool {
    let l = err.to_ascii_lowercase();
    l.contains("403") || l.contains("forbidden")
}

fn is_format_unavailable_error(err: &str) -> bool {
    let l = err.to_ascii_lowercase();
    l.contains("requested format is not available") || l.contains("no video formats found")
}

fn is_bot_check_error(err: &str) -> bool {
    let l = err.to_ascii_lowercase();
    l.contains("sign in to confirm") || l.contains("not a bot")
}

fn is_transient_network_error(err: &str) -> bool {
    let l = err.to_ascii_lowercase();
    l.contains("timed out")
        || l.contains("connection reset")
        || l.contains("network is unreachable")
        || l.contains("unable to download webpage")
        || l.contains("temporary failure in name resolution")
        || l.contains("ssl")
        || l.contains("eof occurred")
}

/// Returns true if the URL looks like a YouTube / streaming video page handled by yt-dlp.
pub fn is_video_site_url(raw_url: &str) -> bool {
    let Ok(parsed) = Url::parse(raw_url.trim()) else {
        return false;
    };
    let Some(host) = parsed.host_str().map(|h| h.to_ascii_lowercase()) else {
        return false;
    };
    let matches_domain = |d: &str| host == d || host.ends_with(&format!(".{d}"));
    matches_domain("youtube.com")
        || matches_domain("youtube-nocookie.com")
        || host == "youtu.be"
        || matches_domain("facebook.com")
        || host == "fb.watch"
        || matches_domain("instagram.com")
        || matches_domain("tiktok.com")
        || host == "vm.tiktok.com"
        || matches_domain("x.com")
        || matches_domain("twitter.com")
        || matches_domain("reddit.com")
        || host == "v.redd.it"
        || matches_domain("vimeo.com")
        || matches_domain("dailymotion.com")
        || matches_domain("twitch.tv")
        || matches_domain("soundcloud.com")
}

fn hidden_command(bin: &Path) -> Command {
    #[cfg_attr(not(windows), allow(unused_mut))]
    let mut cmd = Command::new(bin);
    #[cfg(windows)]
    {
        // CREATE_NO_WINDOW: prevents flashing console windows for yt-dlp.exe / ffmpeg.exe
        cmd.creation_flags(0x0800_0000);
    }
    cmd
}

pub fn find_binary(name: &str) -> Option<PathBuf> {
    #[cfg(windows)]
    let exe_name = if name.ends_with(".exe") {
        name.to_string()
    } else {
        format!("{name}.exe")
    };
    #[cfg(not(windows))]
    let exe_name = name.to_string();

    // 1. User-updated override FIRST so fresh yt-dlp updates always beat the bundled copy.
    #[cfg(windows)]
    if let Some(local) = dirs::data_local_dir() {
        let candidate = local.join("idm-rs").join("bin").join(&exe_name);
        if candidate.is_file() {
            return Some(candidate);
        }
    }
    #[cfg(not(windows))]
    if let Some(home) = dirs::home_dir() {
        let candidate = home.join(".local/bin").join(&exe_name);
        if candidate.is_file() {
            return Some(candidate);
        }
    }

    // 2. Bundled copies shipped inside the all-in-one IDM-RS installer/package.
    if let Ok(self_exe) = std::env::current_exe() {
        if let Some(dir) = self_exe.parent() {
            let nested = dir.join("bin").join(&exe_name);
            if nested.is_file() {
                return Some(nested);
            }
            let sibling = dir.join(&exe_name);
            if sibling.is_file() {
                return Some(sibling);
            }
        }
    }
    #[cfg(not(windows))]
    {
        if let Some(home) = dirs::home_dir() {
            let user_bundled = home.join(".local/lib/idm-rs/bin").join(&exe_name);
            if user_bundled.is_file() {
                return Some(user_bundled);
            }
        }
        let sys_bundled = PathBuf::from("/usr/lib/idm-rs/bin").join(&exe_name);
        if sys_bundled.is_file() {
            return Some(sys_bundled);
        }
    }

    // 3. System PATH and common package-manager shims.
    if let Ok(path_var) = std::env::var("PATH") {
        for dir in std::env::split_paths(&path_var) {
            let candidate = dir.join(&exe_name);
            if candidate.is_file() {
                return Some(candidate);
            }
        }
    }

    #[cfg(windows)]
    {
        if let Some(home) = dirs::home_dir() {
            let scoop = home.join("scoop").join("shims").join(&exe_name);
            if scoop.is_file() {
                return Some(scoop);
            }
        }
        let choco = PathBuf::from(r"C:\ProgramData\chocolatey\bin").join(&exe_name);
        if choco.is_file() {
            return Some(choco);
        }
    }
    #[cfg(not(windows))]
    for extra in ["/usr/local/bin", "/usr/bin", "/snap/bin"] {
        let candidate = PathBuf::from(extra).join(&exe_name);
        if candidate.is_file() {
            return Some(candidate);
        }
    }
    None
}

pub fn ytdlp_available() -> bool {
    find_binary("yt-dlp").is_some()
}

pub fn ffmpeg_available() -> bool {
    find_binary("ffmpeg").is_some()
}

/// Finds installed or bundled JavaScript runtimes (`deno`, `node`, `quickjs`, `bun`) so `yt-dlp`
/// can solve YouTube's EJS `n`/`sig` challenges even when launched from a GUI without shell PATH
/// managers like `nvm`, `volta`, or `fnm` loaded (and `yt-dlp` only enables `deno` by default!).
pub fn detect_js_runtimes() -> Vec<(&'static str, PathBuf)> {
    let mut found: Vec<(&'static str, PathBuf)> = Vec::new();
    let mut push_unique = |name: &'static str, path: PathBuf| {
        if path.is_file() && !found.iter().any(|(n, _)| *n == name) {
            found.push((name, path));
        }
    };

    #[cfg(windows)]
    let (deno_exe, node_exe, bun_exe) = ("deno.exe", "node.exe", "bun.exe");
    #[cfg(not(windows))]
    let (deno_exe, node_exe, bun_exe) = ("deno", "node", "bun");

    // 1. Deno (highest yt-dlp priority)
    if let Some(p) = find_binary("deno") {
        push_unique("deno", p);
    } else if let Some(home) = dirs::home_dir() {
        push_unique("deno", home.join(".deno").join("bin").join(deno_exe));
    }

    // 2. Node.js (PATH, nvm, volta, fnm, Windows Program Files)
    if let Some(p) = find_binary("node") {
        push_unique("node", p);
    } else if let Some(home) = dirs::home_dir() {
        // Scan ~/.nvm/versions/node/*/bin/node (pick highest lexicographical version folder)
        let nvm_dir = home.join(".nvm").join("versions").join("node");
        if let Ok(entries) = fs::read_dir(&nvm_dir) {
            let mut versions: Vec<PathBuf> = entries
                .filter_map(|e| e.ok())
                .map(|e| e.path().join("bin").join(node_exe))
                .filter(|p| p.is_file())
                .collect();
            versions.sort();
            if let Some(latest) = versions.pop() {
                push_unique("node", latest);
            }
        }
        push_unique("node", home.join(".volta").join("bin").join(node_exe));
        push_unique(
            "node",
            home.join(".fnm").join("current").join("bin").join(node_exe),
        );
    }
    #[cfg(windows)]
    {
        push_unique("node", PathBuf::from(r"C:\Program Files\nodejs\node.exe"));
        push_unique(
            "node",
            PathBuf::from(r"C:\Program Files (x86)\nodejs\node.exe"),
        );
        if let Some(local) = dirs::data_local_dir() {
            push_unique("node", local.join("Volta").join("bin").join("node.exe"));
            push_unique("node", local.join("Programs").join("nodejs").join("node.exe"));
        }
    }

    // 3. QuickJS / quickjs-ng (`qjs` bundled inside IDM-RS all-in-one installers!)
    if let Some(p) = find_binary("qjs").or_else(|| find_binary("quickjs")) {
        push_unique("quickjs", p);
    }

    // 4. Bun
    if let Some(p) = find_binary("bun") {
        push_unique("bun", p);
    } else if let Some(home) = dirs::home_dir() {
        push_unique("bun", home.join(".bun").join("bin").join(bun_exe));
    }

    found
}

/// Formats `--js-runtimes RUNTIME:PATH` arguments for `yt-dlp` from detected JS runtimes.
pub fn ytdlp_js_runtime_args() -> Vec<String> {
    let mut args = Vec::new();
    for (runtime, path) in detect_js_runtimes() {
        args.push("--js-runtimes".to_string());
        args.push(format!("{runtime}:{}", path.to_string_lossy()));
    }
    args
}

/// Selects universally playable H.264 (`avc1`) + AAC (`mp4a`) MP4 streams first so downloaded
/// videos play natively on Samsung/LG LED TVs, WhatsApp, phones, Windows, and Linux without
/// hitting unsupported AV1 (`av01`) or Opus-in-MP4 errors.
pub fn format_selector(format: MediaFormat, has_ffmpeg: bool) -> &'static str {
    match format {
        MediaFormat::VideoBest => {
            if has_ffmpeg {
                "bv*[vcodec^=avc1]+ba[acodec^=mp4a]/bv*[vcodec^=avc1]+ba[ext=m4a]/bv*[vcodec^=avc1]+ba/bv*[ext=mp4]+ba[ext=m4a]/bv*+ba/b[vcodec^=avc1]/b[ext=mp4]/b"
            } else {
                "b[vcodec^=avc1][acodec^=mp4a]/b[vcodec^=avc1]/b[ext=mp4]/b"
            }
        }
        MediaFormat::Video2160 => {
            if has_ffmpeg {
                "bv*[height<=2160][vcodec^=avc1]+ba[acodec^=mp4a]/bv*[height<=2160][vcodec^=vp09]+ba[acodec^=mp4a]/bv*[height<=2160][vcodec^=vp9]+ba[acodec^=mp4a]/bv*[height<=2160][ext=mp4]+ba[ext=m4a]/bv*[height<=2160]+ba/b[height<=2160]/b"
            } else {
                "b[height<=2160][vcodec^=avc1]/b[height<=2160][ext=mp4]/b[height<=2160]/b"
            }
        }
        MediaFormat::Video1440 => {
            if has_ffmpeg {
                "bv*[height<=1440][vcodec^=avc1]+ba[acodec^=mp4a]/bv*[height<=1440][vcodec^=vp09]+ba[acodec^=mp4a]/bv*[height<=1440][vcodec^=vp9]+ba[acodec^=mp4a]/bv*[height<=1440][ext=mp4]+ba[ext=m4a]/bv*[height<=1440]+ba/b[height<=1440]/b"
            } else {
                "b[height<=1440][vcodec^=avc1]/b[height<=1440][ext=mp4]/b[height<=1440]/b"
            }
        }
        MediaFormat::Video1080 => {
            if has_ffmpeg {
                "bv*[height<=1080][vcodec^=avc1]+ba[acodec^=mp4a]/bv*[height<=1080][vcodec^=avc1]+ba[ext=m4a]/bv*[height<=1080][vcodec^=avc1]+ba/bv*[height<=1080][ext=mp4]+ba[ext=m4a]/bv*[height<=1080]+ba/b[height<=1080][vcodec^=avc1]/b[height<=1080][ext=mp4]/b[height<=1080]/b"
            } else {
                "b[height<=1080][vcodec^=avc1][acodec^=mp4a]/b[height<=1080][vcodec^=avc1]/b[height<=1080][ext=mp4]/b[height<=1080]/b"
            }
        }
        MediaFormat::Video720 => {
            if has_ffmpeg {
                "bv*[height<=720][vcodec^=avc1]+ba[acodec^=mp4a]/bv*[height<=720][vcodec^=avc1]+ba[ext=m4a]/bv*[height<=720][vcodec^=avc1]+ba/bv*[height<=720][ext=mp4]+ba[ext=m4a]/bv*[height<=720]+ba/b[height<=720][vcodec^=avc1]/b[height<=720][ext=mp4]/b[height<=720]/b"
            } else {
                "b[height<=720][vcodec^=avc1][acodec^=mp4a]/b[height<=720][vcodec^=avc1]/b[height<=720][ext=mp4]/b[height<=720]/b"
            }
        }
        MediaFormat::Video480 => {
            if has_ffmpeg {
                "bv*[height<=480][vcodec^=avc1]+ba[acodec^=mp4a]/bv*[height<=480][vcodec^=avc1]+ba[ext=m4a]/bv*[height<=480][vcodec^=avc1]+ba/bv*[height<=480][ext=mp4]+ba[ext=m4a]/bv*[height<=480]+ba/b[height<=480][vcodec^=avc1]/b[height<=480][ext=mp4]/b[height<=480]/b"
            } else {
                "b[height<=480][vcodec^=avc1][acodec^=mp4a]/b[height<=480][vcodec^=avc1]/b[height<=480][ext=mp4]/b[height<=480]/b"
            }
        }
        MediaFormat::Video360 => {
            if has_ffmpeg {
                "b[height<=360][vcodec^=avc1][acodec^=mp4a]/bv*[height<=360][vcodec^=avc1]+ba[acodec^=mp4a]/b[height<=360][ext=mp4]/b[height<=360]/b"
            } else {
                "b[height<=360][vcodec^=avc1][acodec^=mp4a]/b[height<=360][vcodec^=avc1]/b[height<=360][ext=mp4]/b[height<=360]/b"
            }
        }
        MediaFormat::AudioMp3 => "ba/b",
        MediaFormat::AudioM4a => "ba[acodec^=mp4a]/ba[ext=m4a]/ba/b",
    }
}

/// Returns true if an audio codec can be stream-copied cleanly into an MP4 container for TVs & WhatsApp.
pub fn is_mp4_compatible_audio(acodec: Option<&str>) -> bool {
    let Some(raw) = acodec.map(str::trim).filter(|s| !s.is_empty()) else {
        return true;
    };
    let lower = raw.to_ascii_lowercase();
    lower == "none"
        || lower.starts_with("mp4a")
        || lower.starts_with("aac")
        || lower == "mp3"
        || lower.starts_with("ac-3")
        || lower.starts_with("ec-3")
        || lower == "alac"
}

#[cfg(test)]
pub fn format_args(format: MediaFormat, has_ffmpeg: bool) -> Vec<String> {
    format_args_with_mode(format, has_ffmpeg, false)
}

pub fn format_args_with_mode(
    format: MediaFormat,
    has_ffmpeg: bool,
    relaxed: bool,
) -> Vec<String> {
    let selector = if relaxed {
        match format {
            MediaFormat::AudioMp3 | MediaFormat::AudioM4a => "ba/b",
            _ if has_ffmpeg => "bv*+ba/b",
            _ => "b",
        }
    } else {
        format_selector(format, has_ffmpeg)
    };
    let mut args = vec!["-f".to_string(), selector.to_string()];
    match format {
        MediaFormat::AudioMp3 => {
            args.extend([
                "-x".to_string(),
                "--audio-format".to_string(),
                "mp3".to_string(),
                "--audio-quality".to_string(),
                "0".to_string(),
            ]);
        }
        MediaFormat::AudioM4a if has_ffmpeg => {
            args.extend([
                "-x".to_string(),
                "--audio-format".to_string(),
                "m4a".to_string(),
            ]);
        }
        MediaFormat::VideoBest
        | MediaFormat::Video2160
        | MediaFormat::Video1440
        | MediaFormat::Video1080
        | MediaFormat::Video720
        | MediaFormat::Video480
        | MediaFormat::Video360
            if has_ffmpeg =>
        {
            args.extend([
                "--merge-output-format".to_string(),
                "mp4".to_string(),
                "--postprocessor-args".to_string(),
                "Merger+ffmpeg:-movflags +faststart".to_string(),
            ]);
        }
        _ => {}
    }
    args
}

/// Returns the CLI flags that guarantee `yt-dlp` emits machine-readable progress lines
/// even alongside `--print after_move:...` (which otherwise implies `--quiet --no-progress`).
pub fn ytdlp_progress_args() -> Vec<String> {
    vec![
        "--newline".to_string(),
        "--progress".to_string(),
        "--print".to_string(),
        "after_move:IDMRS_FILE|%(filepath)s".to_string(),
        "--progress-template".to_string(),
        "download:IDMRS_PROG|%(progress.downloaded_bytes)s|%(progress.total_bytes,progress.total_bytes_estimate)s|%(progress.speed)s|%(progress.status)s".to_string(),
    ]
}

/// Parses a single `yt-dlp --progress-template` line formatted as:
/// `IDMRS_PROG|<downloaded>|<total_or_est>|<speed_bps>|<status>`
pub fn parse_ytdlp_progress(line: &str) -> Option<(u64, Option<u64>, u64, String)> {
    let idx = line.find("IDMRS_PROG|")?;
    let rest = &line[idx + "IDMRS_PROG|".len()..];
    let mut parts = rest.split('|');
    let dl = parts
        .next()
        .and_then(|s| s.trim().parse::<f64>().ok())
        .map(|v| v.max(0.0) as u64)
        .unwrap_or(0);
    let total = parts
        .next()
        .and_then(|s| s.trim().parse::<f64>().ok())
        .filter(|v| *v > 0.0)
        .map(|v| v as u64);
    let speed = parts
        .next()
        .and_then(|s| s.trim().parse::<f64>().ok())
        .map(|v| v.max(0.0) as u64)
        .unwrap_or(0);
    let status = parts.next().unwrap_or("downloading").trim().to_string();
    Some((dl, total, speed, status))
}

/// Aggregates `yt-dlp` progress across single-stream and separate video+audio downloads
/// so the overall progress bar never jumps backwards or freezes at 0%.
#[derive(Debug, Clone)]
pub struct YtDlpProgressTracker {
    known_total: Option<u64>,
    expect_two_streams: bool,
    finished_streams: usize,
    finished_dl: u64,
    finished_total: u64,
    cur_dl: u64,
    cur_total: Option<u64>,
    last_dl: u64,
    last_total: Option<u64>,
}

impl YtDlpProgressTracker {
    pub fn new(initial_dl: u64, known_total: Option<u64>, expect_two_streams: bool) -> Self {
        Self {
            known_total,
            expect_two_streams,
            finished_streams: 0,
            finished_dl: 0,
            finished_total: 0,
            cur_dl: 0,
            cur_total: None,
            last_dl: initial_dl,
            last_total: known_total,
        }
    }

    pub fn on_event(
        &mut self,
        dl: u64,
        total: Option<u64>,
        speed: u64,
        status: &str,
    ) -> (u64, Option<u64>, u64, String) {
        if status == "finished" {
            let done = dl.max(self.cur_dl).max(self.cur_total.unwrap_or(0));
            if done > 0 {
                self.finished_streams += 1;
                self.finished_dl = self.finished_dl.saturating_add(done);
                self.finished_total = self
                    .finished_total
                    .saturating_add(self.cur_total.unwrap_or(done));
                self.cur_dl = 0;
                self.cur_total = None;
            }
            let agg_dl = self.finished_dl.max(self.last_dl);
            let agg_total = self
                .known_total
                .map(|kt| kt.max(self.finished_total))
                .or_else(|| (self.finished_total > 0).then_some(self.finished_total))
                .or(self.last_total)
                .map(|t| t.max(agg_dl));
            self.last_dl = agg_dl;
            self.last_total = agg_total;
            let detail = if self.expect_two_streams && self.finished_streams == 1 {
                "Starting audio stream...".to_string()
            } else {
                "Merging / converting media...".to_string()
            };
            return (agg_dl, agg_total, speed, detail);
        }

        // If bytes dropped sharply, yt-dlp moved on to the next stream (e.g. audio)
        if dl + 1024 < self.cur_dl {
            self.finished_streams += 1;
            self.finished_dl = self.finished_dl.saturating_add(self.cur_dl);
            self.finished_total = self
                .finished_total
                .saturating_add(self.cur_total.unwrap_or(self.cur_dl));
            self.cur_total = None;
        }
        self.cur_dl = dl;
        if total.is_some() {
            self.cur_total = total;
        }
        let agg_dl = self.finished_dl.saturating_add(self.cur_dl);
        let calc_total = self
            .cur_total
            .map(|t| self.finished_total.saturating_add(t));
        let agg_total = self
            .known_total
            .map(|kt| kt.max(calc_total.unwrap_or(0)))
            .or(calc_total)
            .or(self.last_total)
            .map(|t| t.max(agg_dl));
        self.last_dl = agg_dl;
        self.last_total = agg_total;
        let detail = if self.expect_two_streams && self.finished_streams >= 1 {
            "Receiving audio stream...".to_string()
        } else if self.expect_two_streams {
            "Receiving video stream...".to_string()
        } else {
            "Receiving data...".to_string()
        };
        (agg_dl, agg_total, speed, detail)
    }

    pub fn downloaded(&self) -> u64 {
        self.last_dl
    }

    pub fn total(&self) -> Option<u64> {
        self.last_total
    }
}

#[derive(Debug, Clone)]
struct ResolvedStream {
    url: String,
    filesize: Option<u64>,
    ext: String,
    acodec: Option<String>,
    user_agent: Option<String>,
    referer: Option<String>,
    is_hls_or_dash: bool,
}

#[derive(Debug, Clone)]
struct ResolvedMedia {
    title: String,
    streams: Vec<ResolvedStream>,
}

fn parse_stream(val: &Value) -> Option<ResolvedStream> {
    let url = val.get("url")?.as_str()?.to_string();
    let protocol = val
        .get("protocol")
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .to_ascii_lowercase();
    let is_hls_or_dash = protocol.contains("m3u8")
        || protocol.contains("dash")
        || url.to_ascii_lowercase().contains(".m3u8");
    let filesize = val
        .get("filesize")
        .or_else(|| val.get("filesize_approx"))
        .and_then(|v| v.as_u64())
        .filter(|&s| s > 0);
    let ext = val
        .get("ext")
        .and_then(|v| v.as_str())
        .unwrap_or("mp4")
        .to_string();
    let acodec = val
        .get("acodec")
        .and_then(|v| v.as_str())
        .map(String::from);
    let headers = val.get("http_headers");
    let user_agent = headers
        .and_then(|h| h.get("User-Agent"))
        .and_then(|v| v.as_str())
        .map(String::from);
    let referer = headers
        .and_then(|h| h.get("Referer"))
        .and_then(|v| v.as_str())
        .map(String::from);
    Some(ResolvedStream {
        url,
        filesize,
        ext,
        acodec,
        user_agent,
        referer,
        is_hls_or_dash,
    })
}

async fn resolve_media_json(
    ytdlp_bin: &Path,
    url: &str,
    format: MediaFormat,
    has_ffmpeg: bool,
    proxy_url: Option<&str>,
    cookie_file: Option<&Path>,
    relaxed: bool,
) -> Option<ResolvedMedia> {
    let _permit = MEDIA_PROBE_SEMAPHORE.acquire().await.ok()?;
    let mut cmd = hidden_command(ytdlp_bin);
    cmd.arg("-J")
        .arg("--no-warnings")
        .arg("--no-playlist")
        .arg("--playlist-items")
        .arg("1");
    for a in ytdlp_js_runtime_args() {
        cmd.arg(a);
    }
    if let Some(p) = proxy_url {
        cmd.arg("--proxy").arg(p);
    }
    if let Some(cf) = cookie_file {
        cmd.arg("--cookies").arg(cf);
    }
    let selector = if relaxed {
        match format {
            MediaFormat::AudioMp3 | MediaFormat::AudioM4a => "ba/b",
            _ if has_ffmpeg => "bv*+ba/b",
            _ => "b",
        }
    } else {
        format_selector(format, has_ffmpeg)
    };
    let out = cmd
        .arg("-f")
        .arg(selector)
        .arg(url)
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .output()
        .await
        .ok()?;
    if !out.status.success() {
        return None;
    }
    let val: Value = serde_json::from_slice(&out.stdout).ok()?;
    let title = val
        .get("title")
        .and_then(|v| v.as_str())
        .map(sanitize_filename)
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| "video".to_string());

    let mut streams = Vec::new();
    if let Some(req_fmts) = val.get("requested_formats").and_then(|v| v.as_array()) {
        for f in req_fmts {
            if let Some(st) = parse_stream(f) {
                streams.push(st);
            }
        }
    } else if let Some(st) = parse_stream(&val) {
        streams.push(st);
    }

    if streams.is_empty() {
        return None;
    }
    Some(ResolvedMedia { title, streams })
}

fn pick_output_filename(task: &DownloadTask, resolved_title: &str, ext: &str) -> String {
    let cur = task.file_name.trim();
    let is_placeholder = cur.is_empty()
        || cur == "watch"
        || cur == "download.bin"
        || cur.starts_with("video.");
    let base = if is_placeholder {
        resolved_title
    } else {
        cur.rsplit_once('.').map(|(s, _)| s).unwrap_or(cur)
    };
    let clean = sanitize_filename(base);
    let final_stem = if clean.is_empty() { "video" } else { &clean };
    format!("{final_stem}.{ext}")
}

fn make_segments_preview(
    num_parts: usize,
    total: Option<u64>,
    downloaded: u64,
    status: SegmentStatus,
) -> Vec<SegmentState> {
    make_segments_preview_with_speed(num_parts, total, downloaded, status, 0)
}

fn make_segments_preview_with_speed(
    num_parts: usize,
    total: Option<u64>,
    downloaded: u64,
    status: SegmentStatus,
    total_speed_bps: u64,
) -> Vec<SegmentState> {
    let n = num_parts.max(1);
    let per_seg_speed = total_speed_bps / n as u64;
    let Some(t) = total.filter(|&s| s > 0) else {
        return vec![SegmentState {
            id: 1,
            start: 0,
            end: None,
            downloaded,
            speed_bps: total_speed_bps,
            status,
        }];
    };
    let base = t / n as u64;
    let rem = t % n as u64;
    let mut cursor = 0u64;
    let mut out = Vec::with_capacity(n);
    let per_seg_dl = downloaded / n as u64;
    for i in 0..n {
        let len = base + if (i as u64) < rem { 1 } else { 0 };
        let end = cursor + len.saturating_sub(1);
        let seg_dl = per_seg_dl.min(len);
        let seg_status = if seg_dl >= len && matches!(status, SegmentStatus::Receiving) {
            SegmentStatus::Done
        } else {
            status.clone()
        };
        out.push(SegmentState {
            id: i + 1,
            start: cursor,
            end: Some(end),
            downloaded: seg_dl,
            speed_bps: if matches!(seg_status, SegmentStatus::Receiving) {
                per_seg_speed
            } else {
                0
            },
            status: seg_status,
        });
        cursor = end + 1;
    }
    out
}

/// Downloads a YouTube/streaming video or audio using:
/// 1. Fast multi-connection pure-Rust segmented engine (`run_download`) when direct HTTP stream URL(s)
///    are available — giving REAL parallel byte-range segments, live token-bucket Speed Limiter,
///    and lossless ffmpeg muxing.
/// 2. Graceful fallback to `yt-dlp -N <conns> --http-chunk-size 1M` for HLS/DASH streams.
pub async fn run_media_download(
    mut task: DownloadTask,
    settings: AppSettings,
    global_limiter: SpeedLimiter,
    task_limiter: SpeedLimiter,
    cancel_flag: Arc<AtomicBool>,
    event_tx: mpsc::UnboundedSender<EngineEvent>,
) {
    let task_id = task.id;
    let format = task.media_format.unwrap_or(MediaFormat::VideoBest);
    let Some(ytdlp_bin) = find_binary("yt-dlp") else {
        let _ = event_tx.send(EngineEvent::Failed(ProgressSnapshot {
            id: task_id,
            status: DownloadStatus::Error,
            total_size: task.total_size,
            downloaded: task.downloaded,
            resumable: true,
            speed_bps: 0,
            status_detail: "Missing yt-dlp".to_string(),
            error_message: Some(
                "yt-dlp not installed. Run: sudo apt install -y yt-dlp ffmpeg".to_string(),
            ),
            segments: task.segments,
            mime_type: task.mime_type,
            file_name: None,
        }));
        return;
    };

    let has_ffmpeg = ffmpeg_available();
    if format == MediaFormat::AudioMp3 && !has_ffmpeg {
        let _ = event_tx.send(EngineEvent::Failed(ProgressSnapshot {
            id: task_id,
            status: DownloadStatus::Error,
            total_size: task.total_size,
            downloaded: task.downloaded,
            resumable: true,
            speed_bps: 0,
            status_detail: "Missing ffmpeg".to_string(),
            error_message: Some(
                "MP3 conversion needs ffmpeg. Run: sudo apt install -y ffmpeg".to_string(),
            ),
            segments: task.segments,
            mime_type: task.mime_type,
            file_name: None,
        }));
        return;
    }

    if let Err(e) = fs::create_dir_all(&task.save_dir) {
        let _ = event_tx.send(EngineEvent::Failed(ProgressSnapshot {
            id: task_id,
            status: DownloadStatus::Error,
            total_size: task.total_size,
            downloaded: task.downloaded,
            resumable: true,
            speed_bps: 0,
            status_detail: "Folder error".to_string(),
            error_message: Some(format!("Cannot create folder: {e}")),
            segments: task.segments,
            mime_type: task.mime_type,
            file_name: None,
        }));
        return;
    }

    // Preserve saved resume segments while resolving so clicking Resume never wipes the blue bar!
    let preview_segments = if !task.segments.is_empty() {
        task.segments
            .iter()
            .cloned()
            .map(|mut s| {
                if !s.is_complete() {
                    s.status = SegmentStatus::Connecting;
                }
                s.speed_bps = 0;
                s
            })
            .collect()
    } else {
        make_segments_preview(
            task.max_connections.clamp(1, 8),
            task.total_size,
            0,
            SegmentStatus::Connecting,
        )
    };
    let _ = event_tx.send(EngineEvent::Progress(ProgressSnapshot {
        id: task_id,
        status: DownloadStatus::Connecting,
        total_size: task.total_size,
        downloaded: task.downloaded,
        resumable: true,
        speed_bps: 0,
        status_detail: "Resolving video streams...".to_string(),
        error_message: None,
        segments: preview_segments,
        mime_type: task.mime_type.clone(),
        file_name: None,
    }));

    // Step 1: Resolve direct stream metadata with `yt-dlp -J` (with JS runtimes + cookie fallback
    // when YouTube asks for bot verification on the user's IP, so we still run full-speed Rust segments!)
    let proxy_url = proxy_url_from_settings(&settings);
    let mut resolved = resolve_media_json(
        &ytdlp_bin,
        &task.url,
        format,
        has_ffmpeg,
        proxy_url.as_deref(),
        None,
        false,
    )
    .await;
    if resolved.is_none() && !cancel_flag.load(Ordering::Relaxed) {
        if let Some(cookie_file) = task
            .cookies
            .as_deref()
            .filter(|s| !s.trim().is_empty())
            .and_then(|c| write_netscape_cookies(&task.url, c))
        {
            resolved = resolve_media_json(
                &ytdlp_bin,
                &task.url,
                format,
                has_ffmpeg,
                proxy_url.as_deref(),
                Some(cookie_file.path.as_path()),
                false,
            )
            .await;
            if resolved.is_none() && !cancel_flag.load(Ordering::Relaxed) {
                resolved = resolve_media_json(
                    &ytdlp_bin,
                    &task.url,
                    format,
                    has_ffmpeg,
                    proxy_url.as_deref(),
                    Some(cookie_file.path.as_path()),
                    true,
                )
                .await;
            }
        }
    }
    if let Some(resolved) = resolved {
        if cancel_flag.load(Ordering::Relaxed) {
            emit_paused(&event_tx, &task, 0, task.total_size);
            return;
        }

        let target_name = pick_output_filename(&task, &resolved.title, format.extension());
        let final_path = task.save_dir.join(&target_name);
        let all_direct = resolved.streams.iter().all(|s| !s.is_hls_or_dash);
        let combined_total: Option<u64> = {
            let sum: u64 = resolved.streams.iter().filter_map(|s| s.filesize).sum();
            (sum > 0).then_some(sum)
        };
        task.file_name = target_name.clone();
        if task.total_size.is_none() {
            task.total_size = combined_total;
        }

        // Only send placeholder Connecting preview when starting fresh (never wipe saved resume progress!)
        if task.segments.is_empty() && task.downloaded == 0 {
            let _ = event_tx.send(EngineEvent::Progress(ProgressSnapshot {
                id: task_id,
                status: DownloadStatus::Connecting,
                total_size: combined_total,
                downloaded: 0,
                resumable: true,
                speed_bps: 0,
                status_detail: "Connecting to media stream...".to_string(),
                error_message: None,
                segments: make_segments_preview(
                    task.max_connections.clamp(1, 16),
                    combined_total,
                    0,
                    SegmentStatus::Connecting,
                ),
                mime_type: None,
                file_name: Some(target_name.clone()),
            }));
        }

        // Test mid-file HTTP Range (bytes=102400-103423) using the exact player headers
        // from `yt-dlp -J` (NO desktop browser cookies/UA on YouTube!).
        // With fresh yt-dlp (e.g. 2026.12.12+), YouTube returns 206 Partial Content so our
        // pure-Rust 8-16 connection segmented engine blasts at maximum speed!
        let is_yt = is_youtube_url(&task.url);
        let cookies_for_probe = if is_yt { None } else { task.cookies.as_deref() };
        let can_direct_range = if all_direct
            && (resolved.streams.len() == 1 || (resolved.streams.len() == 2 && has_ffmpeg))
        {
            preflight_range_ok(&settings, &resolved.streams[0], cookies_for_probe).await
        } else {
            false
        };

        if can_direct_range {
            let ok = download_direct_streams_segmented(
                &task,
                &resolved,
                &final_path,
                &target_name,
                format,
                combined_total,
                &settings,
                global_limiter.clone(),
                task_limiter.clone(),
                cancel_flag.clone(),
                event_tx.clone(),
            )
            .await;

            if ok || cancel_flag.load(Ordering::Relaxed) {
                return;
            }
        }
    }

    // Step 2: Reliable high-speed fallback via `yt-dlp -N <conns> --http-chunk-size 1M`
    run_ytdlp_fallback(task, settings, cancel_flag, event_tx, ytdlp_bin, has_ffmpeg).await;
}

pub fn is_youtube_url(raw_url: &str) -> bool {
    let Ok(parsed) = Url::parse(raw_url.trim()) else {
        return false;
    };
    let Some(host) = parsed.host_str().map(|h| h.to_ascii_lowercase()) else {
        return false;
    };
    host == "youtu.be"
        || host == "youtube.com"
        || host.ends_with(".youtube.com")
        || host == "youtube-nocookie.com"
        || host.ends_with(".youtube-nocookie.com")
}

/// Tests whether a resolved CDN stream allows direct HTTP Range requests (returns 206).
async fn preflight_range_ok(
    settings: &AppSettings,
    stream: &ResolvedStream,
    cookies: Option<&str>,
) -> bool {
    let Ok(client) = crate::engine::build_client(settings) else {
        return false;
    };
    let range_hdr = match stream.filesize {
        Some(sz) if sz > 2048 => format!("bytes={}-{}", sz / 2, (sz / 2) + 1023),
        _ => "bytes=0-1023".to_string(),
    };
    let mut req = client
        .get(&stream.url)
        .header(reqwest::header::RANGE, range_hdr);
    if let Some(ua) = stream.user_agent.as_deref().filter(|s| !s.is_empty()) {
        req = req.header(reqwest::header::USER_AGENT, ua);
    }
    if let Some(rf) = stream.referer.as_deref().filter(|s| !s.is_empty()) {
        req = req.header(reqwest::header::REFERER, rf);
    }
    if let Some(c) = cookies.filter(|s| !s.is_empty()) {
        req = req.header(reqwest::header::COOKIE, c);
    }
    match tokio::time::timeout(std::time::Duration::from_secs(4), req.send()).await {
        Ok(Ok(resp)) => resp.status() == reqwest::StatusCode::PARTIAL_CONTENT,
        _ => false,
    }
}

/// Allocates total connections across parallel video & audio streams proportionally by size.
/// Guarantees Audio gets at least 2 parallel connections whenever total >= 4 and audio >= 512 KiB
/// so Audio never crawls on a single YouTube-throttled socket.
pub fn split_stream_connections(video_size: u64, audio_size: u64, total_conns: usize) -> (usize, usize) {
    let total = total_conns.clamp(1, 32);
    if total <= 1 {
        return (1, 1);
    }
    let sum = video_size.saturating_add(audio_size);
    if sum == 0 {
        let a = (total / 4).max(1);
        return (total - a, a);
    }
    let ideal_audio = ((total as u128 * audio_size as u128 + (sum as u128 / 2)) / sum as u128) as usize;
    let min_audio = if total >= 4 && audio_size >= 512 * 1024 {
        2
    } else {
        1
    };
    let max_audio = (total / 2).max(1);
    let audio_conns = ideal_audio.clamp(min_audio, max_audio);
    let video_conns = total.saturating_sub(audio_conns).max(1);
    (video_conns, audio_conns)
}

fn extract_stream_resume_segments(
    saved: &[SegmentState],
    stream_idx: usize,
    stream_size: Option<u64>,
    video_size: u64,
    sub_part_exists: bool,
) -> Vec<SegmentState> {
    let Some(fsz) = stream_size else {
        return Vec::new();
    };
    if !sub_part_exists || saved.is_empty() || fsz == 0 {
        return Vec::new();
    }

    if stream_idx == 0 {
        let v_segs: Vec<SegmentState> = saved
            .iter()
            .filter(|s| s.end.is_some_and(|e| e < fsz))
            .cloned()
            .collect();
        let max_end = v_segs.iter().filter_map(|s| s.end).max();
        if max_end == Some(fsz - 1) {
            return v_segs;
        }
        return Vec::new();
    }

    // Stream 1 (audio): try unified shifted segments [video_size .. video_size + audio_size)
    let shifted: Vec<SegmentState> = saved
        .iter()
        .filter(|s| s.start >= video_size && s.end.is_some_and(|e| e < video_size.saturating_add(fsz)))
        .enumerate()
        .map(|(i, s)| SegmentState {
            id: i + 1,
            start: s.start - video_size,
            end: s.end.map(|e| e - video_size),
            downloaded: s.downloaded,
            speed_bps: 0,
            status: s.status.clone(),
        })
        .collect();
    if shifted.iter().filter_map(|s| s.end).max() == Some(fsz - 1) {
        return shifted;
    }

    // Legacy fallback: unshifted saved audio segments
    let max_end = saved.iter().filter_map(|s| s.end).max();
    let min_start = saved.iter().map(|s| s.start).min();
    if min_start == Some(0) && max_end == Some(fsz - 1) {
        return saved.to_vec();
    }
    Vec::new()
}

struct DualStreamProgress {
    video_size: u64,
    audio_size: u64,
    video_dl: u64,
    audio_dl: u64,
    video_speed: u64,
    audio_speed: u64,
    video_done: bool,
    audio_done: bool,
    video_segs: Vec<SegmentState>,
    audio_segs: Vec<SegmentState>,
    last_emit: std::time::Instant,
}

impl DualStreamProgress {
    fn build_snapshot(&self, task_id: uuid::Uuid, fname: &str, paused: bool) -> ProgressSnapshot {
        let combined = self.video_size.saturating_add(self.audio_size);
        let mut segments = Vec::with_capacity(self.video_segs.len() + self.audio_segs.len() + 2);

        if self.video_segs.is_empty() && self.video_size > 0 {
            segments.push(SegmentState {
                id: 1,
                start: 0,
                end: Some(self.video_size - 1),
                downloaded: self.video_dl.min(self.video_size),
                speed_bps: self.video_speed,
                status: if self.video_done {
                    SegmentStatus::Done
                } else if paused {
                    SegmentStatus::Paused
                } else {
                    SegmentStatus::Connecting
                },
            });
        } else {
            for (i, s) in self.video_segs.iter().enumerate() {
                let mut seg = s.clone();
                seg.id = i + 1;
                if paused && !seg.is_complete() {
                    seg.status = SegmentStatus::Paused;
                    seg.speed_bps = 0;
                }
                segments.push(seg);
            }
        }

        let id_offset = segments.len();
        if self.audio_segs.is_empty() && self.audio_size > 0 {
            segments.push(SegmentState {
                id: id_offset + 1,
                start: self.video_size,
                end: Some(combined - 1),
                downloaded: self.audio_dl.min(self.audio_size),
                speed_bps: self.audio_speed,
                status: if self.audio_done {
                    SegmentStatus::Done
                } else if paused {
                    SegmentStatus::Paused
                } else {
                    SegmentStatus::Connecting
                },
            });
        } else {
            for (i, s) in self.audio_segs.iter().enumerate() {
                let mut seg = s.clone();
                seg.id = id_offset + i + 1;
                seg.start = seg.start.saturating_add(self.video_size);
                seg.end = seg.end.map(|e| e.saturating_add(self.video_size));
                if paused && !seg.is_complete() {
                    seg.status = SegmentStatus::Paused;
                    seg.speed_bps = 0;
                }
                segments.push(seg);
            }
        }

        let detail = if paused {
            "Paused".to_string()
        } else if !self.video_done && !self.audio_done {
            "Receiving video & audio streams...".to_string()
        } else if !self.video_done {
            "Receiving video stream...".to_string()
        } else if !self.audio_done {
            "Receiving audio stream...".to_string()
        } else {
            "Merging video + audio streams...".to_string()
        };

        ProgressSnapshot {
            id: task_id,
            status: if paused {
                DownloadStatus::Paused
            } else {
                DownloadStatus::Downloading
            },
            total_size: Some(combined),
            downloaded: self.video_dl.saturating_add(self.audio_dl),
            resumable: true,
            speed_bps: if paused {
                0
            } else {
                self.video_speed.saturating_add(self.audio_speed)
            },
            status_detail: detail,
            error_message: None,
            segments,
            mime_type: None,
            file_name: Some(fname.to_string()),
        }
    }
}

#[allow(clippy::too_many_arguments)]
async fn download_direct_streams_segmented(
    task: &DownloadTask,
    resolved: &ResolvedMedia,
    final_path: &Path,
    target_name: &str,
    format: MediaFormat,
    combined_total: Option<u64>,
    settings: &AppSettings,
    global_limiter: SpeedLimiter,
    task_limiter: SpeedLimiter,
    cancel_flag: Arc<AtomicBool>,
    event_tx: mpsc::UnboundedSender<EngineEvent>,
) -> bool {
    let mut temp_files: Vec<PathBuf> = Vec::new();
    let mut offset_bytes = 0u64;

    // Fast parallel 2-stream path: download Video and Audio simultaneously with a unified
    // 0..combined_total segment map so both finish in minimum time and the segmented bar spans 100%!
    if resolved.streams.len() == 2 && task.max_connections >= 2 {
        if let (Some(video_size), Some(audio_size)) =
            (resolved.streams[0].filesize, resolved.streams[1].filesize)
        {
            if video_size > 0 && audio_size > 0 {
                let full_conns = task.max_connections.clamp(1, 32);
                let (base_v_conns, base_a_conns) =
                    split_stream_connections(video_size, audio_size, full_conns);
                let v_name = format!(".idmrs_{}_0.{}", task.id, resolved.streams[0].ext);
                let a_name = format!(".idmrs_{}_1.{}", task.id, resolved.streams[1].ext);
                let v_path = task.save_dir.join(&v_name);
                let a_path = task.save_dir.join(&a_name);
                temp_files.push(v_path.clone());
                temp_files.push(a_path.clone());

                let v_already_done =
                    fs::metadata(&v_path).map(|m| m.len() == video_size).unwrap_or(false);
                let a_already_done =
                    fs::metadata(&a_path).map(|m| m.len() == audio_size).unwrap_or(false);

                // If one stream already completed before Pause/Resume, give ALL connections to the other!
                let v_conns = if a_already_done { full_conns } else { base_v_conns };
                let a_conns = if v_already_done { full_conns } else { base_a_conns };
                let v_cap = Arc::new(AtomicUsize::new(v_conns));
                let a_cap = Arc::new(AtomicUsize::new(a_conns));
                let v_notify = Arc::new(Notify::new());
                let a_notify = Arc::new(Notify::new());

                let v_part = task.save_dir.join(format!("{v_name}.idmpart"));
                let a_part = task.save_dir.join(format!("{a_name}.idmpart"));
                let v_resume = if v_already_done {
                    Vec::new()
                } else {
                    extract_stream_resume_segments(
                        &task.segments,
                        0,
                        Some(video_size),
                        video_size,
                        v_part.exists(),
                    )
                };
                let a_resume = if a_already_done {
                    Vec::new()
                } else {
                    extract_stream_resume_segments(
                        &task.segments,
                        1,
                        Some(audio_size),
                        video_size,
                        a_part.exists(),
                    )
                };

                let dual = Arc::new(tokio::sync::Mutex::new(DualStreamProgress {
                    video_size,
                    audio_size,
                    video_dl: if v_already_done {
                        video_size
                    } else {
                        v_resume.iter().map(|s| s.downloaded).sum()
                    },
                    audio_dl: if a_already_done {
                        audio_size
                    } else {
                        a_resume.iter().map(|s| s.downloaded).sum()
                    },
                    video_speed: 0,
                    audio_speed: 0,
                    video_done: v_already_done,
                    audio_done: a_already_done,
                    video_segs: v_resume.clone(),
                    audio_segs: a_resume.clone(),
                    last_emit: std::time::Instant::now() - std::time::Duration::from_secs(1),
                }));

                let sub_cancel = Arc::new(AtomicBool::new(false));
                let stop_watch = Arc::new(AtomicBool::new(false));
                let watch_outer = cancel_flag.clone();
                let watch_sub = sub_cancel.clone();
                let watch_done = stop_watch.clone();
                let watch_task = tokio::spawn(async move {
                    while !watch_done.load(Ordering::Relaxed) {
                        if watch_outer.load(Ordering::Relaxed) {
                            watch_sub.store(true, Ordering::Relaxed);
                            break;
                        }
                        tokio::time::sleep(std::time::Duration::from_millis(80)).await;
                    }
                });

                let is_yt = is_youtube_url(&task.url);
                let mut stream_handles = Vec::new();
                let configs = [
                    (0usize, &resolved.streams[0], v_name, video_size, v_conns, v_already_done, v_resume),
                    (1usize, &resolved.streams[1], a_name, audio_size, a_conns, a_already_done, a_resume),
                ];

                for (idx, stream, tmp_name, fsz, conns, already_done, resume_segs) in configs {
                    if already_done {
                        continue;
                    }
                    let resume_dl: u64 = resume_segs.iter().map(|s| s.downloaded).sum();
                    let sub_task = DownloadTask {
                        id: task.id,
                        url: stream.url.clone(),
                        file_name: tmp_name,
                        save_dir: task.save_dir.clone(),
                        category: task.category,
                        description: task.description.clone(),
                        total_size: Some(fsz),
                        downloaded: resume_dl,
                        resumable: true,
                        status: DownloadStatus::Queued,
                        error_message: None,
                        last_try: task.last_try,
                        created_at: task.created_at,
                        max_connections: conns,
                        segments: resume_segs,
                        mime_type: None,
                        etag: None,
                        last_modified: None,
                        referer: stream.referer.clone(),
                        cookies: if is_yt { None } else { task.cookies.clone() },
                        user_agent: stream.user_agent.clone(),
                        media_format: None,
                        auth_user: None,
                        auth_password: None,
                        per_task_limit_enabled: task.per_task_limit_enabled,
                        per_task_limit_kbps: task.per_task_limit_kbps,
                        on_complete: task.on_complete,
                        show_progress_window: task.show_progress_window,
                        speed_bps: 0,
                        status_detail: String::new(),
                    };

                    let (sub_tx, mut sub_rx) = mpsc::unbounded_channel();
                    let dual_c = dual.clone();
                    let fwd_tx = event_tx.clone();
                    let fname = target_name.to_string();
                    let task_id = task.id;
                    let fail_cancel = sub_cancel.clone();

                    let fwd = tokio::spawn(async move {
                        let mut ok = false;
                        while let Some(ev) = sub_rx.recv().await {
                            match ev {
                                EngineEvent::Metadata { .. } => {}
                                EngineEvent::Progress(snap) => {
                                    let has_403 = snap.segments.iter().any(|s| {
                                        matches!(&s.status, SegmentStatus::Error(e) if e.contains("403"))
                                    });
                                    if has_403 {
                                        continue;
                                    }
                                    let mut g = dual_c.lock().await;
                                    if idx == 0 {
                                        g.video_dl = snap.downloaded;
                                        g.video_speed = snap.speed_bps;
                                        g.video_segs = snap.segments;
                                    } else {
                                        g.audio_dl = snap.downloaded;
                                        g.audio_speed = snap.speed_bps;
                                        g.audio_segs = snap.segments;
                                    }
                                    if g.last_emit.elapsed() >= std::time::Duration::from_millis(75) {
                                        g.last_emit = std::time::Instant::now();
                                        let combined_snap = g.build_snapshot(task_id, &fname, false);
                                        let _ = fwd_tx.send(EngineEvent::Progress(combined_snap));
                                    }
                                }
                                EngineEvent::Completed(snap) => {
                                    ok = true;
                                    let mut g = dual_c.lock().await;
                                    if idx == 0 {
                                        g.video_dl = snap.downloaded;
                                        g.video_speed = 0;
                                        g.video_done = true;
                                        g.video_segs = snap.segments;
                                    } else {
                                        g.audio_dl = snap.downloaded;
                                        g.audio_speed = 0;
                                        g.audio_done = true;
                                        g.audio_segs = snap.segments;
                                    }
                                    g.last_emit = std::time::Instant::now();
                                    let combined_snap = g.build_snapshot(task_id, &fname, false);
                                    let _ = fwd_tx.send(EngineEvent::Progress(combined_snap));
                                }
                                EngineEvent::Paused(snap) => {
                                    let mut g = dual_c.lock().await;
                                    if idx == 0 {
                                        g.video_dl = snap.downloaded;
                                        g.video_speed = 0;
                                        g.video_segs = snap.segments;
                                    } else {
                                        g.audio_dl = snap.downloaded;
                                        g.audio_speed = 0;
                                        g.audio_segs = snap.segments;
                                    }
                                }
                                EngineEvent::Failed(_) => {
                                    ok = false;
                                    fail_cancel.store(true, Ordering::Relaxed);
                                }
                            }
                        }
                        ok
                    });

                    let s_settings = settings.clone();
                    let s_global = global_limiter.clone();
                    let s_task_lim = task_limiter.clone();
                    let s_cancel = sub_cancel.clone();
                    let (my_cap, my_notify, sibling_cap, sibling_notify) = if idx == 0 {
                        (v_cap.clone(), v_notify.clone(), a_cap.clone(), a_notify.clone())
                    } else {
                        (a_cap.clone(), a_notify.clone(), v_cap.clone(), v_notify.clone())
                    };
                    let run_handle = tokio::spawn(async move {
                        run_download_prevalidated_with_cap(
                            sub_task,
                            s_settings,
                            s_global,
                            s_task_lim,
                            s_cancel.clone(),
                            sub_tx,
                            my_cap,
                            my_notify,
                        )
                        .await;
                        // Whichever stream finishes first immediately hands all freed connections
                        // to its sibling stream so speed never drops at 80–90%!
                        if !s_cancel.load(Ordering::Relaxed) {
                            sibling_cap.store(full_conns, Ordering::Release);
                            sibling_notify.notify_one();
                        }
                    });
                    stream_handles.push((run_handle, fwd));
                }

                let mut all_ok = true;
                for (run_h, fwd_h) in stream_handles {
                    let _ = run_h.await;
                    if !fwd_h.await.unwrap_or(false) {
                        all_ok = false;
                    }
                }
                stop_watch.store(true, Ordering::Relaxed);
                let _ = watch_task.await;

                if cancel_flag.load(Ordering::Relaxed) {
                    let g = dual.lock().await;
                    let paused_snap = g.build_snapshot(task.id, target_name, true);
                    let _ = event_tx.send(EngineEvent::Paused(paused_snap));
                    return false;
                }
                if !all_ok {
                    for f in &temp_files {
                        let _ = fs::remove_file(f);
                        let mut p = f.as_os_str().to_os_string();
                        p.push(".idmpart");
                        let _ = fs::remove_file(PathBuf::from(p));
                    }
                    return false;
                }
                offset_bytes = video_size.saturating_add(audio_size);
                // Proceed directly to ffmpeg mux below!
            }
        }
    }

    if temp_files.is_empty() {
    for (idx, stream) in resolved.streams.iter().enumerate() {
        let tmp_name = if resolved.streams.len() == 1 && !matches!(format, MediaFormat::AudioMp3) {
            target_name.to_string()
        } else {
            format!(".idmrs_{}_{}.{}", task.id, idx, stream.ext)
        };
        let sub_path = task.save_dir.join(&tmp_name);
        if tmp_name.starts_with(".idmrs_") {
            temp_files.push(sub_path.clone());
        }

        // If this stream already finished completely before a previous Pause, skip re-downloading it!
        if let Some(expected) = stream.filesize {
            if let Ok(meta) = fs::metadata(&sub_path) {
                if meta.len() == expected {
                    offset_bytes = offset_bytes.saturating_add(expected);
                    continue;
                }
            }
        }

        // Check if we have valid saved segment state + .idmpart file on disk to resume mid-stream!
        let sub_part_path = task.save_dir.join(format!("{tmp_name}.idmpart"));
        let resume_segments = extract_stream_resume_segments(
            &task.segments,
            idx,
            stream.filesize,
            offset_bytes,
            sub_part_path.exists(),
        );
        let resume_downloaded: u64 = resume_segments.iter().map(|s| s.downloaded).sum();

        let is_yt = is_youtube_url(&task.url);
        let sub_task = DownloadTask {
            id: task.id,
            url: stream.url.clone(),
            file_name: tmp_name,
            save_dir: task.save_dir.clone(),
            category: task.category,
            description: task.description.clone(),
            total_size: stream.filesize,
            downloaded: resume_downloaded,
            resumable: true,
            status: DownloadStatus::Queued,
            error_message: None,
            last_try: task.last_try,
            created_at: task.created_at,
            max_connections: task.max_connections.max(1),
            segments: resume_segments,
            mime_type: None,
            etag: None,
            last_modified: None,
            referer: stream.referer.clone(),
            cookies: if is_yt { None } else { task.cookies.clone() },
            user_agent: stream.user_agent.clone(),
            media_format: None,
            auth_user: None,
            auth_password: None,
            per_task_limit_enabled: task.per_task_limit_enabled,
            per_task_limit_kbps: task.per_task_limit_kbps,
            on_complete: task.on_complete,
            show_progress_window: task.show_progress_window,
            speed_bps: 0,
            status_detail: String::new(),
        };

                // Also forward a separate cancel flag to sub_task so if direct stream fails
                // we never falsely mark the outer media download as paused.
                let (sub_tx, mut sub_rx) = mpsc::unbounded_channel();
                let fwd_tx = event_tx.clone();
                let fname = target_name.to_string();
                let stream_label = if resolved.streams.len() == 2 {
                    if idx == 0 {
                        "Receiving video stream..."
                    } else {
                        "Receiving audio stream..."
                    }
                } else {
                    "Receiving data..."
                };
                let fwd_handle = tokio::spawn(async move {
                    let mut sub_ok = false;
                    let mut sub_downloaded = 0u64;
                    while let Some(ev) = sub_rx.recv().await {
                        match ev {
                            EngineEvent::Metadata { .. } => {}
                            EngineEvent::Progress(mut snap) => {
                                // Don't flash 403 segment errors while falling back cleanly
                                let has_403 = snap.segments.iter().any(|s| {
                                    matches!(&s.status, crate::model::SegmentStatus::Error(e) if e.contains("403"))
                                });
                                if has_403 {
                                    continue;
                                }
                                sub_downloaded = snap.downloaded;
                                snap.downloaded = offset_bytes.saturating_add(snap.downloaded);
                                if combined_total.is_some() {
                                    snap.total_size = combined_total;
                                }
                                snap.status_detail = stream_label.to_string();
                                snap.file_name = Some(fname.clone());
                                let _ = fwd_tx.send(EngineEvent::Progress(snap));
                            }
                            EngineEvent::Completed(snap) => {
                                sub_downloaded = snap.downloaded;
                                sub_ok = true;
                            }
                            EngineEvent::Paused(mut snap) => {
                                snap.downloaded = offset_bytes.saturating_add(snap.downloaded);
                                snap.file_name = Some(fname.clone());
                                let _ = fwd_tx.send(EngineEvent::Paused(snap));
                            }
                            EngineEvent::Failed(_) => {
                                sub_ok = false;
                            }
                        }
                    }
                    (sub_ok, sub_downloaded)
                });

        // Use a dedicated sub_cancel so an internal CDN failure inside run_download
        // never flips the outer user cancel_flag (which would block yt-dlp fallback!).
        let sub_cancel = Arc::new(AtomicBool::new(false));
        let stop_watch = Arc::new(AtomicBool::new(false));
        let watch_outer = cancel_flag.clone();
        let watch_sub = sub_cancel.clone();
        let watch_done = stop_watch.clone();
        let watch_task = tokio::spawn(async move {
            while !watch_done.load(Ordering::Relaxed) {
                if watch_outer.load(Ordering::Relaxed) {
                    watch_sub.store(true, Ordering::Relaxed);
                    break;
                }
                tokio::time::sleep(std::time::Duration::from_millis(80)).await;
            }
        });

        // Stream size + Range support were already verified by yt-dlp + preflight, so skip the
        // redundant probe and open all connections immediately.
        run_download_prevalidated(
            sub_task,
            settings.clone(),
            global_limiter.clone(),
            task_limiter.clone(),
            sub_cancel,
            sub_tx,
        )
        .await;
        stop_watch.store(true, Ordering::Relaxed);
        let _ = watch_task.await;

        let (sub_ok, sub_dl) = fwd_handle.await.unwrap_or((false, 0));
        if cancel_flag.load(Ordering::Relaxed) {
            return false;
        }
        if !sub_ok {
            for f in temp_files {
                let _ = fs::remove_file(f);
            }
            return false;
        }
        offset_bytes = offset_bytes.saturating_add(sub_dl);
    }
    }

    // Mux or convert if needed
    if temp_files.len() == 2 {
        let Some(ffmpeg_bin) = find_binary("ffmpeg") else {
            return false;
        };
        let _ = event_tx.send(EngineEvent::Progress(ProgressSnapshot {
            id: task.id,
            status: DownloadStatus::Downloading,
            total_size: combined_total.or(Some(offset_bytes)),
            downloaded: offset_bytes,
            resumable: true,
            speed_bps: 0,
            status_detail: "Merging video + audio streams...".to_string(),
            error_message: None,
            segments: make_segments_preview(1, Some(offset_bytes), offset_bytes, SegmentStatus::Done),
            mime_type: None,
            file_name: Some(target_name.to_string()),
        }));
        let audio_compat = resolved
            .streams
            .get(1)
            .is_none_or(|s| is_mp4_compatible_audio(s.acodec.as_deref()));
        let mut ff = hidden_command(&ffmpeg_bin);
        ff.args(["-y", "-loglevel", "error", "-i"])
            .arg(&temp_files[0])
            .arg("-i")
            .arg(&temp_files[1])
            .args(["-c:v", "copy"]);
        if audio_compat {
            ff.args(["-c:a", "copy"]);
        } else {
            ff.args(["-c:a", "aac", "-b:a", "192k"]);
        }
        let out = ff
            .args(["-movflags", "+faststart"])
            .arg(final_path)
            .status()
            .await;
        for f in temp_files {
            let _ = fs::remove_file(f);
        }
        if !out.map(|s| s.success()).unwrap_or(false) {
            return false;
        }
    } else if temp_files.len() == 1 && format == MediaFormat::AudioMp3 {
        let Some(ffmpeg_bin) = find_binary("ffmpeg") else {
            return false;
        };
        let _ = event_tx.send(EngineEvent::Progress(ProgressSnapshot {
            id: task.id,
            status: DownloadStatus::Downloading,
            total_size: combined_total.or(Some(offset_bytes)),
            downloaded: offset_bytes,
            resumable: true,
            speed_bps: 0,
            status_detail: "Converting audio to MP3 (320k)...".to_string(),
            error_message: None,
            segments: make_segments_preview(1, Some(offset_bytes), offset_bytes, SegmentStatus::Done),
            mime_type: None,
            file_name: Some(target_name.to_string()),
        }));
        let out = hidden_command(&ffmpeg_bin)
            .args(["-y", "-loglevel", "error", "-i"])
            .arg(&temp_files[0])
            .args(["-vn", "-c:a", "libmp3lame", "-b:a", "320k"])
            .arg(final_path)
            .status()
            .await;
        let _ = fs::remove_file(&temp_files[0]);
        if !out.map(|s| s.success()).unwrap_or(false) {
            return false;
        }
    }

    let real_size = fs::metadata(final_path).map(|m| m.len()).unwrap_or(offset_bytes);
    let _ = event_tx.send(EngineEvent::Completed(ProgressSnapshot {
        id: task.id,
        status: DownloadStatus::Complete,
        total_size: Some(real_size),
        downloaded: real_size,
        resumable: true,
        speed_bps: 0,
        status_detail: "Complete".to_string(),
        error_message: None,
        segments: make_segments_preview(
            task.max_connections.clamp(1, 16),
            Some(real_size),
            real_size,
            SegmentStatus::Done,
        ),
        mime_type: None,
        file_name: Some(target_name.to_string()),
    }));
    true
}

async fn run_ytdlp_fallback(
    task: DownloadTask,
    settings: AppSettings,
    cancel_flag: Arc<AtomicBool>,
    event_tx: mpsc::UnboundedSender<EngineEvent>,
    ytdlp_bin: PathBuf,
    has_ffmpeg: bool,
) {
    let is_yt = is_youtube_url(&task.url);
    let mut use_cookies = false;
    let mut force_ipv4 = false;
    let mut single_conn = false;
    let mut relaxed_format = false;
    let mut alt_client: Option<&str> = None;

    for attempt in 0..5 {
        let cookie_file = if use_cookies {
            task.cookies
                .as_deref()
                .filter(|s| !s.trim().is_empty())
                .and_then(|c| write_netscape_cookies(&task.url, c))
        } else {
            None
        };

        let status_label = if attempt == 0 {
            "Connecting via yt-dlp..."
        } else if relaxed_format {
            "Retrying with compatible fallback stream..."
        } else if use_cookies {
            "Retrying with browser session cookies..."
        } else if alt_client.is_some() {
            "Retrying over IPv4 with alternate player client..."
        } else {
            "Retrying over IPv4..."
        };

        match run_ytdlp_attempt(
            &task,
            &settings,
            &cancel_flag,
            &event_tx,
            &ytdlp_bin,
            has_ffmpeg,
            cookie_file.as_ref().map(|c| c.path.as_path()),
            force_ipv4,
            single_conn,
            relaxed_format,
            alt_client,
            status_label,
        )
        .await
        {
            YtDlpOutcome::Completed | YtDlpOutcome::Cancelled => return,
            YtDlpOutcome::Failed {
                raw_err,
                last_dl,
                last_total,
            } => {
                // Retry once with browser cookies when YouTube triggers bot verification
                if !use_cookies
                    && is_bot_check_error(&raw_err)
                    && task.cookies.as_deref().is_some_and(|c| !c.trim().is_empty())
                {
                    use_cookies = true;
                    continue;
                }
                // If a restricted player client or codec filter had no matching format,
                // drop the client override and fall back to any available format cleanly!
                if is_format_unavailable_error(&raw_err) {
                    if alt_client.is_some() || !relaxed_format {
                        alt_client = None;
                        relaxed_format = true;
                        continue;
                    }
                    if !use_cookies
                        && task.cookies.as_deref().is_some_and(|c| !c.trim().is_empty())
                    {
                        use_cookies = true;
                        continue;
                    }
                }
                // HTTP 403 commonly happens from VPN IPv4/IPv6 signature mismatch or an
                // incompatible YouTube player client / high parallel chunk count.
                if is_forbidden_error(&raw_err) {
                    if !single_conn || !force_ipv4 || (is_yt && alt_client.is_none() && !relaxed_format) {
                        force_ipv4 = true;
                        single_conn = true;
                        if is_yt && !relaxed_format {
                            alt_client = Some("youtube:player_client=android_vr,tv,default");
                        }
                        continue;
                    }
                    if !use_cookies
                        && task.cookies.as_deref().is_some_and(|c| !c.trim().is_empty())
                    {
                        use_cookies = true;
                        alt_client = None;
                        continue;
                    }
                }
                // Retry once over IPv4 when VPNs drop/blackhole IPv6 routing
                if !force_ipv4 && is_transient_network_error(&raw_err) {
                    force_ipv4 = true;
                    continue;
                }
                let msg = friendly_ytdlp_error(&raw_err);
                let seg_err = if is_forbidden_error(&raw_err) {
                    "HTTP 403"
                } else if is_format_unavailable_error(&raw_err) {
                    "Format unavailable"
                } else {
                    "Failed"
                };
                let _ = event_tx.send(EngineEvent::Failed(ProgressSnapshot {
                    id: task.id,
                    status: DownloadStatus::Error,
                    total_size: last_total,
                    downloaded: last_dl,
                    resumable: true,
                    speed_bps: 0,
                    status_detail: "Error".to_string(),
                    error_message: Some(msg),
                    segments: make_segments_preview(
                        task.max_connections.clamp(1, 16),
                        last_total,
                        last_dl,
                        SegmentStatus::Error(seg_err.to_string()),
                    ),
                    mime_type: task.mime_type,
                    file_name: None,
                }));
                return;
            }
        }
    }
}

enum YtDlpOutcome {
    Completed,
    Cancelled,
    Failed {
        raw_err: String,
        last_dl: u64,
        last_total: Option<u64>,
    },
}

#[allow(clippy::too_many_arguments)]
async fn run_ytdlp_attempt(
    task: &DownloadTask,
    settings: &AppSettings,
    cancel_flag: &Arc<AtomicBool>,
    event_tx: &mpsc::UnboundedSender<EngineEvent>,
    ytdlp_bin: &Path,
    has_ffmpeg: bool,
    cookie_file: Option<&Path>,
    force_ipv4: bool,
    single_conn: bool,
    relaxed_format: bool,
    extractor_args: Option<&str>,
    initial_status: &str,
) -> YtDlpOutcome {
    let task_id = task.id;
    let format = task.media_format.unwrap_or(MediaFormat::VideoBest);
    let conns = if single_conn {
        1
    } else {
        task.max_connections.clamp(1, 16)
    };
    let expect_two_streams = has_ffmpeg
        && matches!(
            format,
            MediaFormat::VideoBest
                | MediaFormat::Video2160
                | MediaFormat::Video1440
                | MediaFormat::Video1080
                | MediaFormat::Video720
                | MediaFormat::Video480
        );

    let output_template = {
        let cur = task.file_name.trim();
        let stem = cur.rsplit_once('.').map(|(s, _)| s).unwrap_or(cur);
        if stem.is_empty() || stem == "watch" || stem == "video" || stem == "download.bin" {
            task.save_dir.join("%(title)s.%(ext)s")
        } else {
            let escaped = stem.replace('%', "%%");
            task.save_dir.join(format!("{escaped}.%(ext)s"))
        }
    };

    let _ = event_tx.send(EngineEvent::Progress(ProgressSnapshot {
        id: task_id,
        status: DownloadStatus::Connecting,
        total_size: task.total_size,
        downloaded: task.downloaded,
        resumable: true,
        speed_bps: 0,
        status_detail: initial_status.to_string(),
        error_message: None,
        segments: make_segments_preview(
            conns,
            task.total_size,
            task.downloaded,
            SegmentStatus::Connecting,
        ),
        mime_type: task.mime_type.clone(),
        file_name: (!task.file_name.trim().is_empty()).then(|| task.file_name.clone()),
    }));

    let mut cmd = hidden_command(ytdlp_bin);
    cmd.arg("--no-warnings")
        .arg("--no-playlist")
        .arg("--playlist-items")
        .arg("1")
        .arg("--continue")
        .arg("-N")
        .arg(conns.to_string())
        .arg("--concurrent-fragments")
        .arg(conns.to_string())
        .arg("--http-chunk-size")
        .arg("10M")
        .arg("--retries")
        .arg("10")
        .arg("--fragment-retries")
        .arg("10");

    for a in ytdlp_js_runtime_args() {
        cmd.arg(a);
    }

    if force_ipv4 {
        cmd.arg("--force-ipv4");
    }
    if let Some(ext_args) = extractor_args {
        cmd.arg("--extractor-args").arg(ext_args);
    }
    if let Some(proxy) = proxy_url_from_settings(settings) {
        cmd.arg("--proxy").arg(proxy);
    }
    if let Some(cf) = cookie_file {
        cmd.arg("--cookies").arg(cf);
    }

    for a in ytdlp_progress_args() {
        cmd.arg(a);
    }

    cmd.arg("-o").arg(&output_template);

    for a in format_args_with_mode(format, has_ffmpeg, relaxed_format) {
        cmd.arg(a);
    }

    if settings.speed_limiter_enabled && settings.speed_limit_kbps > 0 {
        cmd.arg("--limit-rate")
            .arg(format!("{}K", settings.speed_limit_kbps));
    } else if task.per_task_limit_enabled && task.per_task_limit_kbps > 0 {
        cmd.arg("--limit-rate")
            .arg(format!("{}K", task.per_task_limit_kbps));
    }

    // Do NOT override User-Agent/Referer on YouTube — yt-dlp manages its own matching player headers.
    if !is_youtube_url(&task.url) {
        if let Some(ua) = task.user_agent.as_deref().filter(|s| !s.is_empty()) {
            cmd.arg("--user-agent").arg(ua);
        }
        if let Some(ref_url) = task.referer.as_deref().filter(|s| !s.is_empty()) {
            cmd.arg("--referer").arg(ref_url);
        }
    }

    cmd.arg(&task.url)
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());

    let mut child = match cmd.spawn() {
        Ok(c) => c,
        Err(e) => {
            return YtDlpOutcome::Failed {
                raw_err: format!("Failed to run yt-dlp: {e}"),
                last_dl: task.downloaded,
                last_total: task.total_size,
            };
        }
    };

    let stdout = child.stdout.take();
    let stderr = child.stderr.take();
    let mut tracker =
        YtDlpProgressTracker::new(task.downloaded, task.total_size, expect_two_streams);
    let mut final_file_path: Option<PathBuf> = None;
    let mut stderr_lines: Vec<String> = Vec::new();
    let mut last_emit = std::time::Instant::now() - std::time::Duration::from_secs(1);

    // Merge stdout and stderr into one line channel so progress updates are captured regardless
    // of whether yt-dlp prints them to stdout or stderr (e.g. alongside --print).
    let (line_tx, mut line_rx) = mpsc::unbounded_channel::<(bool, String)>();
    if let Some(out_stream) = stdout {
        let tx = line_tx.clone();
        tokio::spawn(async move {
            let mut reader = BufReader::new(out_stream).lines();
            while let Ok(Some(line)) = reader.next_line().await {
                if tx.send((false, line)).is_err() {
                    break;
                }
            }
        });
    }
    if let Some(err_stream) = stderr {
        let tx = line_tx.clone();
        tokio::spawn(async move {
            let mut reader = BufReader::new(err_stream).lines();
            while let Ok(Some(line)) = reader.next_line().await {
                if tx.send((true, line)).is_err() {
                    break;
                }
            }
        });
    }
    drop(line_tx);

    loop {
        tokio::select! {
            item = line_rx.recv() => {
                match item {
                    Some((is_stderr, l)) => {
                        if let Some(idx) = l.find("IDMRS_FILE|") {
                            let fp = l[idx + "IDMRS_FILE|".len()..].trim();
                            if !fp.is_empty() {
                                final_file_path = Some(PathBuf::from(fp));
                            }
                        } else if let Some((dl, total, speed, st)) = parse_ytdlp_progress(&l) {
                            let (agg_dl, agg_total, agg_speed, detail) =
                                tracker.on_event(dl, total, speed, &st);
                            let force_emit = st == "finished"
                                || last_emit.elapsed() >= std::time::Duration::from_millis(90);
                            if force_emit {
                                last_emit = std::time::Instant::now();
                                let seg_status = if st == "finished" && !expect_two_streams {
                                    SegmentStatus::Done
                                } else {
                                    SegmentStatus::Receiving
                                };
                                let _ = event_tx.send(EngineEvent::Progress(ProgressSnapshot {
                                    id: task_id,
                                    status: DownloadStatus::Downloading,
                                    total_size: agg_total,
                                    downloaded: agg_dl,
                                    resumable: true,
                                    speed_bps: agg_speed,
                                    status_detail: detail,
                                    error_message: None,
                                    segments: make_segments_preview_with_speed(
                                        conns,
                                        agg_total,
                                        agg_dl,
                                        seg_status,
                                        agg_speed,
                                    ),
                                    mime_type: task.mime_type.clone(),
                                    file_name: final_file_path
                                        .as_ref()
                                        .and_then(|p| p.file_name())
                                        .map(|n| n.to_string_lossy().to_string()),
                                }));
                            }
                        } else if is_stderr && !l.trim().is_empty() {
                            if stderr_lines.len() >= 40 {
                                stderr_lines.remove(0);
                            }
                            stderr_lines.push(l);
                        }
                    }
                    None => break,
                }
            }
            _ = tokio::time::sleep(std::time::Duration::from_millis(160)) => {
                if cancel_flag.load(Ordering::Relaxed) {
                    let _ = child.kill().await;
                    emit_paused(event_tx, task, tracker.downloaded(), tracker.total());
                    return YtDlpOutcome::Cancelled;
                }
            }
        }
    }

    let last_dl = tracker.downloaded();
    let last_total = tracker.total();

    let status = child.wait().await;
    if cancel_flag.load(Ordering::Relaxed) {
        emit_paused(event_tx, task, last_dl, last_total);
        return YtDlpOutcome::Cancelled;
    }

    match status {
        Ok(s) if s.success() => {
            let real_size = final_file_path
                .as_ref()
                .and_then(|p| fs::metadata(p).ok())
                .map(|m| m.len())
                .or(last_total)
                .unwrap_or(last_dl);
            let real_name = final_file_path
                .as_ref()
                .and_then(|p| p.file_name())
                .map(|n| n.to_string_lossy().to_string());
            let _ = event_tx.send(EngineEvent::Completed(ProgressSnapshot {
                id: task_id,
                status: DownloadStatus::Complete,
                total_size: Some(real_size),
                downloaded: real_size,
                resumable: true,
                speed_bps: 0,
                status_detail: "Complete".to_string(),
                error_message: None,
                segments: make_segments_preview(
                    conns,
                    Some(real_size),
                    real_size,
                    SegmentStatus::Done,
                ),
                mime_type: task.mime_type.clone(),
                file_name: real_name,
            }));
            YtDlpOutcome::Completed
        }
        Ok(s) => {
            let picked = pick_best_ytdlp_error(&stderr_lines);
            let raw_err = if picked.is_empty() {
                format!("yt-dlp exited with code {:?}", s.code())
            } else {
                picked
            };
            YtDlpOutcome::Failed {
                raw_err,
                last_dl,
                last_total,
            }
        }
        Err(e) => YtDlpOutcome::Failed {
            raw_err: format!("yt-dlp wait failed: {e}"),
            last_dl,
            last_total,
        },
    }
}

fn emit_paused(
    event_tx: &mpsc::UnboundedSender<EngineEvent>,
    task: &DownloadTask,
    dl: u64,
    total: Option<u64>,
) {
    let _ = event_tx.send(EngineEvent::Paused(ProgressSnapshot {
        id: task.id,
        status: DownloadStatus::Paused,
        total_size: total,
        downloaded: dl,
        resumable: true,
        speed_bps: 0,
        status_detail: "Paused".to_string(),
        error_message: None,
        segments: make_segments_preview(
            task.max_connections.clamp(1, 16),
            total,
            dl,
            SegmentStatus::Paused,
        ),
        mime_type: task.mime_type.clone(),
        file_name: None,
    }));
}
