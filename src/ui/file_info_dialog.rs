use crate::classify::{
    classify_filename, extract_filename_from_url, format_bytes, looks_like_opaque_filename,
    sanitize_filename,
};
use crate::engine::RequestHeaders;
use crate::icons::{self, WindowBtn};
use crate::ipc::BrowserDownloadRequest;
use crate::manager::{DownloadManager, UiProbeEvent};
use crate::media::{ffmpeg_available, is_video_site_url, ytdlp_available};
use crate::model::{Category, MediaFormat, ProbeResult};
use crate::theme;
use eframe::egui::{self, Vec2};
use std::path::PathBuf;
use tokio::sync::mpsc;

pub struct FileInfoDialog {
    pub open: bool,
    pub url: String,
    pub file_name: String,
    pub save_dir: String,
    pub category: Category,
    pub description: String,
    pub remember_path: bool,
    pub referer: Option<String>,
    pub cookies: Option<String>,
    pub user_agent: Option<String>,
    pub auth_user: Option<String>,
    pub auth_password: Option<String>,
    pub is_media_site: bool,
    pub media_format: MediaFormat,
    pub probing: bool,
    pub probe_error: Option<String>,
    pub probe_result: Option<ProbeResult>,
    pub open_home_requested: bool,
    cached_tools: (bool, bool),
    last_sent_title: String,
    probe_rx: Option<mpsc::UnboundedReceiver<UiProbeEvent>>,
}

impl Default for FileInfoDialog {
    fn default() -> Self {
        Self {
            open: false,
            url: String::new(),
            file_name: String::new(),
            save_dir: String::new(),
            category: Category::General,
            description: String::new(),
            remember_path: false,
            referer: None,
            cookies: None,
            user_agent: None,
            auth_user: None,
            auth_password: None,
            is_media_site: false,
            media_format: MediaFormat::VideoBest,
            probing: false,
            probe_error: None,
            probe_result: None,
            open_home_requested: false,
            cached_tools: (false, false),
            last_sent_title: String::new(),
            probe_rx: None,
        }
    }
}

pub struct FileInfoSubmit {
    pub url: String,
    pub file_name: String,
    pub save_dir: PathBuf,
    pub category: Category,
    pub description: String,
    pub remember_path: bool,
    pub probe: Option<ProbeResult>,
    pub referer: Option<String>,
    pub cookies: Option<String>,
    pub user_agent: Option<String>,
    pub media_format: Option<MediaFormat>,
    pub auth_user: Option<String>,
    pub auth_password: Option<String>,
    pub start_now: bool,
}

impl FileInfoDialog {
    pub fn open_for_url(
        &mut self,
        manager: &DownloadManager,
        url: String,
        auth_user: Option<String>,
        auth_password: Option<String>,
    ) {
        self.open_internal(
            manager,
            url,
            None,
            None,
            None,
            None,
            None,
            None,
            auth_user,
            auth_password,
            None,
            None,
        );
    }

    pub fn open_from_browser(&mut self, manager: &DownloadManager, req: BrowserDownloadRequest) {
        let fmt = req.media_format.as_deref().and_then(MediaFormat::from_wire_str);
        let hint_name = req.filename.or_else(|| {
            req.title.map(|t| {
                let clean = sanitize_filename(&t);
                if let Some(f) = fmt {
                    format!("{clean}.{}", f.extension())
                } else {
                    clean
                }
            })
        });
        self.open_internal(
            manager,
            req.url,
            hint_name,
            req.referrer,
            req.cookies,
            req.user_agent,
            req.mime_type,
            req.total_size,
            None,
            None,
            fmt,
            Some("Captured from browser".to_string()),
        );
    }

    #[allow(clippy::too_many_arguments)]
    fn open_internal(
        &mut self,
        manager: &DownloadManager,
        url: String,
        filename_hint: Option<String>,
        referer: Option<String>,
        cookies: Option<String>,
        user_agent: Option<String>,
        mime_hint: Option<String>,
        size_hint: Option<u64>,
        auth_user: Option<String>,
        auth_password: Option<String>,
        format_hint: Option<MediaFormat>,
        desc_hint: Option<String>,
    ) {
        let is_media = format_hint.is_some() || is_video_site_url(&url);
        let chosen_fmt = format_hint.unwrap_or(MediaFormat::VideoBest);

        let guess_name = filename_hint
            .filter(|s| !s.trim().is_empty())
            .map(|s| sanitize_filename(&s))
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| {
                if is_media {
                    format!("video.{}", chosen_fmt.extension())
                } else {
                    extract_filename_from_url(&url)
                }
            });

        let guess_cat = if is_media {
            chosen_fmt.default_category()
        } else {
            classify_filename(&guess_name, mime_hint.as_deref())
        };
        let guess_dir = manager.settings.save_dir_for(guess_cat);

        self.open = true;
        self.url = url.clone();
        self.file_name = guess_name.clone();
        self.category = guess_cat;
        self.save_dir = guess_dir.to_string_lossy().to_string();
        self.description = desc_hint.unwrap_or_default();
        self.remember_path = manager.settings.remember_last_category_path;
        self.referer = referer.clone();
        self.cookies = cookies.clone();
        self.user_agent = user_agent.clone();
        self.auth_user = auth_user.clone();
        self.auth_password = auth_password.clone();
        self.is_media_site = is_media;
        self.media_format = chosen_fmt;
        self.cached_tools = if is_media {
            (ytdlp_available(), ffmpeg_available())
        } else {
            (false, false)
        };
        self.last_sent_title.clear();
        self.probe_error = None;
        self.probe_result = size_hint.map(|sz| ProbeResult {
            final_url: url.clone(),
            file_name: guess_name,
            total_size: Some(sz),
            resumable: true,
            mime_type: mime_hint,
            etag: None,
            last_modified: None,
            category: guess_cat,
        });

        if is_media {
            self.probing = false;
            self.probe_rx = None;
        } else {
            self.probing = true;
            let (tx, rx) = mpsc::unbounded_channel();
            self.probe_rx = Some(rx);
            manager.probe_async(
                url,
                RequestHeaders {
                    referer,
                    cookies,
                    user_agent,
                    auth_user,
                    auth_password,
                },
                tx,
            );
        }
    }

    pub fn poll_probe(&mut self, manager: &DownloadManager) {
        let Some(rx) = self.probe_rx.as_mut() else {
            return;
        };
        if let Ok(UiProbeEvent::Done(res)) = rx.try_recv() {
            self.probing = false;
            self.probe_rx = None;
            match res {
                Ok(info) => {
                    // Always upgrade placeholder or opaque UUID/hash filenames (e.g. GitHub/S3 redirects)
                    // once the server returns the real Content-Disposition filename.
                    let current_opaque = looks_like_opaque_filename(&self.file_name);
                    let probed_better = !info.file_name.is_empty()
                        && !looks_like_opaque_filename(&info.file_name);
                    if current_opaque || (self.file_name.is_empty() && !info.file_name.is_empty())
                        || (!self.file_name.contains('.') && info.file_name.contains('.') && probed_better)
                    {
                        self.file_name = info.file_name.clone();
                    }
                    self.category = info.category;
                    self.save_dir = manager
                        .settings
                        .save_dir_for(info.category)
                        .to_string_lossy()
                        .to_string();
                    self.url = info.final_url.clone();
                    self.probe_result = Some(info);
                }
                Err(err) => {
                    self.probe_error = Some(err);
                }
            }
        }
    }

    pub fn render(
        &mut self,
        ctx: &egui::Context,
        manager: &DownloadManager,
        as_root_window: bool,
    ) -> (Option<FileInfoSubmit>, Option<f32>) {
        if !self.open {
            return (None, None);
        }
        self.poll_probe(manager);

        let mut submit = None;
        let dlg_title = if self.is_media_site {
            "Download Video / Audio Info"
        } else {
            "Download File Info"
        };
        let dlg_h = if self.is_media_site { 386.0 } else { 352.0 };
        let dlg_size = Vec2::new(536.0, dlg_h);
        let mut close_clicked = false;

        if as_root_window && self.last_sent_title != dlg_title {
            ctx.send_viewport_cmd(egui::ViewportCommand::Title(dlg_title.to_string()));
            self.last_sent_title = dlg_title.to_string();
        }

        let mut render_content = |vctx: &egui::Context, ui: &mut egui::Ui| {
                    // Custom modern draggable rounded header
                    egui::Frame::new()
                        .fill(theme::TITLEBAR_BG)
                        .corner_radius(egui::CornerRadius {
                            nw: if as_root_window { theme::OUTER_TITLE_RADIUS } else { 9 },
                            ne: if as_root_window { theme::OUTER_TITLE_RADIUS } else { 9 },
                            sw: 0,
                            se: 0,
                        })
                        .inner_margin(egui::Margin::symmetric(12, 6))
                        .show(ui, |ui| {
                            ui.horizontal(|ui| {
                                if icons::draw_app_logo_button(ui, 16.0)
                                    .on_hover_text("Open IDM Home")
                                    .clicked()
                                {
                                    self.open_home_requested = true;
                                }
                                ui.add_space(4.0);
                                let drag_w = (ui.available_width() - 40.0).max(40.0);
                                let (dr, dr_resp) = ui.allocate_exact_size(
                                    Vec2::new(drag_w, 22.0),
                                    egui::Sense::click_and_drag(),
                                );
                                ui.painter().text(
                                    dr.left_center(),
                                    egui::Align2::LEFT_CENTER,
                                    dlg_title,
                                    egui::FontId::proportional(12.2),
                                    theme::TEXT_DARK,
                                );
                                if as_root_window
                                    && dr_resp.drag_started_by(egui::PointerButton::Primary)
                                {
                                    vctx.send_viewport_cmd(egui::ViewportCommand::StartDrag);
                                }
                                ui.with_layout(
                                    egui::Layout::right_to_left(egui::Align::Center),
                                    |ui| {
                                        if icons::window_control_button(ui, WindowBtn::Close)
                                            .on_hover_text("Cancel")
                                            .clicked()
                                        {
                                            close_clicked = true;
                                        }
                                    },
                                );
                            });
                        });

                    egui::Frame::new()
                        .inner_margin(egui::Margin::same(14))
                        .show(ui, |ui| {
                            ui.spacing_mut().item_spacing.y = 4.0;
                            egui::Grid::new("file_info_grid")
                                .num_columns(2)
                                .spacing([10.0, 6.0])
                                .show(ui, |ui| {
                                    ui.label("URL:");
                                    ui.add(
                                        egui::TextEdit::singleline(&mut self.url)
                                            .desired_width(405.0)
                                            .interactive(false),
                                    );
                                    ui.end_row();

                                    if self.is_media_site {
                                        ui.label("Quality:");
                                        let prev_fmt = self.media_format;
                                        egui::ComboBox::from_id_salt("fi_media_fmt")
                                            .selected_text(self.media_format.label())
                                            .width(275.0)
                                            .show_ui(ui, |ui| {
                                                for fmt in MediaFormat::ALL {
                                                    ui.selectable_value(
                                                        &mut self.media_format,
                                                        fmt,
                                                        fmt.label(),
                                                    );
                                                }
                                            });
                                        if self.media_format != prev_fmt {
                                            self.category = self.media_format.default_category();
                                            self.save_dir = manager
                                                .settings
                                                .save_dir_for(self.category)
                                                .to_string_lossy()
                                                .to_string();
                                            if let Some((stem, _)) = self.file_name.rsplit_once('.')
                                            {
                                                self.file_name = format!(
                                                    "{stem}.{}",
                                                    self.media_format.extension()
                                                );
                                            }
                                        }
                                        ui.end_row();
                                    }

                                    ui.label("Category:");
                                    let prev_cat = self.category;
                                    egui::ComboBox::from_id_salt("fi_category")
                                        .selected_text(self.category.label())
                                        .width(180.0)
                                        .show_ui(ui, |ui| {
                                            for cat in Category::ALL {
                                                ui.selectable_value(
                                                    &mut self.category,
                                                    cat,
                                                    cat.label(),
                                                );
                                            }
                                        });
                                    if self.category != prev_cat {
                                        self.save_dir = manager
                                            .settings
                                            .save_dir_for(self.category)
                                            .to_string_lossy()
                                            .to_string();
                                    }
                                    ui.end_row();

                                    ui.label("File name:");
                                    ui.add(
                                        egui::TextEdit::singleline(&mut self.file_name)
                                            .desired_width(405.0),
                                    );
                                    ui.end_row();

                                    ui.label("Save As:");
                                    ui.horizontal(|ui| {
                                        ui.add(
                                            egui::TextEdit::singleline(&mut self.save_dir)
                                                .desired_width(345.0),
                                        );
                                        if ui.button("...").on_hover_text("Browse folder").clicked()
                                        {
                                            let picked = manager.rt.block_on(async {
                                                rfd::AsyncFileDialog::new()
                                                    .set_directory(&self.save_dir)
                                                    .pick_folder()
                                                    .await
                                            });
                                            if let Some(folder) = picked {
                                                self.save_dir =
                                                    folder.path().to_string_lossy().to_string();
                                            }
                                        }
                                    });
                                    ui.end_row();

                                    ui.label("");
                                    ui.checkbox(
                                        &mut self.remember_path,
                                        format!(
                                            "Remember this path for \"{}\" category",
                                            self.category.label()
                                        ),
                                    );
                                    ui.end_row();

                                    ui.label("Description:");
                                    ui.add(
                                        egui::TextEdit::singleline(&mut self.description)
                                            .desired_width(405.0),
                                    );
                                    ui.end_row();
                                });

                            ui.add_space(6.0);
                            if self.is_media_site {
                                let (has_yt, has_ff) = self.cached_tools;
                                if has_yt && has_ff {
                                    ui.colored_label(
                                        theme::TEXT_GREEN,
                                        "YouTube/Media engine ready (yt-dlp + ffmpeg detected).",
                                    );
                                } else {
                                    ui.colored_label(
                                        theme::TEXT_RED,
                                        "Install yt-dlp & ffmpeg for YouTube/MP3: sudo apt install -y yt-dlp ffmpeg",
                                    );
                                }
                            } else {
                                ui.horizontal(|ui| {
                                    if self.probing {
                                        ui.spinner();
                                        ui.colored_label(
                                            theme::TEXT_BLUE,
                                            "Checking file size and resume support...",
                                        );
                                    } else if let Some(info) = &self.probe_result {
                                        let size_text = info
                                            .total_size
                                            .map(format_bytes)
                                            .unwrap_or_else(|| "Unknown".to_string());
                                        ui.strong(format!("Size: {size_text}"));
                                        ui.separator();
                                        if info.resumable {
                                            ui.colored_label(theme::TEXT_GREEN, "Resume: Yes");
                                        } else {
                                            ui.colored_label(theme::TEXT_RED, "Resume: No");
                                        }
                                    } else if let Some(err) = &self.probe_error {
                                        ui.colored_label(
                                            theme::TEXT_RED,
                                            format!("Probe warning: {err}"),
                                        );
                                    }
                                    if self.cookies.as_deref().is_some_and(|c| !c.is_empty()) {
                                        ui.separator();
                                        ui.colored_label(theme::TEXT_BLUE, "Cookies attached");
                                    }
                                });
                            }

                            ui.add_space(10.0);
                            ui.separator();
                            ui.add_space(6.0);
                            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                if ui.button("Cancel").clicked() {
                                    close_clicked = true;
                                }
                                if ui.button("Start Download").clicked() {
                                    submit = Some(self.build_submit(true));
                                }
                                if ui.button("Download Later").clicked() {
                                    submit = Some(self.build_submit(false));
                                }
                            });
                        });
        };

        let mut measured_h = None;
        if as_root_window {
            egui::CentralPanel::default()
                .frame(
                    egui::Frame::new()
                        .fill(theme::WINDOW_BG)
                        .corner_radius(egui::CornerRadius::same(theme::OUTER_WINDOW_RADIUS))
                        .stroke(egui::Stroke::new(1.0_f32, theme::BORDER_DARK))
                        .inner_margin(egui::Margin::same(1)),
                )
                .show(ctx, |ui| {
                    let resp = ui.vertical(|ui| {
                        ui.spacing_mut().item_spacing.y = 0.0;
                        render_content(ctx, ui);
                    });
                    measured_h = Some(resp.response.rect.height().ceil() + 2.0);
                });
        } else {
            egui::Window::new("idm_fi_embedded")
                .id(egui::Id::new("idm_fi_embedded"))
                .title_bar(false)
                .collapsible(false)
                .resizable(false)
                .anchor(egui::Align2::CENTER_CENTER, Vec2::ZERO)
                .fixed_size(dlg_size)
                .frame(
                    egui::Frame::window(&ctx.style())
                        .fill(theme::WINDOW_BG)
                        .corner_radius(egui::CornerRadius::same(10))
                        .stroke(egui::Stroke::new(1.0_f32, theme::BORDER_DARK))
                        .inner_margin(egui::Margin::same(0)),
                )
                .show(ctx, |ui| {
                    ui.vertical(|ui| {
                        ui.spacing_mut().item_spacing.y = 0.0;
                        render_content(ctx, ui);
                    });
                });
        }

        if close_clicked || submit.is_some() {
            self.open = false;
        }
        (submit, measured_h)
    }

    fn build_submit(&self, start_now: bool) -> FileInfoSubmit {
        FileInfoSubmit {
            url: self.url.trim().to_string(),
            file_name: if self.file_name.trim().is_empty() {
                if self.is_media_site {
                    format!("video.{}", self.media_format.extension())
                } else {
                    extract_filename_from_url(&self.url)
                }
            } else {
                self.file_name.trim().to_string()
            },
            save_dir: PathBuf::from(self.save_dir.trim()),
            category: self.category,
            description: self.description.trim().to_string(),
            remember_path: self.remember_path,
            probe: self.probe_result.clone(),
            referer: self.referer.clone(),
            cookies: self.cookies.clone(),
            user_agent: self.user_agent.clone(),
            media_format: self.is_media_site.then_some(self.media_format),
            auth_user: self.auth_user.clone(),
            auth_password: self.auth_password.clone(),
            start_now,
        }
    }
}
