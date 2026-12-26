use crate::ipc::socket_path;
use crate::media::{ffmpeg_available, ytdlp_available};
use crate::model::{AppSettings, Category, ProxyMode};
use crate::theme;
use eframe::egui::{self, Vec2};
use std::path::PathBuf;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OptionsTab {
    General,
    FileTypes,
    SaveTo,
    Connection,
    Proxy,
    SpeedLimiter,
    Browser,
}

pub struct OptionsDialog {
    pub open: bool,
    pub tab: OptionsTab,
    draft: AppSettings,
    file_types_text: String,
    proxy_port_text: String,
    speed_limit_text: String,
    selected_cat: Category,
    cached_tools: (bool, bool),
    open_browser_setup_requested: bool,
}

impl Default for OptionsDialog {
    fn default() -> Self {
        let draft = AppSettings::default();
        Self {
            open: false,
            tab: OptionsTab::General,
            file_types_text: draft.auto_capture_extensions.join(" "),
            proxy_port_text: draft.proxy_port.to_string(),
            speed_limit_text: draft.speed_limit_kbps.to_string(),
            selected_cat: Category::General,
            cached_tools: (false, false),
            open_browser_setup_requested: false,
            draft,
        }
    }
}

impl OptionsDialog {
    pub fn take_open_browser_setup(&mut self) -> bool {
        std::mem::take(&mut self.open_browser_setup_requested)
    }

    pub fn show(&mut self, current: &AppSettings) {
        self.draft = current.clone();
        self.file_types_text = current.auto_capture_extensions.join(" ");
        self.proxy_port_text = current.proxy_port.to_string();
        self.speed_limit_text = current.speed_limit_kbps.to_string();
        self.cached_tools = (ytdlp_available(), ffmpeg_available());
        self.open = true;
    }

    pub fn render(&mut self, ctx: &egui::Context) -> Option<AppSettings> {
        if !self.open {
            return None;
        }
        let mut saved = None;
        let mut keep_open = self.open;

        egui::Window::new("IDM-RS Configuration")
            .open(&mut keep_open)
            .collapsible(false)
            .resizable(false)
            .anchor(egui::Align2::CENTER_CENTER, Vec2::ZERO)
            .fixed_size(Vec2::new(560.0, 355.0))
            .frame(
                egui::Frame::window(&ctx.style())
                    .fill(theme::WINDOW_BG)
                    .inner_margin(egui::Margin::same(12)),
            )
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    ui.selectable_value(&mut self.tab, OptionsTab::General, "General");
                    ui.selectable_value(&mut self.tab, OptionsTab::FileTypes, "File Types");
                    ui.selectable_value(&mut self.tab, OptionsTab::SaveTo, "Save To");
                    ui.selectable_value(&mut self.tab, OptionsTab::Connection, "Connection");
                    ui.selectable_value(&mut self.tab, OptionsTab::Proxy, "Proxy / Socks");
                    ui.selectable_value(&mut self.tab, OptionsTab::SpeedLimiter, "Speed Limiter");
                    ui.selectable_value(&mut self.tab, OptionsTab::Browser, "Browser");
                });
                ui.separator();
                ui.add_space(6.0);

                match self.tab {
                    OptionsTab::General => {
                        ui.checkbox(
                            &mut self.draft.clipboard_monitor_enabled,
                            "Monitor clipboard for downloadable URLs",
                        );
                        ui.checkbox(
                            &mut self.draft.show_progress_on_start,
                            "Show download progress dialog when starting a download",
                        );
                        ui.checkbox(
                            &mut self.draft.show_complete_dialog,
                            "Show \"Download complete\" dialog when a download finishes",
                        );
                        ui.horizontal(|ui| {
                            ui.label("When a duplicate download is detected:");
                            egui::ComboBox::from_id_salt("opt_duplicate_action")
                                .selected_text(self.draft.duplicate_action.label())
                                .width(250.0)
                                .show_ui(ui, |ui| {
                                    for a in crate::model::DuplicateAction::ALL {
                                        ui.selectable_value(
                                            &mut self.draft.duplicate_action,
                                            a,
                                            a.label(),
                                        );
                                    }
                                });
                        });
                        ui.checkbox(
                            &mut self.draft.remember_last_category_path,
                            "Remember last save path per category",
                        );
                        ui.add_space(10.0);
                        ui.label("User-Agent:");
                        ui.add(
                            egui::TextEdit::singleline(&mut self.draft.user_agent)
                                .desired_width(470.0),
                        );
                    }
                    OptionsTab::FileTypes => {
                        ui.label("Automatically capture clipboard links with these extensions:");
                        ui.add_space(4.0);
                        ui.add(
                            egui::TextEdit::multiline(&mut self.file_types_text)
                                .desired_rows(7)
                                .desired_width(470.0),
                        );
                        ui.colored_label(
                            theme::TEXT_MUTED,
                            "Separate extensions with spaces (e.g. zip rar pdf mp4 iso).",
                        );
                    }
                    OptionsTab::SaveTo => {
                        ui.horizontal(|ui| {
                            ui.label("Category:");
                            egui::ComboBox::from_id_salt("opt_cat")
                                .selected_text(self.selected_cat.label())
                                .show_ui(ui, |ui| {
                                    for cat in Category::ALL {
                                        ui.selectable_value(&mut self.selected_cat, cat, cat.label());
                                    }
                                });
                        });
                        ui.add_space(6.0);
                        let mut dir_str = self
                            .draft
                            .save_dir_for(self.selected_cat)
                            .to_string_lossy()
                            .to_string();
                        ui.label("Default download directory for this category:");
                        if ui
                            .add(egui::TextEdit::singleline(&mut dir_str).desired_width(470.0))
                            .changed()
                        {
                            self.draft
                                .category_dirs
                                .insert(self.selected_cat, PathBuf::from(dir_str));
                        }
                    }
                    OptionsTab::Connection => {
                        egui::Grid::new("opt_conn_grid")
                            .num_columns(2)
                            .spacing([14.0, 8.0])
                            .show(ui, |ui| {
                                ui.label("Default max. connection number:");
                                ui.add(
                                    egui::Slider::new(
                                        &mut self.draft.default_max_connections,
                                        1..=32,
                                    ),
                                );
                                ui.end_row();

                                ui.label("Max. simultaneous downloads (Queue):");
                                ui.add(
                                    egui::Slider::new(
                                        &mut self.draft.max_concurrent_downloads,
                                        1..=16,
                                    ),
                                );
                                ui.end_row();

                                ui.label("Retry attempts per segment:");
                                ui.add(egui::Slider::new(&mut self.draft.retry_attempts, 1..=15));
                                ui.end_row();
                            });
                    }
                    OptionsTab::Proxy => {
                        ui.horizontal(|ui| {
                            ui.radio_value(&mut self.draft.proxy_mode, ProxyMode::None, "No proxy");
                            ui.radio_value(&mut self.draft.proxy_mode, ProxyMode::Http, "HTTP");
                            ui.radio_value(&mut self.draft.proxy_mode, ProxyMode::Socks5, "SOCKS5");
                        });
                        ui.add_space(8.0);
                        ui.add_enabled_ui(self.draft.proxy_mode != ProxyMode::None, |ui| {
                            egui::Grid::new("opt_proxy_grid")
                                .num_columns(2)
                                .spacing([12.0, 6.0])
                                .show(ui, |ui| {
                                    ui.label("Address:");
                                    ui.add(
                                        egui::TextEdit::singleline(&mut self.draft.proxy_host)
                                            .desired_width(240.0),
                                    );
                                    ui.end_row();
                                    ui.label("Port:");
                                    ui.add(
                                        egui::TextEdit::singleline(&mut self.proxy_port_text)
                                            .desired_width(80.0),
                                    );
                                    ui.end_row();
                                    ui.label("User name:");
                                    ui.add(
                                        egui::TextEdit::singleline(&mut self.draft.proxy_user)
                                            .desired_width(180.0),
                                    );
                                    ui.end_row();
                                    ui.label("Password:");
                                    ui.add(
                                        egui::TextEdit::singleline(&mut self.draft.proxy_pass)
                                            .password(true)
                                            .desired_width(180.0),
                                    );
                                    ui.end_row();
                                });
                        });
                    }
                    OptionsTab::SpeedLimiter => {
                        ui.checkbox(
                            &mut self.draft.speed_limiter_enabled,
                            "Turn on global Speed Limiter",
                        );
                        ui.add_space(6.0);
                        ui.horizontal(|ui| {
                            ui.label("Maximum download speed:");
                            ui.add_enabled(
                                self.draft.speed_limiter_enabled,
                                egui::TextEdit::singleline(&mut self.speed_limit_text)
                                    .desired_width(90.0),
                            );
                            ui.label("KB/sec");
                        });
                    }
                    OptionsTab::Browser => {
                        ui.checkbox(
                            &mut self.draft.browser_integration_enabled,
                            "Accept downloads sent from Chrome / Brave / Edge / Firefox extension",
                        );
                        ui.add_space(6.0);
                        ui.horizontal(|ui| {
                            ui.label("IPC socket:");
                            ui.monospace(socket_path().to_string_lossy().to_string());
                        });
                        ui.add_space(6.0);
                        ui.horizontal(|ui| {
                            let (has_yt, has_ff) = self.cached_tools;
                            ui.label("YouTube/Media tools:");
                            if has_yt {
                                ui.colored_label(theme::TEXT_GREEN, "yt-dlp OK");
                            } else {
                                ui.colored_label(theme::TEXT_RED, "yt-dlp missing");
                            }
                            ui.separator();
                            if has_ff {
                                ui.colored_label(theme::TEXT_GREEN, "ffmpeg OK");
                            } else {
                                ui.colored_label(theme::TEXT_RED, "ffmpeg missing");
                            }
                        });
                        if !self.cached_tools.0 || !self.cached_tools.1 {
                            #[cfg(windows)]
                            let tip = "Install with: winget install yt-dlp.yt-dlp Gyan.FFmpeg (or run setup-browser.ps1)";
                            #[cfg(not(windows))]
                            let tip = "Install with: sudo apt install -y ffmpeg (yt-dlp auto-updates via ./install.sh)";
                            ui.colored_label(theme::TEXT_MUTED, tip);
                        }
                        ui.add_space(8.0);
                        ui.strong("Browser Extension Setup (Manual):");
                        ui.label("1. Chrome/Brave/Edge: Open chrome://extensions -> Developer mode -> Load unpacked -> select the extension/ folder.");
                        ui.label("2. Copy the Extension ID and paste it inside the Connect Browser Extension popup.");
                        ui.label("3. Firefox: Open about:debugging -> Load Temporary Add-on -> select extension/manifest.firefox.json");
                        ui.add_space(6.0);
                        if ui.button("Open Browser Setup & Update yt-dlp...").clicked() {
                            self.open_browser_setup_requested = true;
                        }
                    }
                }

                ui.with_layout(egui::Layout::bottom_up(egui::Align::Center), |ui| {
                    ui.horizontal(|ui| {
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if ui.button("Cancel").clicked() {
                                self.open = false;
                            }
                            if ui.button("OK").clicked() {
                                self.draft.auto_capture_extensions = self
                                    .file_types_text
                                    .split_whitespace()
                                    .map(|s| s.trim_start_matches('.').to_ascii_lowercase())
                                    .filter(|s| !s.is_empty())
                                    .collect();
                                if let Ok(p) = self.proxy_port_text.trim().parse::<u16>() {
                                    self.draft.proxy_port = p;
                                }
                                if let Ok(k) = self.speed_limit_text.trim().parse::<u64>() {
                                    self.draft.speed_limit_kbps = k.max(1);
                                }
                                saved = Some(self.draft.clone());
                                self.open = false;
                            }
                        });
                    });
                    ui.separator();
                });
            });

        if !keep_open {
            self.open = false;
        }
        saved
    }
}
