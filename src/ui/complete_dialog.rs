use crate::checksum::sha256_file;
use crate::classify::format_bytes;
use crate::icons::{self, WindowBtn};
use crate::model::Category;
use crate::theme;
use eframe::egui::{self, Color32, Margin, Pos2, Rect, Stroke, Vec2};
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use uuid::Uuid;

#[derive(Clone)]
enum CompleteHashState {
    Idle,
    Computing(Arc<Mutex<Option<Result<String, String>>>>),
    Ready(Result<String, String>),
}

#[derive(Clone)]
pub struct CompletedInfo {
    pub id: Uuid,
    pub url: String,
    pub file_name: String,
    pub save_dir: PathBuf,
    pub category: Category,
    pub size: Option<u64>,
    pub minimized: bool,
    pub maximized: bool,
}

pub enum CompleteAction {
    OpenFile(PathBuf),
    OpenWith(PathBuf),
    OpenFolder(PathBuf),
    ToggleMinimize(Uuid),
    ToggleMaximize(Uuid),
    OpenHome,
    Close(Uuid),
    DisablePopup(Uuid),
}

pub fn render_complete_dialog(
    ctx: &egui::Context,
    info: &CompletedInfo,
    dont_show_again: &mut bool,
    as_root_window: bool,
) -> (Option<CompleteAction>, Option<f32>) {
    let mut action = None;
    let full_path = info.save_dir.join(&info.file_name);

    let (win_w, win_h) = if info.minimized {
        (340.0, 44.0)
    } else if info.maximized {
        (860.0, 500.0)
    } else {
        (476.0, 336.0)
    };
    let target_size = Vec2::new(win_w, win_h);

    let mut render_body = |vctx: &egui::Context, ui: &mut egui::Ui| {
                // Custom modern draggable rounded header bar with Minimize / Maximize / Close
                egui::Frame::new()
                    .fill(theme::TITLEBAR_BG)
                    .corner_radius(egui::CornerRadius {
                        nw: if as_root_window { theme::OUTER_TITLE_RADIUS } else { 9 },
                        ne: if as_root_window { theme::OUTER_TITLE_RADIUS } else { 9 },
                        sw: if info.minimized {
                            if as_root_window { theme::OUTER_TITLE_RADIUS } else { 9 }
                        } else {
                            0
                        },
                        se: if info.minimized {
                            if as_root_window { theme::OUTER_TITLE_RADIUS } else { 9 }
                        } else {
                            0
                        },
                    })
                    .inner_margin(Margin::symmetric(12, 6))
                    .show(ui, |ui| {
                        ui.horizontal(|ui| {
                            if icons::draw_app_logo_button(ui, 16.0)
                                .on_hover_text("Open IDM Home")
                                .clicked()
                            {
                                action = Some(CompleteAction::OpenHome);
                            }
                            ui.add_space(4.0);
                            let drag_w = (ui.available_width() - 118.0).max(40.0);
                            let (dr, dr_resp) = ui.allocate_exact_size(
                                Vec2::new(drag_w, 22.0),
                                egui::Sense::click_and_drag(),
                            );
                            let title_label = if info.minimized {
                                format!("Done: {}", info.file_name)
                            } else {
                                "Download complete".to_string()
                            };
                            ui.painter().text(
                                dr.left_center(),
                                egui::Align2::LEFT_CENTER,
                                title_label,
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
                                    ui.spacing_mut().item_spacing.x = 3.0;
                                    if icons::window_control_button(ui, WindowBtn::Close)
                                        .on_hover_text("Close")
                                        .clicked()
                                    {
                                        action = Some(if *dont_show_again {
                                            CompleteAction::DisablePopup(info.id)
                                        } else {
                                            CompleteAction::Close(info.id)
                                        });
                                    }
                                    if icons::window_control_button(
                                        ui,
                                        WindowBtn::Maximize(info.maximized),
                                    )
                                    .on_hover_text(if info.maximized {
                                        "Restore size"
                                    } else {
                                        "Full view"
                                    })
                                    .clicked()
                                    {
                                        action = Some(CompleteAction::ToggleMaximize(info.id));
                                    }
                                    if icons::window_control_button(ui, WindowBtn::Minimize)
                                        .on_hover_text(if info.minimized {
                                            "Restore"
                                        } else {
                                            "Minimize"
                                        })
                                        .clicked()
                                    {
                                        action = Some(CompleteAction::ToggleMinimize(info.id));
                                    }
                                },
                            );
                        });
                    });

                if info.minimized {
                    return;
                }

                egui::Frame::new()
                    .inner_margin(Margin::symmetric(16, 12))
                    .show(ui, |ui| {
                        ui.spacing_mut().item_spacing.y = 4.0;
                        ui.horizontal(|ui| {
                            ui.add_space(2.0);
                            draw_complete_folder_icon(ui);
                            ui.add_space(10.0);
                            ui.vertical(|ui| {
                                ui.add_space(3.0);
                                ui.label(
                                    egui::RichText::new("Download complete")
                                        .size(13.0)
                                        .strong()
                                        .color(theme::TEXT_GREEN),
                                );
                                let dl_line = match info.size {
                                    Some(sz) => {
                                        format!("Downloaded {} ({sz} Bytes)", format_bytes(sz))
                                    }
                                    None => "Downloaded".to_string(),
                                };
                                ui.label(
                                    egui::RichText::new(dl_line)
                                        .size(12.0)
                                        .color(theme::TEXT_DARK),
                                );
                                if info.maximized {
                                    ui.label(
                                        egui::RichText::new(format!(
                                            "Category: {}",
                                            info.category.label()
                                        ))
                                        .size(11.4)
                                        .color(theme::TEXT_MUTED),
                                    );
                                }
                            });
                        });

                        ui.add_space(12.0);

                        ui.label(
                            egui::RichText::new("Address")
                                .size(11.8)
                                .color(theme::TEXT_DARK),
                        );
                        ui.add_space(2.0);
                        let mut url_text = info.url.clone();
                        ui.add(
                            egui::TextEdit::singleline(&mut url_text)
                                .desired_width(f32::INFINITY)
                                .interactive(true)
                                .font(egui::FontId::proportional(11.8)),
                        );

                        ui.add_space(8.0);

                        ui.label(
                            egui::RichText::new("The file saved as")
                                .size(11.8)
                                .color(theme::TEXT_DARK),
                        );
                        ui.add_space(2.0);
                        let mut path_text = full_path.display().to_string();
                        ui.add(
                            egui::TextEdit::singleline(&mut path_text)
                                .desired_width(f32::INFINITY)
                                .interactive(true)
                                .font(egui::FontId::proportional(11.8)),
                        );

                        ui.add_space(14.0);

                        ui.horizontal(|ui| {
                            let avail = ui.available_width();
                            let gap = 10.0;
                            let btn_w = (avail - gap * 3.0) / 4.0;
                            let btn_h = 27.0;

                            let open_btn = egui::Button::new("Open")
                                .stroke(Stroke::new(1.5_f32, theme::SELECT_BG));
                            if ui.add_sized([btn_w, btn_h], open_btn).clicked() {
                                action = Some(CompleteAction::OpenFile(full_path.clone()));
                            }
                            ui.add_space((gap - ui.spacing().item_spacing.x).max(0.0));
                            if ui
                                .add_sized([btn_w, btn_h], egui::Button::new("Open with..."))
                                .clicked()
                            {
                                action = Some(CompleteAction::OpenWith(full_path.clone()));
                            }
                            ui.add_space((gap - ui.spacing().item_spacing.x).max(0.0));
                            if ui
                                .add_sized([btn_w, btn_h], egui::Button::new("Open folder"))
                                .clicked()
                            {
                                action = Some(CompleteAction::OpenFolder(info.save_dir.clone()));
                            }
                            ui.add_space((gap - ui.spacing().item_spacing.x).max(0.0));
                            if ui
                                .add_sized([btn_w, btn_h], egui::Button::new("Close"))
                                .clicked()
                            {
                                action = Some(if *dont_show_again {
                                    CompleteAction::DisablePopup(info.id)
                                } else {
                                    CompleteAction::Close(info.id)
                                });
                            }
                        });

                        ui.add_space(10.0);

                        let hash_key = egui::Id::new(("idmrs_comp_sha256", info.id));
                        let mut hash_state = vctx
                            .data(|d| d.get_temp::<CompleteHashState>(hash_key))
                            .unwrap_or(CompleteHashState::Idle);
                        let ready_res = if let CompleteHashState::Computing(slot) = &hash_state {
                            slot.try_lock().ok().and_then(|mut g| g.take())
                        } else {
                            None
                        };
                        if let Some(res) = ready_res {
                            hash_state = CompleteHashState::Ready(res);
                            vctx.data_mut(|d| d.insert_temp(hash_key, hash_state.clone()));
                        }
                        if let CompleteHashState::Ready(ref res) = hash_state {
                            ui.horizontal(|ui| match res {
                                Ok(hex) => {
                                    ui.label(
                                        egui::RichText::new("SHA-256:")
                                            .size(10.8)
                                            .color(theme::TEXT_MUTED),
                                    );
                                    let mut readonly = hex.clone();
                                    ui.add(
                                        egui::TextEdit::singleline(&mut readonly)
                                            .desired_width((ui.available_width() - 52.0).max(160.0))
                                            .font(egui::FontId::monospace(10.0)),
                                    );
                                    if ui.small_button("Copy").clicked() {
                                        vctx.copy_text(hex.clone());
                                    }
                                }
                                Err(err) => {
                                    ui.colored_label(theme::TEXT_RED, err);
                                }
                            });
                            ui.add_space(4.0);
                        }

                        ui.horizontal(|ui| {
                            ui.checkbox(dont_show_again, "Don't show this dialog again");
                            ui.with_layout(
                                egui::Layout::right_to_left(egui::Align::Center),
                                |ui| {
                                    let (r, resp) = ui.allocate_exact_size(
                                        Vec2::new(26.0, 22.0),
                                        egui::Sense::click(),
                                    );
                                    let p = ui.painter();
                                    p.rect_filled(r, 4.0, Color32::WHITE);
                                    p.rect_stroke(
                                        r,
                                        4.0,
                                        Stroke::new(1.0_f32, theme::BORDER_DARK),
                                        egui::StrokeKind::Inside,
                                    );
                                    let c = r.center();
                                    let arrow_col = Color32::from_rgb(236, 126, 36);
                                    p.circle_filled(
                                        c + Vec2::new(-4.0, 1.0),
                                        4.0,
                                        Color32::from_rgb(245, 246, 248),
                                    );
                                    p.circle_stroke(
                                        c + Vec2::new(-4.0, 1.0),
                                        4.0,
                                        Stroke::new(1.0_f32, Color32::from_rgb(76, 84, 96)),
                                    );
                                    for dy in [-4.0, 0.0, 4.0] {
                                        p.line_segment(
                                            [c + Vec2::new(2.0, dy), c + Vec2::new(8.5, dy)],
                                            Stroke::new(1.6_f32, arrow_col),
                                        );
                                    }
                                    if resp.on_hover_text("Open containing folder").clicked() {
                                        action =
                                            Some(CompleteAction::OpenFolder(info.save_dir.clone()));
                                    }

                                    ui.add_space(4.0);
                                    match &hash_state {
                                        CompleteHashState::Idle => {
                                            if ui
                                                .small_button("SHA-256")
                                                .on_hover_text("Compute SHA-256 file checksum")
                                                .clicked()
                                            {
                                                let slot = Arc::new(Mutex::new(None));
                                                let slot_bg = slot.clone();
                                                let path_bg = full_path.clone();
                                                std::thread::spawn(move || {
                                                    let res = sha256_file(&path_bg);
                                                    if let Ok(mut g) = slot_bg.lock() {
                                                        *g = Some(res);
                                                    }
                                                });
                                                vctx.data_mut(|d| {
                                                    d.insert_temp(
                                                        hash_key,
                                                        CompleteHashState::Computing(slot),
                                                    );
                                                });
                                            }
                                        }
                                        CompleteHashState::Computing(_) => {
                                            ui.spinner();
                                        }
                                        CompleteHashState::Ready(_) => {}
                                    }
                                },
                            );
                        });
                    });
    };

    let mut measured_h = None;
    if as_root_window {
        let title_key = egui::Id::new(("idmrs_comp_title", ctx.viewport_id(), info.id));
        let sent_already = ctx.data(|d| d.get_temp::<bool>(title_key)).unwrap_or(false);
        if !sent_already {
            ctx.send_viewport_cmd(egui::ViewportCommand::Title("Download complete".to_string()));
            ctx.data_mut(|d| d.insert_temp(title_key, true));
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
                let h = resp.response.rect.height().ceil() + 2.0;
                measured_h = Some(if info.maximized {
                    h.max(500.0)
                } else if info.minimized {
                    h.max(40.0)
                } else {
                    h
                });
            });
    } else {
        let anchor = if info.minimized {
            (egui::Align2::RIGHT_BOTTOM, Vec2::new(-16.0, -34.0))
        } else {
            (egui::Align2::CENTER_CENTER, Vec2::ZERO)
        };
        egui::Window::new(format!("complete_title_{}", info.id))
            .id(egui::Id::new(("complete_win", info.id)))
            .title_bar(false)
            .collapsible(false)
            .resizable(false)
            .anchor(anchor.0, anchor.1)
            .fixed_size(target_size)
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

    (action, measured_h)
}

/// Draws the classic open yellow folder with a blue/white document slipping inside.
fn draw_complete_folder_icon(ui: &mut egui::Ui) {
    let (rect, _) = ui.allocate_exact_size(Vec2::new(40.0, 38.0), egui::Sense::hover());
    let p = ui.painter();
    let o = rect.min;

    let back = Rect::from_min_size(o + Vec2::new(3.0, 10.0), Vec2::new(27.0, 22.0));
    p.rect_filled(back, 2.5, Color32::from_rgb(232, 188, 72));
    p.rect_stroke(
        back,
        2.5,
        Stroke::new(1.0_f32, Color32::from_rgb(168, 122, 24)),
        egui::StrokeKind::Inside,
    );

    let doc_pts = vec![
        o + Vec2::new(12.0, 4.0),
        o + Vec2::new(26.0, 10.0),
        o + Vec2::new(19.0, 25.0),
        o + Vec2::new(5.0, 19.0),
    ];
    p.add(egui::Shape::convex_polygon(
        doc_pts,
        Color32::from_rgb(138, 206, 248),
        Stroke::new(1.0_f32, Color32::from_rgb(56, 126, 188)),
    ));
    let doc_inner = vec![
        o + Vec2::new(14.0, 7.0),
        o + Vec2::new(23.0, 11.0),
        o + Vec2::new(18.0, 22.0),
        o + Vec2::new(9.0, 18.0),
    ];
    p.add(egui::Shape::convex_polygon(
        doc_inner,
        Color32::from_rgb(232, 248, 255),
        Stroke::NONE,
    ));

    let flap_pts = vec![
        o + Vec2::new(3.0, 18.0),
        o + Vec2::new(32.0, 15.0),
        o + Vec2::new(36.0, 28.0),
        o + Vec2::new(7.0, 32.0),
    ];
    p.add(egui::Shape::convex_polygon(
        flap_pts,
        Color32::from_rgb(252, 222, 112),
        Stroke::new(1.1_f32, Color32::from_rgb(174, 128, 24)),
    ));
    p.line_segment(
        [
            Pos2::new(o.x + 5.0, o.y + 19.0),
            Pos2::new(o.x + 31.0, o.y + 16.5),
        ],
        Stroke::new(1.0_f32, Color32::from_rgba_unmultiplied(255, 255, 255, 190)),
    );
}
