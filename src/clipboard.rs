use crate::classify::url_matches_capture_extensions;
use std::sync::mpsc;
use std::time::Duration;

/// Non-blocking Wayland/X11 clipboard monitor.
/// Reads clipboard text on a background thread so `arboard` IPC never stalls the UI cursor!
pub struct ClipboardMonitor {
    rx: mpsc::Receiver<String>,
    last_seen: String,
}

impl Default for ClipboardMonitor {
    fn default() -> Self {
        let (tx, rx) = mpsc::channel();
        let initial = std::thread::Builder::new()
            .name("idm-rs-clipboard".to_string())
            .spawn(move || {
                let mut cb = arboard::Clipboard::new().ok();
                let mut prev = cb
                    .as_mut()
                    .and_then(|c| c.get_text().ok())
                    .unwrap_or_default();
                if !prev.is_empty() {
                    let _ = tx.send(prev.clone());
                }
                loop {
                    std::thread::sleep(Duration::from_millis(800));
                    let Some(clipboard) = cb.as_mut() else {
                        cb = arboard::Clipboard::new().ok();
                        continue;
                    };
                    if let Ok(text) = clipboard.get_text() {
                        if text != prev {
                            prev = text.clone();
                            if tx.send(text).is_err() {
                                break;
                            }
                        }
                    }
                }
            });
        let _ = initial;
        Self {
            rx,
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
