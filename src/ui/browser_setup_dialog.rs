use crate::browser_setup::{
    detect_extension_dir, is_browser_host_registered, register_browser_extension,
    spawn_ytdlp_update,
};
use crate::media::{ffmpeg_available, ytdlp_available};
use crate::model::AppSettings;
use crate::theme;
use eframe::egui::{self, Color32, Margin, RichText, Stroke, Vec2};
use std::path::PathBuf;
use std::sync::Arc;
use tokio::sync::mpsc;

pub struct BrowserSetupDialog {
    pub open: bool,
    ext_id_input: String,
    ext_dir: Option<PathBuf>,
    host_registered: bool,
    cached_tools: (bool, bool),
    status_msg: Option<(bool, String)>,
    connecting: bool,
    connect_rx: Option<mpsc::UnboundedReceiver<Result<String, String>>>,
    updating_ytdlp: bool,
    update_rx: Option<mpsc::UnboundedReceiver<Result<String, String>>>,
}

impl Default for BrowserSetupDialog {
    fn default() -> Self {
        Self {
            open: false,
            ext_id_input: String::new(),
            ext_dir: None,
            host_registered: false,
            cached_tools: (false, false),
            status_msg: None,
            connecting: false,
            connect_rx: None,
            updating_ytdlp: false,
            update_rx: None,
        }
    }
}

pub enum BrowserSetupEvent {
    Dismissed { dont_ask_again: bool },
    Connected(String),
}

impl BrowserSetupDialog {
    pub fn show(&mut self) {
        self.ext_dir = detect_extension_dir();
        self.host_registered = is_browser_host_registered();
        self.cached_tools = (ytdlp_available(), ffmpeg_available());
        self.status_msg = None;
        self.open = true;
    }

    pub fn is_busy(&self) -> bool {
        self.connecting || self.updating_ytdlp
    }

    pub fn render(
        &mut self,
        ctx: &egui::Context,
        rt: &Arc<tokio::runtime::Runtime>,
        settings: &AppSettings,
    ) -> Option<BrowserSetupEvent> {
        let mut event = None;

        if let Some(rx) = self.connect_rx.as_mut() {
            if let Ok(res) = rx.try_recv() {
                self.connecting = false;
                self.connect_rx = None;
                match res {
                    Ok(msg) => {
                        self.host_registered = true;
                        self.status_msg = Some((true, msg.clone()));
                        event = Some(BrowserSetupEvent::Connected(msg));
                    }
                    Err(err) => {
                        self.status_msg = Some((false, err));
                    }
                }
            }
        }

        if let Some(rx) = self.update_rx.as_mut() {
            if let Ok(res) = rx.try_recv() {
                self.updating_ytdlp = false;
                self.update_rx = None;
                self.cached_tools = (ytdlp_available(), ffmpeg_available());
                self.status_msg = Some(match res {
                    Ok(msg) => (true, msg),
                    Err(err) => (false, err),
                });
            }
        }

        if !self.open {
            return event;
        }

        if self.ext_dir.is_none() {
            self.ext_dir = detect_extension_dir();
        }

        if ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
            self.open = false;
            return Some(BrowserSetupEvent::Dismissed {
                dont_ask_again: false,
            });
        }

        let mut keep_open = self.open;

        egui::Window::new("Connect Browser Extension (Manual Setup)")
            .id(egui::Id::new("browser_setup_modal"))
            .order(egui::Order::Foreground)
            .open(&mut keep_open)
            .collapsible(false)
            .resizable(false)
            .anchor(egui::Align2::CENTER_CENTER, Vec2::ZERO)
            .default_width(530.0)
            .auto_sized()
            .frame(
                egui::Frame::window(&ctx.style())
                    .fill(theme::WINDOW_BG)
                    .corner_radius(egui::CornerRadius::same(10))
                    .stroke(Stroke::new(1.0_f32, theme::BORDER_DARK))
                    .inner_margin(Margin::same(16)),
            )
            .show(ctx, |ui| {
                ui.label(
                    RichText::new(
                        "Browser extension setup is manual because Chrome, Brave, Edge, and Firefox \
                         require you to load unpacked extensions directly.",
                    )
                    .size(12.0)
                    .color(theme::TEXT_DARK),
                );
                if self.host_registered {
                    ui.colored_label(
                        theme::TEXT_GREEN,
                        "Host status: Connected (com.idmrs.host manifest found)",
                    );
                } else {
                    ui.colored_label(
                        Color32::from_rgb(190, 60, 20),
                        "Host status: Not connected yet — paste your Extension ID below and click Connect Browser.",
                    );
                }
                ui.add_space(8.0);

                egui::Frame::new()
                    .fill(theme::PANE_WHITE)
                    .corner_radius(egui::CornerRadius::same(6))
                    .stroke(Stroke::new(1.0_f32, theme::BORDER_MID))
                    .inner_margin(Margin::same(12))
                    .show(ui, |ui| {
                        ui.set_min_width(ui.available_width());

                        // Step 1
                        ui.strong("1. Open your browser's Extensions page");
                        ui.horizontal(|ui| {
                            for (label, url) in [
                                ("Chrome", "chrome://extensions"),
                                ("Brave", "brave://extensions"),
                                ("Edge", "edge://extensions"),
                                ("Firefox", "about:debugging"),
                            ] {
                                if ui.small_button(format!("Copy {label}")).clicked() {
                                    ctx.copy_text(url.to_string());
                                    self.status_msg = Some((
                                        true,
                                        format!("Copied '{url}' — paste it into your browser address bar."),
                                    ));
                                }
                            }
                        });

                        ui.add_space(8.0);

                        // Step 2
                        ui.strong("2. Turn on Developer mode -> Load unpacked -> select this folder:");
                        let dir_text = self
                            .ext_dir
                            .as_ref()
                            .map(|p| p.to_string_lossy().to_string())
                            .unwrap_or_else(|| "extension/ (inside the IDM-RS folder)".to_string());
                        ui.horizontal(|ui| {
                            let mut readonly = dir_text.clone();
                            ui.add(
                                egui::TextEdit::singleline(&mut readonly)
                                    .desired_width(325.0)
                                    .font(egui::FontId::monospace(10.8)),
                            );
                            if ui.button("Copy").clicked() {
                                ctx.copy_text(dir_text.clone());
                                self.status_msg =
                                    Some((true, "Copied extension folder path.".to_string()));
                            }
                            if let Some(dir) = self.ext_dir.clone() {
                                if ui.button("Open").clicked() {
                                    let _ = open::that_detached(dir);
                                }
                            }
                        });
                        ui.label(
                            RichText::new(
                                "Firefox: about:debugging -> This Firefox -> Load Temporary Add-on -> manifest.firefox.json",
                            )
                            .size(10.8)
                            .color(theme::TEXT_MUTED),
                        );

                        ui.add_space(8.0);

                        // Step 3
                        ui.strong("3. Paste your Extension ID below to connect automatically:");
                        ui.horizontal(|ui| {
                            ui.add(
                                egui::TextEdit::singleline(&mut self.ext_id_input)
                                    .desired_width(335.0)
                                    .hint_text("e.g. ihgpmdkgphldoeidlapiahkagiaflbkj")
                                    .font(egui::FontId::monospace(11.4)),
                            );
                            let connect_label = if self.connecting {
                                "Connecting..."
                            } else {
                                "Connect Browser"
                            };
                            if ui
                                .add_enabled(!self.connecting, egui::Button::new(connect_label))
                                .clicked()
                            {
                                let raw_id = self.ext_id_input.clone();
                                let (tx, rx) = mpsc::unbounded_channel();
                                self.connecting = true;
                                self.connect_rx = Some(rx);
                                self.status_msg =
                                    Some((true, "Registering browser native messaging host...".to_string()));
                                rt.spawn_blocking(move || {
                                    let _ = tx.send(register_browser_extension(&raw_id));
                                });
                            }
                        });
                    });

                ui.add_space(10.0);

                // Bundled media tools status + one-click yt-dlp updater
                ui.horizontal(|ui| {
                    let (has_yt, has_ff) = self.cached_tools;
                    ui.label("Media tools:");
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
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        let btn_label = if self.updating_ytdlp {
                            "Updating yt-dlp..."
                        } else {
                            "Update yt-dlp"
                        };
                        if ui
                            .add_enabled(!self.updating_ytdlp, egui::Button::new(btn_label))
                            .clicked()
                        {
                            self.updating_ytdlp = true;
                            self.status_msg =
                                Some((true, "Downloading latest official yt-dlp...".to_string()));
                            self.update_rx = Some(spawn_ytdlp_update(rt, settings.clone()));
                        }
                    });
                });

                if let Some((ok, msg)) = &self.status_msg {
                    ui.add_space(6.0);
                    let color = if *ok {
                        theme::TEXT_GREEN
                    } else {
                        Color32::from_rgb(190, 40, 40)
                    };
                    ui.colored_label(color, msg);
                }

                ui.add_space(10.0);
                ui.separator();
                ui.horizontal(|ui| {
                    if ui.button("Don't ask again").clicked() {
                        self.open = false;
                        event = Some(BrowserSetupEvent::Dismissed {
                            dont_ask_again: true,
                        });
                    }
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ui.button("Done").clicked() {
                            self.open = false;
                            event = Some(BrowserSetupEvent::Dismissed {
                                dont_ask_again: false,
                            });
                        }
                    });
                });
            });

        if !keep_open && self.open {
            self.open = false;
            event = Some(BrowserSetupEvent::Dismissed {
                dont_ask_again: false,
            });
        }

        event
    }
}
