//! Real Windows IDM-style "Duplicate download link detected" dialog.

use crate::classify::format_bytes;
use crate::icons::{self, WindowBtn};
use crate::model::{Category, DownloadStatus, DownloadTask, DuplicateAction};
use crate::theme;
use crate::ui::file_info_dialog::FileInfoSubmit;
use eframe::egui::{self, Color32, Margin, Pos2, RichText, Stroke, Vec2};
use std::path::{Path, PathBuf};
use url::Url;
use uuid::Uuid;

pub const DUP_DIALOG_W: f32 = 540.0;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DuplicateReason {
    /// The same link is already in the download list.
    SameLink,
    /// A file with the same name already exists in the destination folder / list.
    SameFileName,
}

#[derive(Debug, Clone)]
pub struct ExistingInfo {
    pub id: Option<Uuid>,
    pub file_name: String,
    pub path: PathBuf,
    pub status: Option<DownloadStatus>,
    pub total_size: Option<u64>,
    pub downloaded: u64,
    pub category: Category,
}

pub struct DuplicatePrompt {
    pub submit: FileInfoSubmit,
    pub reason: DuplicateReason,
    pub existing: ExistingInfo,
    pub numbered_name: String,
    pub choice: DuplicateAction,
    pub remember: bool,
}

pub enum DuplicateResult {
    Confirm,
    Cancel,
}

/// Normalized identity of a link so tracking params / `www.` / fragments don't hide duplicates.
/// YouTube links collapse to their video id (`watch?v=`, `youtu.be/`, `shorts/`, `live/`, `embed/`).
pub fn url_key(raw: &str) -> String {
    let trimmed = raw.trim();
    let Ok(u) = Url::parse(trimmed) else {
        return trimmed.trim_end_matches('/').to_ascii_lowercase();
    };
    let mut host = u.host_str().unwrap_or("").to_ascii_lowercase();
    for prefix in ["www.", "m.", "music."] {
        if let Some(rest) = host.strip_prefix(prefix) {
            host = rest.to_string();
        }
    }

    if host == "youtu.be" {
        if let Some(id) = u
            .path_segments()
            .and_then(|mut s| s.next())
            .filter(|s| !s.is_empty())
        {
            return format!("yt:{id}");
        }
    }
    if host == "youtube.com" || host.ends_with(".youtube.com") || host == "youtube-nocookie.com" {
        if let Some((_, v)) = u.query_pairs().find(|(k, _)| k == "v") {
            return format!("yt:{v}");
        }
        let segs: Vec<&str> = u.path_segments().map(|s| s.collect()).unwrap_or_default();
        if segs.len() >= 2 && matches!(segs[0], "shorts" | "live" | "embed") {
            return format!("yt:{}", segs[1]);
        }
    }

    let path = u.path().trim_end_matches('/');
    match u.query() {
        Some(q) if !q.is_empty() => format!("{host}{path}?{q}"),
        _ => format!("{host}{path}"),
    }
}

fn ext_of(name: &str) -> String {
    Path::new(name)
        .extension()
        .and_then(|e| e.to_str())
        .map(|e| e.to_ascii_lowercase())
        .unwrap_or_default()
}

/// Next free IDM-style numbered name: `movie.mp4` -> `movie_1.mp4`, `movie_2.mp4`, ...
pub fn numbered_file_name(dir: &Path, name: &str, tasks: &[DownloadTask]) -> String {
    let (stem, ext) = match name.rsplit_once('.') {
        Some((s, e)) if !s.is_empty() && !e.is_empty() => (s.to_string(), format!(".{e}")),
        _ => (name.to_string(), String::new()),
    };
    for n in 1..100_000u32 {
        let cand = format!("{stem}_{n}{ext}");
        if dir.join(&cand).exists() || dir.join(format!("{cand}.idmpart")).exists() {
            continue;
        }
        if tasks
            .iter()
            .any(|t| t.save_dir == dir && t.file_name.eq_ignore_ascii_case(&cand))
        {
            continue;
        }
        return cand;
    }
    format!("{stem}_{}{ext}", Uuid::new_v4().simple())
}

fn info_from_task(t: &DownloadTask) -> ExistingInfo {
    ExistingInfo {
        id: Some(t.id),
        file_name: t.file_name.clone(),
        path: t.final_path(),
        status: Some(t.status),
        total_size: t.total_size,
        downloaded: t.downloaded,
        category: t.category,
    }
}

/// Returns the existing entry if this submission duplicates a link already in the list,
/// a task targeting the same file, or a file already sitting on disk.
pub fn detect(tasks: &[DownloadTask], submit: &FileInfoSubmit) -> Option<(DuplicateReason, ExistingInfo)> {
    let target = submit.save_dir.join(&submit.file_name);
    let key = url_key(&submit.url);
    let ext = ext_of(&submit.file_name);

    if let Some(t) = tasks
        .iter()
        .find(|t| url_key(&t.url) == key && ext_of(&t.file_name) == ext)
    {
        return Some((DuplicateReason::SameLink, info_from_task(t)));
    }
    if let Some(t) = tasks.iter().find(|t| t.final_path() == target) {
        return Some((DuplicateReason::SameFileName, info_from_task(t)));
    }
    if target.is_file() {
        let size = std::fs::metadata(&target).ok().map(|m| m.len());
        return Some((
            DuplicateReason::SameFileName,
            ExistingInfo {
                id: None,
                file_name: submit.file_name.clone(),
                path: target,
                status: None,
                total_size: size,
                downloaded: size.unwrap_or(0),
                category: submit.category,
            },
        ));
    }
    None
}

impl DuplicatePrompt {
    pub fn new(
        submit: FileInfoSubmit,
        reason: DuplicateReason,
        existing: ExistingInfo,
        tasks: &[DownloadTask],
    ) -> Self {
        let numbered_name = numbered_file_name(&submit.save_dir, &submit.file_name, tasks);
        let choice = match existing.status {
            Some(s) if s != DownloadStatus::Complete => DuplicateAction::ShowOrResume,
            _ => DuplicateAction::AddNumbered,
        };
        Self {
            submit,
            reason,
            existing,
            numbered_name,
            choice,
            remember: false,
        }
    }
}

fn pct_text(ex: &ExistingInfo) -> String {
    match ex.total_size {
        Some(total) if total > 0 => format!(
            "{:.1}%  ({} of {})",
            (ex.downloaded as f64 / total as f64 * 100.0).clamp(0.0, 100.0),
            format_bytes(ex.downloaded),
            format_bytes(total)
        ),
        _ => format_bytes(ex.downloaded),
    }
}

pub fn show_or_resume_label(ex: &ExistingInfo) -> String {
    match (ex.id, ex.status) {
        (Some(_), Some(DownloadStatus::Complete)) => {
            if ex.path.exists() {
                "Show \"Download complete\" dialog for the existing file".to_string()
            } else {
                "Re-download the existing entry (its file was deleted)".to_string()
            }
        }
        (Some(_), Some(s)) if s.is_active() => "Show progress of the running download".to_string(),
        (Some(_), _) => format!("Resume the existing download  ({})", pct_text(ex)),
        (None, _) => "Open the existing file".to_string(),
    }
}

fn status_line(ex: &ExistingInfo) -> (String, Color32) {
    match ex.status {
        Some(DownloadStatus::Complete) => {
            let size = ex.total_size.map(format_bytes).unwrap_or_default();
            if ex.path.exists() {
                (format!("Already downloaded  •  {size}"), theme::TEXT_GREEN)
            } else {
                (format!("Downloaded earlier, file missing on disk  •  {size}"), theme::TEXT_RED)
            }
        }
        Some(DownloadStatus::Error) => (format!("Failed  •  {}", pct_text(ex)), theme::TEXT_RED),
        Some(s) if s.is_active() => (format!("Downloading now  •  {}", pct_text(ex)), theme::TEXT_BLUE),
        Some(_) => (format!("Unfinished  •  {}", pct_text(ex)), theme::TEXT_BLUE),
        None => (
            format!(
                "File already exists in folder  •  {}",
                ex.total_size.map(format_bytes).unwrap_or_default()
            ),
            theme::TEXT_DARK,
        ),
    }
}

fn truncate_middle(s: &str, max: usize) -> String {
    let n = s.chars().count();
    if n <= max {
        return s.to_string();
    }
    let keep = max.saturating_sub(3) / 2;
    let head: String = s.chars().take(keep).collect();
    let tail: String = s.chars().skip(n - keep).collect();
    format!("{head}...{tail}")
}

fn draw_warning_badge(ui: &mut egui::Ui) {
    let (r, _) = ui.allocate_exact_size(Vec2::splat(34.0), egui::Sense::hover());
    let p = ui.painter();
    let c = r.center();
    let tri = vec![
        Pos2::new(c.x, r.top() + 3.0),
        Pos2::new(r.right() - 2.0, r.bottom() - 4.0),
        Pos2::new(r.left() + 2.0, r.bottom() - 4.0),
    ];
    p.add(egui::Shape::convex_polygon(
        tri,
        Color32::from_rgb(252, 196, 46),
        Stroke::new(1.2_f32, Color32::from_rgb(196, 138, 12)),
    ));
    p.text(
        Pos2::new(c.x, c.y + 3.5),
        egui::Align2::CENTER_CENTER,
        "!",
        egui::FontId::proportional(17.0),
        Color32::from_rgb(70, 48, 6),
    );
}

/// Renders the duplicate dialog as the root content of its own window.
pub fn render_duplicate_dialog(
    ctx: &egui::Context,
    prompt: &mut DuplicatePrompt,
) -> (Option<DuplicateResult>, Option<f32>) {
    let mut result = None;
    let mut measured_h = None;
    let title = "Duplicate download link detected";
    let title_key = egui::Id::new(("idmrs_dup_title", ctx.viewport_id()));
    let sent_title = ctx
        .data(|d| d.get_temp::<String>(title_key))
        .is_some_and(|prev| prev == title);
    if !sent_title {
        ctx.send_viewport_cmd(egui::ViewportCommand::Title(title.to_string()));
        ctx.data_mut(|d| d.insert_temp(title_key, title.to_string()));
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

                // Draggable rounded header
                egui::Frame::new()
                    .fill(theme::TITLEBAR_BG)
                    .corner_radius(egui::CornerRadius {
                        nw: theme::OUTER_TITLE_RADIUS,
                        ne: theme::OUTER_TITLE_RADIUS,
                        sw: 0,
                        se: 0,
                    })
                    .inner_margin(Margin::symmetric(12, 6))
                    .show(ui, |ui| {
                        ui.horizontal(|ui| {
                            icons::draw_app_logo(ui, 16.0);
                            ui.add_space(4.0);
                            let drag_w = (ui.available_width() - 40.0).max(40.0);
                            let (dr, dr_resp) = ui.allocate_exact_size(
                                Vec2::new(drag_w, 22.0),
                                egui::Sense::click_and_drag(),
                            );
                            ui.painter().text(
                                dr.left_center(),
                                egui::Align2::LEFT_CENTER,
                                title,
                                egui::FontId::proportional(12.2),
                                theme::TEXT_DARK,
                            );
                            if dr_resp.drag_started_by(egui::PointerButton::Primary) {
                                ctx.send_viewport_cmd(egui::ViewportCommand::StartDrag);
                            }
                            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                if icons::window_control_button(ui, WindowBtn::Close)
                                    .on_hover_text("Cancel")
                                    .clicked()
                                {
                                    result = Some(DuplicateResult::Cancel);
                                }
                            });
                        });
                    });

                egui::Frame::new()
                    .inner_margin(Margin::symmetric(16, 12))
                    .show(ui, |ui| {
                        ui.spacing_mut().item_spacing.y = 6.0;

                        ui.horizontal(|ui| {
                            draw_warning_badge(ui);
                            ui.add_space(8.0);
                            ui.vertical(|ui| {
                                ui.spacing_mut().item_spacing.y = 2.0;
                                let headline = match prompt.reason {
                                    DuplicateReason::SameLink => {
                                        "You have already added this link to your download list."
                                    }
                                    DuplicateReason::SameFileName => {
                                        "A file with the same name already exists."
                                    }
                                };
                                ui.label(
                                    RichText::new(headline)
                                        .size(12.6)
                                        .strong()
                                        .color(theme::TEXT_DARK),
                                );
                                ui.label(
                                    RichText::new("Do you want to download it again?")
                                        .size(11.8)
                                        .color(theme::TEXT_MUTED),
                                );
                            });
                        });

                        // Existing file info card
                        egui::Frame::new()
                            .fill(theme::PANE_WHITE)
                            .corner_radius(egui::CornerRadius::same(8))
                            .stroke(Stroke::new(1.0_f32, theme::BORDER_MID))
                            .inner_margin(Margin::same(10))
                            .show(ui, |ui| {
                                ui.set_min_width(ui.available_width());
                                ui.horizontal(|ui| {
                                    let st = prompt.existing.status.unwrap_or(DownloadStatus::Complete);
                                    icons::draw_file_type_icon(
                                        ui,
                                        &prompt.existing.file_name,
                                        prompt.existing.category,
                                        st,
                                        30.0,
                                    );
                                    ui.add_space(6.0);
                                    ui.vertical(|ui| {
                                        ui.spacing_mut().item_spacing.y = 2.0;
                                        ui.add(
                                            egui::Label::new(
                                                RichText::new(&prompt.existing.file_name)
                                                    .size(12.0)
                                                    .strong()
                                                    .color(theme::TEXT_DARK),
                                            )
                                            .truncate(),
                                        );
                                        let (line, col) = status_line(&prompt.existing);
                                        ui.label(RichText::new(line).size(11.4).color(col));
                                        let folder = prompt
                                            .existing
                                            .path
                                            .parent()
                                            .map(|p| p.display().to_string())
                                            .unwrap_or_default();
                                        ui.add(
                                            egui::Label::new(
                                                RichText::new(format!("Saved in: {folder}"))
                                                    .size(11.0)
                                                    .color(theme::TEXT_MUTED),
                                            )
                                            .truncate(),
                                        );
                                    });
                                });
                            });

                        ui.add_space(2.0);
                        ui.label(
                            RichText::new("What would you like to do?")
                                .size(12.0)
                                .strong()
                                .color(theme::TEXT_DARK),
                        );

                        ui.radio_value(
                            &mut prompt.choice,
                            DuplicateAction::AddNumbered,
                            format!(
                                "Add the duplicate with a numbered file name  ({})",
                                truncate_middle(&prompt.numbered_name, 34)
                            ),
                        );
                        ui.radio_value(
                            &mut prompt.choice,
                            DuplicateAction::Overwrite,
                            "Add the duplicate and overwrite the existing file",
                        );
                        ui.radio_value(
                            &mut prompt.choice,
                            DuplicateAction::ShowOrResume,
                            show_or_resume_label(&prompt.existing),
                        );

                        ui.add_space(2.0);
                        ui.checkbox(
                            &mut prompt.remember,
                            "Remember my choice and don't ask again (change it in Options)",
                        );

                        ui.add_space(4.0);
                        ui.separator();
                        ui.add_space(2.0);
                        ui.horizontal(|ui| {
                            if ui
                                .add_sized([96.0, 26.0], egui::Button::new("Open folder"))
                                .clicked()
                            {
                                if let Some(dir) = prompt.existing.path.parent() {
                                    let _ = open::that_detached(dir);
                                }
                            }
                            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                if ui
                                    .add_sized([84.0, 26.0], egui::Button::new("Cancel"))
                                    .clicked()
                                {
                                    result = Some(DuplicateResult::Cancel);
                                }
                                let ok = egui::Button::new(RichText::new("OK").strong())
                                    .stroke(Stroke::new(1.5_f32, theme::SELECT_BG));
                                if ui.add_sized([84.0, 26.0], ok).clicked() {
                                    result = Some(DuplicateResult::Confirm);
                                }
                            });
                        });
                    });
            });
            measured_h = Some(resp.response.rect.height().ceil() + 2.0);
        });

    if ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
        result = Some(DuplicateResult::Cancel);
    }
    if ctx.input(|i| i.key_pressed(egui::Key::Enter)) && !ctx.wants_keyboard_input() {
        result = Some(DuplicateResult::Confirm);
    }

    (result, measured_h)
}
