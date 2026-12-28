use crate::classify::{format_bytes, format_eta, format_speed};
use crate::icons::{self, WindowBtn};
use crate::model::{CompletionAction, DownloadStatus, DownloadTask, SegmentStatus};
use crate::theme;
use eframe::egui::{self, Color32, Margin, Rect, Stroke, Vec2};
use uuid::Uuid;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ProgressTab {
    DownloadStatus,
    SpeedLimiter,
    OptionsOnCompletion,
}

impl ProgressTab {
    fn index(self) -> usize {
        match self {
            ProgressTab::DownloadStatus => 0,
            ProgressTab::SpeedLimiter => 1,
            ProgressTab::OptionsOnCompletion => 2,
        }
    }

    fn from_index(i: usize) -> Self {
        match i {
            1 => ProgressTab::SpeedLimiter,
            2 => ProgressTab::OptionsOnCompletion,
            _ => ProgressTab::DownloadStatus,
        }
    }
}

pub struct ProgressWindowState {
    pub tab: ProgressTab,
    pub show_details: bool,
    pub limit_enabled_draft: bool,
    pub limit_kbps_draft: String,
    pub synced_from_task: bool,
    pub last_sent_title: String,
}

impl Default for ProgressWindowState {
    fn default() -> Self {
        Self {
            tab: ProgressTab::DownloadStatus,
            show_details: true,
            limit_enabled_draft: false,
            limit_kbps_draft: "512".to_string(),
            synced_from_task: false,
            last_sent_title: String::new(),
        }
    }
}

pub enum ProgressAction {
    Pause(Uuid),
    Resume(Uuid),
    CancelAndRemove(Uuid),
    OpenFile(Uuid),
    OpenFolder(Uuid),
    UpdateTaskLimit { id: Uuid, enabled: bool, kbps: u64 },
    UpdateCompletionAction { id: Uuid, action: CompletionAction },
    OpenHome,
    Close(Uuid),
}

pub fn render_progress_window(
    ctx: &egui::Context,
    task: &DownloadTask,
    ui_state: &mut ProgressWindowState,
    as_root_window: bool,
    minimize_on_close: bool,
) -> (Vec<ProgressAction>, Option<f32>) {
    if !ui_state.synced_from_task {
        ui_state.limit_enabled_draft = task.per_task_limit_enabled;
        ui_state.limit_kbps_draft = task.per_task_limit_kbps.to_string();
        ui_state.synced_from_task = true;
    }

    let mut actions = Vec::new();
    let title = match task.progress_fraction() {
        Some(f) if task.status != DownloadStatus::Complete => {
            format!("{:.0}% {}", f * 100.0, task.file_name)
        }
        _ if task.status == DownloadStatus::Complete => {
            format!("Download complete - {}", task.file_name)
        }
        _ => task.file_name.clone(),
    };

    // Accurate fallback height; root window also auto-fits exact measured content height!
    let target_h = if ui_state.show_details && ui_state.tab == ProgressTab::DownloadStatus {
        568.0
    } else {
        352.0
    };
    let target_size = Vec2::new(536.0, target_h);

    let mut close_clicked = false;
    let mut render_body = |vctx: &egui::Context, ui: &mut egui::Ui| {
                // Custom modern draggable rounded header bar with Minimize & Close
                egui::Frame::new()
                    .fill(theme::TITLEBAR_BG)
                    .corner_radius(egui::CornerRadius {
                        nw: if as_root_window { theme::OUTER_TITLE_RADIUS } else { 9 },
                        ne: if as_root_window { theme::OUTER_TITLE_RADIUS } else { 9 },
                        sw: 0,
                        se: 0,
                    })
                    .inner_margin(Margin::symmetric(12, 6))
                    .show(ui, |ui| {
                        ui.horizontal(|ui| {
                            if icons::draw_app_logo_button(ui, 16.0)
                                .on_hover_text("Open IDM Home")
                                .clicked()
                            {
                                actions.push(ProgressAction::OpenHome);
                            }
                            ui.add_space(4.0);
                            let drag_w = (ui.available_width() - 78.0).max(40.0);
                            let (dr, dr_resp) = ui.allocate_exact_size(
                                Vec2::new(drag_w, 22.0),
                                egui::Sense::click_and_drag(),
                            );
                            let truncated = if title.chars().count() > 54 {
                                let head: String = title.chars().take(51).collect();
                                format!("{head}...")
                            } else {
                                title.clone()
                            };
                            ui.painter().text(
                                dr.left_center(),
                                egui::Align2::LEFT_CENTER,
                                truncated,
                                egui::FontId::proportional(12.0),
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
                                    ui.spacing_mut().item_spacing.x = 3.0;
                                    if icons::window_control_button(ui, WindowBtn::Close)
                                        .on_hover_text(if minimize_on_close {
                                            "Minimize to taskbar (keeps downloading)"
                                        } else {
                                            "Close progress window"
                                        })
                                        .clicked()
                                    {
                                        if minimize_on_close {
                                            vctx.send_viewport_cmd(
                                                egui::ViewportCommand::Minimized(true),
                                            );
                                        } else {
                                            close_clicked = true;
                                        }
                                    }
                                    if icons::window_control_button(ui, WindowBtn::Minimize)
                                        .on_hover_text("Minimize")
                                        .clicked()
                                    {
                                        vctx.send_viewport_cmd(egui::ViewportCommand::Minimized(
                                            true,
                                        ));
                                    }
                                },
                            );
                        });
                    });

                egui::Frame::new()
                    .inner_margin(Margin::symmetric(12, 10))
                    .show(ui, |ui| {
                        ui.spacing_mut().item_spacing.y = 4.0;
                        // Connected rounded tabs
                        let labels = ["Download status", "Speed Limiter", "Options on completion"];
                        if let Some(idx) =
                            theme::classic_tab_strip(ui, &labels, ui_state.tab.index())
                        {
                            ui_state.tab = ProgressTab::from_index(idx);
                        }

                        // White connected tab body card
                        let card_border = Color32::from_rgb(172, 176, 184);
                        egui::Frame::new()
                            .fill(theme::PANE_WHITE)
                            .corner_radius(egui::CornerRadius {
                                nw: 0,
                                ne: 8,
                                sw: 8,
                                se: 8,
                            })
                            .stroke(Stroke::new(1.0_f32, card_border))
                            .inner_margin(Margin::same(12))
                            .show(ui, |ui| {
                                ui.set_min_width(ui.available_width());
                                match ui_state.tab {
                                    ProgressTab::DownloadStatus => {
                                        ui.add(
                                            egui::Label::new(
                                                egui::RichText::new(&task.url)
                                                    .color(theme::TEXT_DARK)
                                                    .size(11.5),
                                            )
                                            .truncate(),
                                        );
                                        ui.add_space(4.0);

                                        ui.scope(|ui| {
                                            ui.spacing_mut().interact_size.y = 15.0;
                                            egui::Grid::new(("prog_grid", task.id))
                                                .num_columns(2)
                                                .spacing([36.0, 2.0])
                                                .show(ui, |ui| {
                                                ui.label("Status");
                                                let (status_txt, status_col) = match task.status {
                                                    DownloadStatus::Complete => (
                                                        "Complete".to_string(),
                                                        theme::TEXT_GREEN,
                                                    ),
                                                    DownloadStatus::Error => {
                                                        (task.status_text(), theme::TEXT_RED)
                                                    }
                                                    DownloadStatus::Downloading => (
                                                        if task.status_detail.is_empty() {
                                                            "Receiving data...".to_string()
                                                        } else {
                                                            task.status_detail.clone()
                                                        },
                                                        theme::TEXT_BLUE,
                                                    ),
                                                    DownloadStatus::Connecting => {
                                                        (task.status_text(), theme::TEXT_BLUE)
                                                    }
                                                    _ => (task.status_text(), theme::TEXT_DARK),
                                                };
                                                ui.vertical(|ui| {
                                                    ui.set_max_width(340.0);
                                                    ui.add(
                                                        egui::Label::new(
                                                            egui::RichText::new(&status_txt)
                                                                .color(status_col),
                                                        )
                                                        .wrap(),
                                                    )
                                                    .on_hover_text(&status_txt);
                                                });
                                                ui.end_row();

                                                ui.label("File size");
                                                let size_str = task
                                                    .total_size
                                                    .map(format_bytes)
                                                    .unwrap_or_else(|| "Unknown".to_string());
                                                ui.label(size_str);
                                                ui.end_row();

                                                ui.label("Downloaded");
                                                let dl_str = match task.total_size {
                                                    Some(total) if total > 0 => format!(
                                                        "{} ({:.2} %)",
                                                        format_bytes(task.downloaded),
                                                        (task.downloaded as f64 / total as f64
                                                            * 100.0)
                                                            .clamp(0.0, 100.0)
                                                    ),
                                                    _ => format_bytes(task.downloaded),
                                                };
                                                ui.label(dl_str);
                                                ui.end_row();

                                                ui.label("Transfer rate");
                                                ui.label(if task.speed_bps > 0 {
                                                    format_speed(task.speed_bps)
                                                } else {
                                                    "0 Bytes/sec".to_string()
                                                });
                                                ui.end_row();

                                                ui.label("Time left");
                                                let eta_str = task
                                                    .eta_seconds()
                                                    .map(format_eta)
                                                    .unwrap_or_else(|| {
                                                        if task.status == DownloadStatus::Complete {
                                                            "0 sec".to_string()
                                                        } else {
                                                            "Unknown".to_string()
                                                        }
                                                    });
                                                ui.label(eta_str);
                                                ui.end_row();

                                                ui.label("Resume capability");
                                                if task.resumable {
                                                    ui.label("Yes");
                                                } else {
                                                    ui.colored_label(theme::TEXT_RED, "No");
                                                }
                                                ui.end_row();
                                            });
                                        });
                                    }
                                    ProgressTab::SpeedLimiter => {
                                        ui.set_min_height(120.0);
                                        ui.checkbox(
                                            &mut ui_state.limit_enabled_draft,
                                            "Use Speed Limiter for this download",
                                        );
                                        ui.add_space(8.0);
                                        ui.horizontal(|ui| {
                                            ui.label("Maximum download speed:");
                                            ui.add_enabled(
                                                ui_state.limit_enabled_draft,
                                                egui::TextEdit::singleline(
                                                    &mut ui_state.limit_kbps_draft,
                                                )
                                                .desired_width(90.0),
                                            );
                                            ui.label("KB/sec");
                                        });
                                        ui.add_space(10.0);
                                        if ui.button("Apply").clicked() {
                                            let kbps = ui_state
                                                .limit_kbps_draft
                                                .trim()
                                                .parse::<u64>()
                                                .unwrap_or(512)
                                                .max(1);
                                            actions.push(ProgressAction::UpdateTaskLimit {
                                                id: task.id,
                                                enabled: ui_state.limit_enabled_draft,
                                                kbps,
                                            });
                                        }
                                    }
                                    ProgressTab::OptionsOnCompletion => {
                                        ui.set_min_height(120.0);
                                        ui.label("When this download completes:");
                                        ui.add_space(4.0);
                                        let mut current = task.on_complete;
                                        if ui
                                            .radio_value(
                                                &mut current,
                                                CompletionAction::Nothing,
                                                "Do nothing",
                                            )
                                            .changed()
                                            || ui
                                                .radio_value(
                                                    &mut current,
                                                    CompletionAction::OpenFile,
                                                    "Open downloaded file",
                                                )
                                                .changed()
                                            || ui
                                                .radio_value(
                                                    &mut current,
                                                    CompletionAction::OpenFolder,
                                                    "Open containing folder",
                                                )
                                                .changed()
                                        {
                                            actions.push(ProgressAction::UpdateCompletionAction {
                                                id: task.id,
                                                action: current,
                                            });
                                        }
                                    }
                                }
                            });

                        if ui_state.tab == ProgressTab::DownloadStatus {
                            ui.add_space(8.0);

                            // Top Bar #1: Bright glossy green overall progress bar
                            draw_overall_green_bar(ui, task);

                            ui.add_space(8.0);

                            // Action button row
                            ui.horizontal(|ui| {
                                let details_label = if ui_state.show_details {
                                    "  << Hide details  "
                                } else {
                                    "  Show details >>  "
                                };
                                if ui
                                    .add_sized([124.0, 25.0], egui::Button::new(details_label))
                                    .clicked()
                                {
                                    ui_state.show_details = !ui_state.show_details;
                                }

                                ui.with_layout(
                                    egui::Layout::right_to_left(egui::Align::Center),
                                    |ui| {
                                        if task.status == DownloadStatus::Complete {
                                            if ui
                                                .add_sized([74.0, 25.0], egui::Button::new("Close"))
                                                .clicked()
                                            {
                                                actions.push(ProgressAction::Close(task.id));
                                            }
                                            if ui
                                                .add_sized(
                                                    [92.0, 25.0],
                                                    egui::Button::new("Open Folder"),
                                                )
                                                .clicked()
                                            {
                                                actions.push(ProgressAction::OpenFolder(task.id));
                                            }
                                            if ui
                                                .add_sized([74.0, 25.0], egui::Button::new("Open"))
                                                .clicked()
                                            {
                                                actions.push(ProgressAction::OpenFile(task.id));
                                            }
                                        } else {
                                            if ui
                                                .add_sized(
                                                    [78.0, 25.0],
                                                    egui::Button::new("Cancel"),
                                                )
                                                .clicked()
                                            {
                                                actions.push(ProgressAction::CancelAndRemove(
                                                    task.id,
                                                ));
                                            }
                                            ui.add_space(6.0);
                                            if task.status.is_active() {
                                                if ui
                                                    .add_sized(
                                                        [78.0, 25.0],
                                                        egui::Button::new("Pause"),
                                                    )
                                                    .clicked()
                                                {
                                                    actions.push(ProgressAction::Pause(task.id));
                                                }
                                            } else if ui
                                                .add_sized(
                                                    [78.0, 25.0],
                                                    egui::Button::new("Resume"),
                                                )
                                                .clicked()
                                            {
                                                actions.push(ProgressAction::Resume(task.id));
                                            }
                                        }
                                    },
                                );
                            });

                            if ui_state.show_details {
                                ui.add_space(6.0);
                                ui.vertical_centered(|ui| {
                                    ui.label(
                                        egui::RichText::new(
                                            "Start positions and download progress by connections",
                                        )
                                        .size(11.3)
                                        .color(theme::TEXT_DARK),
                                    );
                                });
                                ui.add_space(2.0);

                                // Bottom Bar #2: Signature multi-segment blue bar with thin red dividers
                                draw_segmented_connections_bar(ui, task);

                                ui.add_space(4.0);
                                egui::Frame::new()
                                    .fill(theme::PANE_WHITE)
                                    .corner_radius(egui::CornerRadius::same(6))
                                    .stroke(Stroke::new(1.0_f32, theme::BORDER_DARK))
                                    .inner_margin(Margin::same(4))
                                    .show(ui, |ui| {
                                        ui.set_min_width(ui.available_width());
                                        ui.set_min_height(150.0);
                                        egui::ScrollArea::vertical()
                                            .id_salt(("seg_scroll", task.id))
                                            .auto_shrink([false, false])
                                            .max_height(150.0)
                                            .show(ui, |ui| {
                                                ui.horizontal(|ui| {
                                                    ui.add_space(2.0);
                                                    egui::Grid::new(("seg_table", task.id))
                                                        .striped(false)
                                                        .num_columns(3)
                                                        .spacing([14.0, 1.5])
                                                        .min_col_width(40.0)
                                                        .show(ui, |ui| {
                                                            ui.label(
                                                                egui::RichText::new("N.")
                                                                    .size(11.2),
                                                            );
                                                            ui.label(
                                                                egui::RichText::new("Downloaded")
                                                                    .size(11.2),
                                                            );
                                                            ui.label(
                                                                egui::RichText::new("Info")
                                                                    .size(11.2),
                                                            );
                                                            ui.end_row();

                                                            if task.segments.is_empty() {
                                                                ui.label("1");
                                                                ui.label(format_bytes(
                                                                    task.downloaded,
                                                                ));
                                                                ui.label(task.status_text());
                                                                ui.end_row();
                                                            } else {
                                                                for seg in &task.segments {
                                                                    ui.label(seg.id.to_string());
                                                                    let dl_text =
                                                                        match seg.total_len() {
                                                                            Some(len) => format!(
                                                                                "{} / {}",
                                                                                format_bytes(
                                                                                    seg.downloaded
                                                                                ),
                                                                                format_bytes(len)
                                                                            ),
                                                                            None => format_bytes(
                                                                                seg.downloaded,
                                                                            ),
                                                                        };
                                                                    ui.label(dl_text);
                                                                    let info = match &seg.status {
                                                                        SegmentStatus::Receiving
                                                                            if seg.speed_bps > 0 =>
                                                                        {
                                                                            format!(
                                                                                "Receiving data... ({})",
                                                                                format_speed(
                                                                                    seg.speed_bps
                                                                                )
                                                                            )
                                                                        }
                                                                        other => other.label(),
                                                                    };
                                                                    ui.label(info);
                                                                    ui.end_row();
                                                                }
                                                            }
                                                        });
                                                    ui.add_space(16.0);
                                                });
                                            });
                                    });
                            }
                        }
                    });
    };

    let mut measured_h = None;
    if as_root_window {
        if ui_state.last_sent_title != title {
            ctx.send_viewport_cmd(egui::ViewportCommand::Title(title.clone()));
            ui_state.last_sent_title = title.clone();
        }
        egui::CentralPanel::default()
            .frame(
                egui::Frame::new()
                    .fill(theme::WINDOW_BG)
                    .corner_radius(egui::CornerRadius::same(theme::OUTER_WINDOW_RADIUS))
                    .stroke(Stroke::new(1.0_f32, theme::BORDER_DARK))
                    .inner_margin(Margin::same(1)),
            )
            .show(ctx, |ui| {
                let resp = ui.vertical(|ui| {
                    ui.spacing_mut().item_spacing.y = 0.0;
                    render_body(ctx, ui);
                });
                measured_h = Some(resp.response.rect.height().ceil() + 2.0);
            });
    } else {
        egui::Window::new(format!("prog_emb_{}", task.id))
            .id(egui::Id::new(("progress_win", task.id)))
            .title_bar(false)
            .fixed_size(target_size)
            .resizable(false)
            .collapsible(false)
            .frame(
                egui::Frame::window(&ctx.style())
                    .fill(theme::WINDOW_BG)
                    .corner_radius(egui::CornerRadius::same(10))
                    .stroke(Stroke::new(1.0_f32, theme::BORDER_DARK))
                    .inner_margin(Margin::same(0)),
            )
            .show(ctx, |ui| {
                ui.vertical(|ui| {
                    ui.spacing_mut().item_spacing.y = 0.0;
                    render_body(ctx, ui);
                });
            });
    }

    if close_clicked {
        actions.push(ProgressAction::Close(task.id));
    }
    (actions, measured_h)
}

/// Top overall progress bar — glossy rounded classic IDM green with zero corner bleed.
fn draw_overall_green_bar(ui: &mut egui::Ui, task: &DownloadTask) {
    let desired = Vec2::new(ui.available_width().max(120.0), 17.0);
    let (rect, _) = ui.allocate_exact_size(desired, egui::Sense::hover());
    let p = ui.painter();

    p.rect_filled(rect, 4.0, theme::BAR_TRACK_BG);
    let inner = rect.shrink(1.0);
    let cp = p.with_clip_rect(inner);

    let draw_pill = |painter: &egui::Painter, fill: Rect| {
        let r = (fill.width() * 0.5).min(3.0).max(0.0) as u8;
        painter.rect_filled(fill, egui::CornerRadius::same(r), theme::OVERALL_GREEN_BOT);
        let mid_rect = Rect::from_min_max(
            fill.min,
            egui::pos2(fill.right(), fill.top() + fill.height() * 0.62),
        );
        painter.rect_filled(
            mid_rect,
            egui::CornerRadius {
                nw: r,
                ne: r,
                sw: 0,
                se: 0,
            },
            theme::OVERALL_GREEN_MID,
        );
        let top_rect = Rect::from_min_max(
            fill.min,
            egui::pos2(fill.right(), fill.top() + fill.height() * 0.30),
        );
        painter.rect_filled(
            top_rect,
            egui::CornerRadius {
                nw: r,
                ne: r,
                sw: 0,
                se: 0,
            },
            theme::OVERALL_GREEN_TOP,
        );
    };

    if let Some(frac) = task.progress_fraction() {
        let clamped = frac.clamp(0.0, 1.0);
        let smooth_frac = if clamped <= 0.0 || task.status == DownloadStatus::Complete {
            clamped
        } else {
            ui.ctx()
                .animate_value_with_time(
                    egui::Id::new(("idmrs_overall_smooth", task.id)),
                    clamped,
                    0.09,
                )
                .clamp(0.0, 1.0)
        };
        let w = inner.width() * smooth_frac;
        if w > 0.5 {
            let fill = Rect::from_min_size(inner.min, Vec2::new(w, inner.height()));
            draw_pill(&cp, fill);
        }
    } else if task.status.is_active() {
        let t = ui.input(|i| i.time) as f32;
        let bar_w = (inner.width() * 0.24).max(32.0);
        let x = inner.left() + ((t * 110.0) % (inner.width() + bar_w)) - bar_w;
        let clipped = Rect::from_min_max(
            egui::pos2(x.max(inner.left()), inner.top()),
            egui::pos2((x + bar_w).min(inner.right()), inner.bottom()),
        );
        if clipped.width() > 0.0 {
            draw_pill(&cp, clipped);
        }
    }
    p.rect_stroke(
        rect,
        4.0,
        Stroke::new(1.0_f32, theme::BORDER_MID),
        egui::StrokeKind::Inside,
    );
}

/// Bottom signature IDM multi-segment bar: white track + thin red slice ticks + blue gradient bars.
fn draw_segmented_connections_bar(ui: &mut egui::Ui, task: &DownloadTask) {
    let desired = Vec2::new(ui.available_width().max(120.0), 17.0);
    let (rect, _) = ui.allocate_exact_size(desired, egui::Sense::hover());
    let p = ui.painter();

    p.rect_filled(rect, 3.0, theme::SEG_WAIT_BG);
    let inner = rect.shrink(1.0);
    let cp = p.with_clip_rect(inner);

    let seg_span = task
        .segments
        .iter()
        .filter_map(|s| s.end)
        .max()
        .map(|e| e.saturating_add(1));
    let bar_total = match (task.total_size, seg_span) {
        (Some(t), Some(span)) if span > 0 && span != t => Some(span),
        (Some(t), _) if t > 0 => Some(t),
        (_, Some(span)) if span > 0 => Some(span),
        _ => None,
    };

    match bar_total {
        Some(total) if total > 0 && !task.segments.is_empty() => {
            let total_f = total as f32;
            let width = inner.width();

            for seg in &task.segments {
                let start_x = inner.left() + (seg.start as f32 / total_f) * width;
                let end_x = match seg.end {
                    Some(e) => inner.left() + ((e + 1) as f32 / total_f) * width,
                    None => inner.right(),
                };
                let target_dl = (seg.downloaded as f32 / total_f).clamp(0.0, 1.0);
                let smooth_dl = if target_dl <= 0.0 || seg.is_complete() {
                    target_dl
                } else {
                    ui.ctx()
                        .animate_value_with_time(
                            egui::Id::new(("idmrs_seg_smooth", task.id, seg.id)),
                            target_dl,
                            0.09,
                        )
                        .clamp(0.0, 1.0)
                };
                let dl_end_x = (start_x + smooth_dl * width).min(end_x);

                if dl_end_x > start_x + 0.5 {
                    let seg_rect = Rect::from_min_max(
                        egui::pos2(start_x, inner.top()),
                        egui::pos2(dl_end_x, inner.bottom()),
                    );
                    theme::fill_glossy_gradient(
                        &cp,
                        seg_rect,
                        theme::SEG_BLUE_TOP,
                        theme::SEG_BLUE_MID,
                        theme::SEG_BLUE_BOT,
                    );
                }

                if seg.start > 0 {
                    cp.line_segment(
                        [
                            egui::pos2(start_x, inner.top()),
                            egui::pos2(start_x, inner.bottom()),
                        ],
                        Stroke::new(1.0_f32, theme::SEG_RED_DIV),
                    );
                }
            }
        }
        Some(total) if total > 0 => {
            let frac = (task.downloaded as f32 / total as f32).clamp(0.0, 1.0);
            let fill =
                Rect::from_min_size(inner.min, Vec2::new(inner.width() * frac, inner.height()));
            theme::fill_glossy_gradient(
                &cp,
                fill,
                theme::SEG_BLUE_TOP,
                theme::SEG_BLUE_MID,
                theme::SEG_BLUE_BOT,
            );
        }
        _ => {}
    }

    p.rect_stroke(
        rect,
        3.0,
        Stroke::new(1.0_f32, theme::BORDER_DARK),
        egui::StrokeKind::Inside,
    );
}
