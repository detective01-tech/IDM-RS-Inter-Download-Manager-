use chrono::{DateTime, Local};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::path::PathBuf;
use uuid::Uuid;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Category {
    Compressed,
    Documents,
    Music,
    Programs,
    Video,
    General,
}

impl Category {
    pub const TREE_ORDER: [Category; 5] = [
        Category::Compressed,
        Category::Documents,
        Category::Music,
        Category::Programs,
        Category::Video,
    ];

    pub const ALL: [Category; 6] = [
        Category::General,
        Category::Compressed,
        Category::Documents,
        Category::Music,
        Category::Programs,
        Category::Video,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Category::Compressed => "Compressed",
            Category::Documents => "Documents",
            Category::Music => "Music",
            Category::Programs => "Programs",
            Category::Video => "Video",
            Category::General => "General",
        }
    }

    pub fn default_subfolder(self) -> &'static str {
        match self {
            Category::Compressed => "Compressed",
            Category::Documents => "Documents",
            Category::Music => "Music",
            Category::Programs => "Programs",
            Category::Video => "Video",
            Category::General => "",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum SidebarFilter {
    AllDownloads,
    Category(Category),
    Unfinished,
    Finished,
    GrabberProjects,
    Queues,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum DownloadStatus {
    Queued,
    Connecting,
    Downloading,
    Paused,
    Complete,
    Error,
}

impl DownloadStatus {
    pub fn is_active(self) -> bool {
        matches!(self, DownloadStatus::Connecting | DownloadStatus::Downloading)
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum SegmentStatus {
    Pending,
    Connecting,
    Receiving,
    Paused,
    Done,
    Error(String),
}

impl SegmentStatus {
    pub fn label(&self) -> String {
        match self {
            SegmentStatus::Pending => "Waiting...".to_string(),
            SegmentStatus::Connecting => "Connecting...".to_string(),
            SegmentStatus::Receiving => "Receiving data...".to_string(),
            SegmentStatus::Paused => "Paused".to_string(),
            SegmentStatus::Done => "Done".to_string(),
            SegmentStatus::Error(msg) => format!("Error: {msg}"),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SegmentState {
    pub id: usize,
    /// Inclusive start byte offset in target file.
    pub start: u64,
    /// Inclusive end byte offset. `None` only for unknown-length single-stream downloads.
    pub end: Option<u64>,
    /// Number of bytes already downloaded and flushed for this segment.
    pub downloaded: u64,
    #[serde(skip)]
    pub speed_bps: u64,
    #[serde(default = "default_segment_status")]
    pub status: SegmentStatus,
}

fn default_segment_status() -> SegmentStatus {
    SegmentStatus::Pending
}

impl SegmentState {
    pub fn total_len(&self) -> Option<u64> {
        self.end.map(|end| end.saturating_sub(self.start) + 1)
    }

    pub fn current_offset(&self) -> u64 {
        self.start.saturating_add(self.downloaded)
    }

    pub fn remaining(&self) -> Option<u64> {
        self.total_len().map(|len| len.saturating_sub(self.downloaded))
    }

    pub fn is_complete(&self) -> bool {
        match self.total_len() {
            Some(len) => self.downloaded >= len,
            None => matches!(self.status, SegmentStatus::Done),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum CompletionAction {
    Nothing,
    OpenFile,
    OpenFolder,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum MediaFormat {
    VideoBest,
    Video2160,
    Video1440,
    Video1080,
    Video720,
    Video480,
    Video360,
    AudioMp3,
    AudioM4a,
}

impl MediaFormat {
    pub const ALL: [MediaFormat; 9] = [
        MediaFormat::VideoBest,
        MediaFormat::Video2160,
        MediaFormat::Video1440,
        MediaFormat::Video1080,
        MediaFormat::Video720,
        MediaFormat::Video480,
        MediaFormat::Video360,
        MediaFormat::AudioMp3,
        MediaFormat::AudioM4a,
    ];

    pub fn label(self) -> &'static str {
        match self {
            MediaFormat::VideoBest => "Video — Best Quality (MP4)",
            MediaFormat::Video2160 => "Video — 2160p 4K UHD (MP4)",
            MediaFormat::Video1440 => "Video — 1440p 2K QHD (MP4)",
            MediaFormat::Video1080 => "Video — 1080p Full HD (MP4)",
            MediaFormat::Video720 => "Video — 720p HD (MP4)",
            MediaFormat::Video480 => "Video — 480p SD (MP4)",
            MediaFormat::Video360 => "Video — 360p (MP4)",
            MediaFormat::AudioMp3 => "Audio only — MP3 (Best 320k)",
            MediaFormat::AudioM4a => "Audio only — M4A (Original)",
        }
    }

    pub fn is_audio(self) -> bool {
        matches!(self, MediaFormat::AudioMp3 | MediaFormat::AudioM4a)
    }

    pub fn default_category(self) -> Category {
        if self.is_audio() {
            Category::Music
        } else {
            Category::Video
        }
    }

    pub fn extension(self) -> &'static str {
        match self {
            MediaFormat::AudioMp3 => "mp3",
            MediaFormat::AudioM4a => "m4a",
            _ => "mp4",
        }
    }

    pub fn from_wire_str(s: &str) -> Option<Self> {
        match s.to_ascii_lowercase().as_str() {
            "video_best" | "best" => Some(MediaFormat::VideoBest),
            "video_2160" | "2160p" | "4k" => Some(MediaFormat::Video2160),
            "video_1440" | "1440p" | "2k" => Some(MediaFormat::Video1440),
            "video_1080" | "1080p" => Some(MediaFormat::Video1080),
            "video_720" | "720p" => Some(MediaFormat::Video720),
            "video_480" | "480p" => Some(MediaFormat::Video480),
            "video_360" | "360p" => Some(MediaFormat::Video360),
            "audio_mp3" | "mp3" => Some(MediaFormat::AudioMp3),
            "audio_m4a" | "m4a" => Some(MediaFormat::AudioM4a),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DownloadTask {
    pub id: Uuid,
    pub url: String,
    pub file_name: String,
    pub save_dir: PathBuf,
    pub category: Category,
    pub description: String,
    pub total_size: Option<u64>,
    pub downloaded: u64,
    pub resumable: bool,
    pub status: DownloadStatus,
    pub error_message: Option<String>,
    pub last_try: DateTime<Local>,
    pub created_at: DateTime<Local>,
    pub max_connections: usize,
    pub segments: Vec<SegmentState>,
    pub mime_type: Option<String>,
    #[serde(default)]
    pub etag: Option<String>,
    #[serde(default)]
    pub last_modified: Option<String>,
    pub referer: Option<String>,
    #[serde(default)]
    pub cookies: Option<String>,
    #[serde(default)]
    pub user_agent: Option<String>,
    #[serde(default)]
    pub media_format: Option<MediaFormat>,
    pub auth_user: Option<String>,
    pub auth_password: Option<String>,
    pub per_task_limit_enabled: bool,
    pub per_task_limit_kbps: u64,
    pub on_complete: CompletionAction,
    #[serde(default)]
    pub show_progress_window: bool,
    #[serde(skip)]
    pub speed_bps: u64,
    #[serde(skip)]
    pub status_detail: String,
}

impl DownloadTask {
    pub fn final_path(&self) -> PathBuf {
        self.save_dir.join(&self.file_name)
    }

    pub fn part_path(&self) -> PathBuf {
        let mut name = self.file_name.clone();
        name.push_str(".idmpart");
        self.save_dir.join(name)
    }

    pub fn progress_fraction(&self) -> Option<f32> {
        let total = self.total_size?;
        if total == 0 {
            return Some(1.0);
        }
        Some((self.downloaded as f64 / total as f64).clamp(0.0, 1.0) as f32)
    }

    pub fn eta_seconds(&self) -> Option<u64> {
        if !self.status.is_active() || self.speed_bps == 0 {
            return None;
        }
        let total = self.total_size?;
        let remaining = total.saturating_sub(self.downloaded);
        Some((remaining + self.speed_bps - 1) / self.speed_bps)
    }

    pub fn status_text(&self) -> String {
        match self.status {
            DownloadStatus::Complete => "Complete".to_string(),
            DownloadStatus::Paused => {
                if let Some(pct) = self.progress_fraction() {
                    format!("{:.2} % (Paused)", pct * 100.0)
                } else {
                    "Paused".to_string()
                }
            }
            DownloadStatus::Queued => "Queued".to_string(),
            DownloadStatus::Connecting => {
                if self.status_detail.is_empty() {
                    "Connecting...".to_string()
                } else {
                    self.status_detail.clone()
                }
            }
            DownloadStatus::Downloading => {
                if let Some(pct) = self.progress_fraction() {
                    format!("{:.2} %", pct * 100.0)
                } else {
                    "Downloading...".to_string()
                }
            }
            DownloadStatus::Error => match &self.error_message {
                Some(err) if !err.is_empty() => {
                    let clean = err.strip_prefix("ERROR: ").unwrap_or(err);
                    format!("Error: {clean}")
                }
                _ => "Error".to_string(),
            },
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ProbeResult {
    pub final_url: String,
    pub file_name: String,
    pub total_size: Option<u64>,
    pub resumable: bool,
    pub mime_type: Option<String>,
    #[serde(default)]
    pub etag: Option<String>,
    #[serde(default)]
    pub last_modified: Option<String>,
    pub category: Category,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ProxyMode {
    None,
    Http,
    Socks5,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AppSettings {
    pub default_save_dir: PathBuf,
    pub category_dirs: HashMap<Category, PathBuf>,
    pub default_max_connections: usize,
    pub max_concurrent_downloads: usize,
    pub speed_limiter_enabled: bool,
    pub speed_limit_kbps: u64,
    pub clipboard_monitor_enabled: bool,
    pub auto_capture_extensions: Vec<String>,
    pub user_agent: String,
    pub proxy_mode: ProxyMode,
    pub proxy_host: String,
    pub proxy_port: u16,
    pub proxy_user: String,
    pub proxy_pass: String,
    pub show_progress_on_start: bool,
    pub remember_last_category_path: bool,
    pub retry_attempts: u32,
    #[serde(default = "default_true")]
    pub browser_integration_enabled: bool,
    #[serde(default = "default_true")]
    pub show_complete_dialog: bool,
    #[serde(default)]
    pub duplicate_action: DuplicateAction,
    #[serde(default)]
    pub browser_setup_prompted: bool,
    #[serde(default)]
    pub browser_setup_skip_missing: bool,
}

fn default_true() -> bool {
    true
}

/// What to do when the user starts a download that already exists (same link or same file).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum DuplicateAction {
    #[default]
    Ask,
    AddNumbered,
    Overwrite,
    ShowOrResume,
}

impl DuplicateAction {
    pub const ALL: [DuplicateAction; 4] = [
        DuplicateAction::Ask,
        DuplicateAction::AddNumbered,
        DuplicateAction::Overwrite,
        DuplicateAction::ShowOrResume,
    ];

    pub fn label(self) -> &'static str {
        match self {
            DuplicateAction::Ask => "Ask me every time",
            DuplicateAction::AddNumbered => "Add with a numbered file name",
            DuplicateAction::Overwrite => "Overwrite the existing file",
            DuplicateAction::ShowOrResume => "Show complete dialog / resume existing",
        }
    }
}

impl Default for AppSettings {
    fn default() -> Self {
        let base_dir = dirs::download_dir()
            .or_else(|| dirs::home_dir().map(|h| h.join("Downloads")))
            .unwrap_or_else(|| PathBuf::from("."));

        let mut category_dirs = HashMap::new();
        for cat in Category::TREE_ORDER {
            category_dirs.insert(cat, base_dir.join(cat.default_subfolder()));
        }
        category_dirs.insert(Category::General, base_dir.clone());

        Self {
            default_save_dir: base_dir,
            category_dirs,
            default_max_connections: 8,
            max_concurrent_downloads: 4,
            speed_limiter_enabled: false,
            speed_limit_kbps: 1024,
            clipboard_monitor_enabled: false,
            auto_capture_extensions: vec![
                "zip", "rar", "7z", "tar", "gz", "xz", "bz2", "zst", "pdf", "doc", "docx",
                "xls", "xlsx", "ppt", "pptx", "mp3", "flac", "wav", "ogg", "m4a", "aac", "mp4",
                "mkv", "webm", "avi", "mov", "flv", "iso", "deb", "rpm", "appimage", "exe",
                "msi", "dmg", "apk", "bin",
            ]
            .into_iter()
            .map(String::from)
            .collect(),
            user_agent: "Mozilla/5.0 (X11; Linux x86_64) IDM-RS/0.3".to_string(),
            proxy_mode: ProxyMode::None,
            proxy_host: String::new(),
            proxy_port: 8080,
            proxy_user: String::new(),
            proxy_pass: String::new(),
            show_progress_on_start: true,
            remember_last_category_path: true,
            retry_attempts: 5,
            browser_integration_enabled: true,
            show_complete_dialog: true,
            duplicate_action: DuplicateAction::Ask,
            browser_setup_prompted: false,
            browser_setup_skip_missing: false,
        }
    }
}

impl AppSettings {
    pub fn save_dir_for(&self, category: Category) -> PathBuf {
        self.category_dirs
            .get(&category)
            .cloned()
            .unwrap_or_else(|| {
                if category == Category::General {
                    self.default_save_dir.clone()
                } else {
                    self.default_save_dir.join(category.default_subfolder())
                }
            })
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum SortColumn {
    FileName,
    Size,
    Status,
    TimeLeft,
    TransferRate,
    LastTry,
    Description,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct PersistedState {
    pub tasks: Vec<DownloadTask>,
    #[serde(default)]
    pub settings: AppSettings,
}
