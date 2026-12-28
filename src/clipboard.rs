use crate::classify::url_matches_capture_extensions;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{mpsc, Arc};
use std::time::Duration;

/// Non-blocking clipboard monitor.
/// Reads clipboard text on a background thread only when monitoring is enabled so
/// OS clipboard IPC / Win32 `OpenClipboard` never fights UI copy actions or stalls startup!
pub struct ClipboardMonitor {
    rx: mpsc::Receiver<String>,
    active: Arc<AtomicBool>,
    last_seen: String,
}

impl Default for ClipboardMonitor {
    fn default() -> Self {
        let (tx, rx) = mpsc::channel();
        let active = Arc::new(AtomicBool::new(false));
        let active_bg = active.clone();
        let initial = std::thread::Builder::new()
            .name("idm-rs-clipboard".to_string())
            .spawn(move || {
                // Let the window & Win32 COM/OLE finish initializing before touching clipboard.
                std::thread::sleep(Duration::from_millis(1500));
                let mut cb: Option<arboard::Clipboard> = None;
                let mut prev = String::new();
                loop {
                    if !active_bg.load(Ordering::Relaxed) {
                        std::thread::sleep(Duration::from_millis(1200));
                        continue;
                    }
                    if cb.is_none() {
                        cb = arboard::Clipboard::new().ok();
                        if let Some(c) = cb.as_mut() {
                            if let Ok(text) = c.get_text() {
                                prev = text.clone();
                                if !prev.is_empty() && tx.send(prev.clone()).is_err() {
                                    break;
                                }
                            }
                        }
                    } else if let Some(clipboard) = cb.as_mut() {
                        if let Ok(text) = clipboard.get_text() {
                            if text != prev {
                                prev = text.clone();
                                if tx.send(text).is_err() {
                                    break;
                                }
                            }
                        }
                    }
                    std::thread::sleep(Duration::from_millis(1200));
                }
            });
        let _ = initial;
        Self {
            rx,
            active,
            last_seen: String::new(),
        }
    }
}

impl ClipboardMonitor {
    fn drain(&mut self) -> Option<String> {
        let mut latest = None;
        while let Ok(text) = self.rx.try_recv() {
            latest = Some(text);
        }
        latest
    }

    /// Checks clipboard non-blockingly; returns a newly copied matching download URL if found.
    pub fn poll(&mut self, enabled: bool, extensions: &[String]) -> Option<String> {
        self.active.store(enabled, Ordering::Relaxed);
        let Some(raw) = self.drain() else {
            return None;
        };
        let text = raw.trim().to_string();
        if text.is_empty() || text == self.last_seen {
            return None;
        }
        let first_seed = self.last_seen.is_empty();
        self.last_seen = text.clone();

        if !enabled || first_seed {
            return None;
        }
        if text.len() > 2048 || text.contains('\n') || text.contains(' ') {
            return None;
        }
        if url_matches_capture_extensions(&text, extensions) {
            Some(text)
        } else {
            None
        }
    }

    pub fn current_url_hint(&mut self) -> Option<String> {
        if let Some(raw) = self.drain() {
            self.last_seen = raw.trim().to_string();
        }
        let text = self.last_seen.trim();
        if text.starts_with("http://") || text.starts_with("https://") {
            Some(text.to_string())
        } else {
            None
        }
    }
}
