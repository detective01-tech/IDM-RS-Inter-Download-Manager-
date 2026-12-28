pub mod about_dialog;
pub mod add_url_dialog;
pub mod batch_dialog;
pub mod browser_setup_dialog;
pub mod complete_dialog;
pub mod duplicate_dialog;
pub mod file_info_dialog;
pub mod grabber_dialog;
pub mod options_dialog;
pub mod progress_dialog;
pub mod properties_dialog;
pub mod scheduler_dialog;
pub mod speed_limiter_dialog;

use crate::classify::{classify_filename, extract_filename_from_url, format_bytes, format_eta, format_speed};
use crate::clipboard::ClipboardMonitor;
use crate::icons::{self, ToolbarIcon, TreeIcon, WindowBtn};
use crate::ipc::{cleanup_socket, IpcEvent};
use crate::manager::DownloadManager;
use crate::model::{Category, DownloadStatus, DownloadTask, DuplicateAction, SidebarFilter, SortColumn};
use crate::theme;
use add_url_dialog::AddUrlDialog;
use batch_dialog::BatchDialog;
use browser_setup_dialog::{BrowserSetupDialog, BrowserSetupEvent};
use complete_dialog::{render_complete_dialog, CompleteAction, CompletedInfo};
use duplicate_dialog::{DuplicatePrompt, DuplicateResult, DUP_DIALOG_W};
use eframe::egui::{self, Color32, Margin, RichText, Stroke, Vec2};
use egui_extras::{Column, TableBuilder};
use file_info_dialog::{FileInfoDialog, FileInfoSubmit};
use grabber_dialog::GrabberDialog;
use options_dialog::OptionsDialog;
use progress_dialog::{render_progress_window, ProgressAction, ProgressWindowState};
use properties_dialog::PropertiesDialog;
use scheduler_dialog::{SchedulerAction, SchedulerEvent, SchedulerState};
use speed_limiter_dialog::SpeedLimiterDialog;
use std::collections::{HashMap, HashSet};
use tokio::sync::mpsc;
use uuid::Uuid;

pub struct IdmApp {
    pub manager: DownloadManager,
    clipboard: ClipboardMonitor,
    ipc_rx: Option<mpsc::UnboundedReceiver<IpcEvent>>,
    ipc_online: bool,
    initial_url: Option<String>,
    main_window_visible: bool,
    last_viewport_size: Option<Vec2>,
    child_viewport_heights: HashMap<egui::ViewportId, f32>,
    filter: SidebarFilter,
    search_query: String,
    show_sidebar: bool,
    categories_expanded: bool,
    selected_id: Option<Uuid>,
    selected_ids: HashSet<Uuid>,
    sort_col: SortColumn,
    sort_asc: bool,
    add_url_dialog: AddUrlDialog,
    batch_dialog: BatchDialog,
    browser_setup_dialog: BrowserSetupDialog,
    file_info_dialog: FileInfoDialog,
    grabber_dialog: GrabberDialog,
    options_dialog: OptionsDialog,
    properties_dialog: PropertiesDialog,
    scheduler: SchedulerState,
    speed_limiter_dialog: SpeedLimiterDialog,
    progress_ui: HashMap<Uuid, ProgressWindowState>,
    completed_popups: Vec<CompletedInfo>,
    dont_show_complete_draft: bool,
    confirm_delete_id: Option<Uuid>,
    confirm_delete_ids: Vec<Uuid>,
    pending_duplicate: Option<DuplicatePrompt>,
    confirm_delete_file: bool,
    show_about: bool,
    status_toast: Option<(String, std::time::Instant)>,
    theme_applied: bool,
}

impl IdmApp {
    pub fn new(
        manager: DownloadManager,
        ipc_rx: Option<mpsc::UnboundedReceiver<IpcEvent>>,
        ipc_online: bool,
        initial_url: Option<String>,
        main_window_visible: bool,
    ) -> Self {
        let mut browser_setup_dialog = BrowserSetupDialog::default();
        let host_missing = manager.settings.browser_integration_enabled
            && !crate::browser_setup::is_browser_host_registered();
        if main_window_visible
            && (!manager.settings.browser_setup_prompted
                || (host_missing && !manager.settings.browser_setup_skip_missing))
        {
            browser_setup_dialog.show();
        }
        Self {
            manager,
            clipboard: ClipboardMonitor::default(),
            ipc_rx,
            ipc_online,
            initial_url,
            main_window_visible,
            last_viewport_size: None,
            child_viewport_heights: HashMap::new(),
            filter: SidebarFilter::AllDownloads,
            search_query: String::new(),
            show_sidebar: true,
            categories_expanded: true,
            selected_id: None,
            selected_ids: HashSet::new(),
            sort_col: SortColumn::LastTry,
            sort_asc: false,
            add_url_dialog: AddUrlDialog::default(),
            batch_dialog: BatchDialog::default(),
            browser_setup_dialog,
            file_info_dialog: FileInfoDialog::default(),
            grabber_dialog: GrabberDialog::default(),
            options_dialog: OptionsDialog::default(),
            properties_dialog: PropertiesDialog::default(),
            scheduler: SchedulerState::default(),
            speed_limiter_dialog: SpeedLimiterDialog::default(),
            progress_ui: HashMap::new(),
            completed_popups: Vec::new(),
            dont_show_complete_draft: false,
            confirm_delete_id: None,
            confirm_delete_ids: Vec::new(),
            pending_duplicate: None,
            confirm_delete_file: false,
            show_about: false,
            status_toast: None,
            theme_applied: false,
        }
    }

    fn ensure_viewport_size(&mut self, ctx: &egui::Context, target: Vec2) {
        let target = Vec2::new(target.x.ceil(), target.y.ceil());
        let changed = match self.last_viewport_size {
            Some(prev) => (prev.x - target.x).abs() > 4.0 || (prev.y - target.y).abs() > 4.0,
            None => true,
        };
        if changed {
            ctx.send_viewport_cmd(egui::ViewportCommand::InnerSize(target));
            self.last_viewport_size = Some(target);
        }
    }

    fn show_main_window(&mut self, ctx: &egui::Context) {
        self.main_window_visible = true;
        ctx.send_viewport_cmd(egui::ViewportCommand::Visible(true));
        ctx.send_viewport_cmd(egui::ViewportCommand::Minimized(false));
        ctx.send_viewport_cmd(egui::ViewportCommand::MinInnerSize(Vec2::new(
            640.0, 380.0,
        )));
        ctx.send_viewport_cmd(egui::ViewportCommand::InnerSize(Vec2::new(
            980.0, 580.0,
        )));
        self.last_viewport_size = Some(Vec2::new(980.0, 580.0));
        ctx.send_viewport_cmd(egui::ViewportCommand::Focus);
        ctx.request_repaint();
    }

    fn add_from_submit(&mut self, fi: FileInfoSubmit) {
        let id = self.manager.add_task(
            fi.url,
            fi.file_name,
            fi.save_dir,
            fi.category,
            fi.description,
            fi.probe,
            fi.referer,
            fi.cookies,
            fi.user_agent,
            fi.media_format,
            fi.auth_user,
            fi.auth_password,
            fi.start_now,
        );
        self.selected_id = Some(id);
    }

    /// Real IDM behaviour: check for an already-downloaded / already-listed duplicate first.
    fn handle_file_info_submit(&mut self, fi: FileInfoSubmit) {
        if fi.remember_path {
            self.manager
                .settings
                .category_dirs
                .insert(fi.category, fi.save_dir.clone());
        }
        match duplicate_dialog::detect(&self.manager.tasks, &fi) {
            None => self.add_from_submit(fi),
            Some((reason, existing)) => {
                let prompt = DuplicatePrompt::new(fi, reason, existing, &self.manager.tasks);
                match self.manager.settings.duplicate_action {
                    DuplicateAction::Ask => self.pending_duplicate = Some(prompt),
                    choice => self.apply_duplicate_choice(prompt, choice),
                }
            }
        }
    }

    fn resolve_pending_duplicate(&mut self, result: DuplicateResult) {
        let Some(prompt) = self.pending_duplicate.take() else {
            return;
        };
        match result {
            DuplicateResult::Cancel => self.set_toast("Duplicate download cancelled"),
            DuplicateResult::Confirm => {
                let choice = prompt.choice;
                if prompt.remember {
                    self.manager.settings.duplicate_action = choice;
                    self.manager.persist_async();
                }
                self.apply_duplicate_choice(prompt, choice);
            }
        }
    }

    fn apply_duplicate_choice(&mut self, prompt: DuplicatePrompt, choice: DuplicateAction) {
        let DuplicatePrompt {
            mut submit,
            existing,
            numbered_name,
            ..
        } = prompt;
        match choice {
            DuplicateAction::Ask | DuplicateAction::AddNumbered => {
                submit.file_name = numbered_name.clone();
                self.add_from_submit(submit);
                self.set_toast(format!("Added as \"{numbered_name}\""));
            }
            DuplicateAction::Overwrite => {
                let target = submit.save_dir.join(&submit.file_name);
                let mut ids: Vec<Uuid> = self
                    .manager
                    .tasks
                    .iter()
                    .filter(|t| t.final_path() == target)
                    .map(|t| t.id)
                    .collect();
                if let Some(id) = existing.id {
                    if !ids.contains(&id) {
                        ids.push(id);
                    }
                }
                for id in ids {
                    self.manager.remove_task(id, true);
                    self.progress_ui.remove(&id);
                    self.completed_popups.retain(|c| c.id != id);
                    self.selected_ids.remove(&id);
                    if self.selected_id == Some(id) {
                        self.selected_id = None;
                    }
                }
                let _ = std::fs::remove_file(&target);
                let _ = std::fs::remove_file(
                    submit
                        .save_dir
                        .join(format!("{}.idmpart", submit.file_name)),
                );
                self.add_from_submit(submit);
                self.set_toast("Re-downloading and overwriting the existing file");
            }
            DuplicateAction::ShowOrResume => {
                let found = existing.id.and_then(|id| {
                    self.manager
                        .tasks
                        .iter()
                        .find(|t| t.id == id)
                        .map(|t| (id, t.status))
                });
                match found {
                    Some((id, DownloadStatus::Complete)) => {
                        if existing.path.exists() {
                            if let Some(t) = self.manager.tasks.iter().find(|t| t.id == id) {
                                let info = CompletedInfo {
                                    id: t.id,
                                    url: t.url.clone(),
                                    file_name: t.file_name.clone(),
                                    save_dir: t.save_dir.clone(),
                                    category: t.category,
                                    size: t.total_size,
                                    minimized: false,
                                    maximized: false,
                                };
                                self.completed_popups.retain(|c| c.id != id);
                                self.completed_popups.push(info);
                            }
                        } else {
                            self.manager.redownload_task(id);
                            if let Some(t) = self.manager.tasks.iter_mut().find(|t| t.id == id) {
                                t.show_progress_window = true;
                            }
                            self.set_toast("File was missing — downloading it again");
                        }
                    }
                    Some((id, status)) => {
                        if !status.is_active() {
                            self.manager.start_task(id);
                        }
                        if let Some(t) = self.manager.tasks.iter_mut().find(|t| t.id == id) {
                            t.show_progress_window = true;
                        }
                        self.set_toast("Resuming the existing download");
                    }
                    None => {
                        let _ = open::that_detached(&existing.path);
                    }
                }
                if let Some(id) = existing.id {
                    self.select_single(id);
                }
            }
        }
    }

    /// Completed downloads open the "Download complete" dialog; others open the live progress window.
    fn show_task_window(&mut self, id: Uuid) {
        let Some(t) = self.manager.tasks.iter_mut().find(|x| x.id == id) else {
            return;
        };
        if t.status == DownloadStatus::Complete {
            t.show_progress_window = false;
            let info = CompletedInfo {
                id: t.id,
                url: t.url.clone(),
                file_name: t.file_name.clone(),
                save_dir: t.save_dir.clone(),
                category: t.category,
                size: t.total_size,
                minimized: false,
                maximized: false,
            };
            self.completed_popups.retain(|c| c.id != id);
            self.completed_popups.push(info);
        } else {
            t.show_progress_window = true;
        }
    }

    fn select_single(&mut self, id: Uuid) {
        self.selected_id = Some(id);
        self.selected_ids.clear();
        self.selected_ids.insert(id);
    }

    fn toggle_select(&mut self, id: Uuid) {
        if self.selected_ids.contains(&id) {
            self.selected_ids.remove(&id);
            if self.selected_id == Some(id) {
                self.selected_id = self.selected_ids.iter().copied().next();
            }
        } else {
            self.selected_ids.insert(id);
            self.selected_id = Some(id);
        }
    }

    fn select_range_to(&mut self, ids: &[Uuid], target: Uuid) {
        let Some(end_idx) = ids.iter().position(|x| *x == target) else {
            self.select_single(target);
            return;
        };
        let anchor_idx = self
            .selected_id
            .and_then(|a| ids.iter().position(|x| *x == a))
            .unwrap_or(end_idx);
        let (lo, hi) = if anchor_idx <= end_idx {
            (anchor_idx, end_idx)
        } else {
            (end_idx, anchor_idx)
        };
        self.selected_ids.clear();
        for &id in &ids[lo..=hi] {
            self.selected_ids.insert(id);
        }
        if self.selected_id.is_none() {
            self.selected_id = Some(target);
        }
    }

    fn active_selection(&self) -> Vec<Uuid> {
        let mut out: Vec<Uuid> = self
            .manager
            .tasks
            .iter()
            .filter(|t| self.selected_ids.contains(&t.id))
            .map(|t| t.id)
            .collect();
        if out.is_empty() {
            if let Some(id) = self.selected_id {
                if self.manager.tasks.iter().any(|t| t.id == id) {
                    out.push(id);
                }
            }
        }
        out
    }

    fn request_delete_ids(&mut self, ids: Vec<Uuid>) {
        if ids.is_empty() {
            return;
        }
        self.confirm_delete_id = ids.first().copied();
        self.confirm_delete_ids = ids;
        self.confirm_delete_file = false;
    }

    fn render_window_resize_handles(&self, ctx: &egui::Context) {
        let is_max = ctx.input(|i| i.viewport().maximized.unwrap_or(false));
        if is_max {
            return;
        }
        // Avoid interfering with menus, active drags, or popups
        if ctx.is_context_menu_open() {
            return;
        }
        let (pos_opt, primary_pressed, any_down, any_released) = ctx.input(|i| {
            (
                i.pointer.hover_pos(),
                i.pointer.primary_pressed(),
                i.pointer.any_down(),
                i.pointer.any_released(),
            )
        });
        if any_released {
            ctx.set_cursor_icon(egui::CursorIcon::Default);
            return;
        }
        if any_down && !primary_pressed {
            return;
        }

        let rect = ctx.screen_rect();
        let edge = 5.0;
        let corner = 12.0;

        let Some(pos) = pos_opt else {
            return;
        };
        if !rect.contains(pos) {
            return;
        }

        // Don't steal clicks from the Minimize / Maximize / Close titlebar buttons
        let near_window_buttons = pos.x > rect.right() - 122.0 && pos.y < rect.top() + 34.0;

        let left = pos.x <= rect.left() + edge;
        let right = pos.x >= rect.right() - edge;
        let top = pos.y <= rect.top() + edge;
        let bottom = pos.y >= rect.bottom() - edge;

        let tl = pos.x <= rect.left() + corner && pos.y <= rect.top() + corner;
        let tr = pos.x >= rect.right() - corner && pos.y <= rect.top() + corner && !near_window_buttons;
        let bl = pos.x <= rect.left() + corner && pos.y >= rect.bottom() - corner;
        let br = pos.x >= rect.right() - corner && pos.y >= rect.bottom() - corner;

        let hit = if tl && (left || top) {
            Some((egui::ResizeDirection::NorthWest, egui::CursorIcon::ResizeNwSe))
        } else if tr && (right || top) {
            Some((egui::ResizeDirection::NorthEast, egui::CursorIcon::ResizeNeSw))
        } else if bl && (left || bottom) {
            Some((egui::ResizeDirection::SouthWest, egui::CursorIcon::ResizeNeSw))
        } else if br {
            Some((egui::ResizeDirection::SouthEast, egui::CursorIcon::ResizeNwSe))
        } else if left {
            Some((egui::ResizeDirection::West, egui::CursorIcon::ResizeHorizontal))
        } else if right {
            Some((egui::ResizeDirection::East, egui::CursorIcon::ResizeHorizontal))
        } else if top && !near_window_buttons {
            Some((egui::ResizeDirection::North, egui::CursorIcon::ResizeVertical))
        } else if bottom {
            Some((egui::ResizeDirection::South, egui::CursorIcon::ResizeVertical))
        } else {
            None
        };

        if let Some((dir, cursor)) = hit {
            ctx.set_cursor_icon(cursor);
            if primary_pressed {
                ctx.send_viewport_cmd(egui::ViewportCommand::BeginResize(dir));
            }
        }
    }

    fn sync_child_viewport_size(
        child_heights: &mut HashMap<egui::ViewportId, f32>,
        vctx: &egui::Context,
        vp_id: egui::ViewportId,
        width: f32,
        measured_h: Option<f32>,
    ) {
        if let Some(h) = measured_h {
            let h = h.ceil();
            let prev = child_heights.get(&vp_id).copied();
            if prev.is_none_or(|p| (p - h).abs() > 4.0) {
                vctx.send_viewport_cmd(egui::ViewportCommand::InnerSize(Vec2::new(
                    width.ceil(),
                    h,
                )));
                child_heights.insert(vp_id, h);
            }
        }
    }

    fn set_toast(&mut self, msg: impl Into<String>) {
        self.status_toast = Some((msg.into(), std::time::Instant::now()));
    }

    fn filtered_sorted_ids(&self) -> Vec<Uuid> {
        let query = self.search_query.trim().to_ascii_lowercase();
        let mut items: Vec<&DownloadTask> = self
            .manager
            .tasks
            .iter()
            .filter(|t| match self.filter {
                SidebarFilter::AllDownloads => true,
                SidebarFilter::Category(cat) => t.category == cat,
                SidebarFilter::Unfinished => t.status != DownloadStatus::Complete,
                SidebarFilter::Finished => t.status == DownloadStatus::Complete,
                SidebarFilter::GrabberProjects => false,
                SidebarFilter::Queues => matches!(
                    t.status,
                    DownloadStatus::Queued | DownloadStatus::Paused
                ),
            })
            .filter(|t| {
                if query.is_empty() {
                    true
                } else {
                    t.file_name.to_ascii_lowercase().contains(&query)
                        || t.description.to_ascii_lowercase().contains(&query)
                        || t.url.to_ascii_lowercase().contains(&query)
                }
            })
            .collect();

        items.sort_by(|a, b| {
            let ord = match self.sort_col {
                SortColumn::FileName => a
                    .file_name
                    .to_ascii_lowercase()
                    .cmp(&b.file_name.to_ascii_lowercase()),
                SortColumn::Size => a.total_size.unwrap_or(0).cmp(&b.total_size.unwrap_or(0)),
                SortColumn::Status => a.status_text().cmp(&b.status_text()),
                SortColumn::TimeLeft => a
                    .eta_seconds()
                    .unwrap_or(u64::MAX)
                    .cmp(&b.eta_seconds().unwrap_or(u64::MAX)),
                SortColumn::TransferRate => a.speed_bps.cmp(&b.speed_bps),
                SortColumn::LastTry => a.last_try.cmp(&b.last_try),
                SortColumn::Description => a
                    .description
                    .to_ascii_lowercase()
                    .cmp(&b.description.to_ascii_lowercase()),
            };
            if self.sort_asc {
                ord
            } else {
                ord.reverse()
            }
        });

        items.into_iter().map(|t| t.id).collect()
    }

    fn count_for(&self, filter: SidebarFilter) -> usize {
        self.manager
            .tasks
            .iter()
            .filter(|t| match filter {
                SidebarFilter::AllDownloads => true,
                SidebarFilter::Category(cat) => t.category == cat,
                SidebarFilter::Unfinished => t.status != DownloadStatus::Complete,
                SidebarFilter::Finished => t.status == DownloadStatus::Complete,
                SidebarFilter::GrabberProjects => false,
                SidebarFilter::Queues => {
                    matches!(t.status, DownloadStatus::Queued | DownloadStatus::Paused)
                }
            })
            .count()
    }

    fn toggle_sort(&mut self, col: SortColumn) {
        if self.sort_col == col {
            self.sort_asc = !self.sort_asc;
        } else {
            self.sort_col = col;
            self.sort_asc = true;
        }
    }

    fn header_label(&self, title: &str, col: SortColumn) -> String {
        if self.sort_col == col {
            if self.sort_asc {
                format!("{title} ▲")
            } else {
                format!("{title} ▼")
            }
        } else {
            title.to_string()
        }
    }

    fn render_title_bar(&mut self, ctx: &egui::Context) {
        let is_max = ctx.input(|i| i.viewport().maximized.unwrap_or(false));
        egui::TopBottomPanel::top("idm_custom_titlebar")
            .exact_height(34.0)
            .show_separator_line(false)
            .frame(
                egui::Frame::new()
                    .fill(theme::TITLEBAR_BG)
                    .corner_radius(egui::CornerRadius {
                        nw: if is_max { 0 } else { theme::OUTER_WINDOW_RADIUS },
                        ne: if is_max { 0 } else { theme::OUTER_WINDOW_RADIUS },
                        sw: 0,
                        se: 0,
                    })
                    .inner_margin(Margin::symmetric(12, 4))
                    .stroke(Stroke::new(1.0_f32, theme::BORDER_MID)),
            )
            .show(ctx, |ui| {
                ui.horizontal_centered(|ui| {
                    // Draggable area on the left (app logo + title)
                    icons::draw_app_logo(ui, 20.0);
                    ui.add_space(2.0);
                    let drag_w = (ui.available_width() - 122.0).max(40.0);
                    let (drag_rect, drag_resp) =
                        ui.allocate_exact_size(Vec2::new(drag_w, 26.0), egui::Sense::click_and_drag());
                    ui.painter().text(
                        drag_rect.left_center(),
                        egui::Align2::LEFT_CENTER,
                        "Internet Download Manager (IDM-RS)",
                        egui::FontId::proportional(12.6),
                        theme::TEXT_DARK,
                    );
                    if drag_resp.drag_started_by(egui::PointerButton::Primary) {
                        ctx.send_viewport_cmd(egui::ViewportCommand::StartDrag);
                    }
                    if drag_resp.double_clicked() {
                        ctx.send_viewport_cmd(egui::ViewportCommand::Maximized(!is_max));
                    }

                    // Modern rounded window control buttons (Minimize / Maximize / Close)
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        ui.spacing_mut().item_spacing.x = 4.0;
                        if icons::window_control_button(ui, WindowBtn::Close)
                            .on_hover_text("Close")
                            .clicked()
                        {
                            self.manager.persist_now();
                            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                        }
                        if icons::window_control_button(ui, WindowBtn::Maximize(is_max))
                            .on_hover_text(if is_max { "Restore" } else { "Maximize" })
                            .clicked()
                        {
                            ctx.send_viewport_cmd(egui::ViewportCommand::Maximized(!is_max));
                        }
                        if icons::window_control_button(ui, WindowBtn::Minimize)
                            .on_hover_text("Minimize")
                            .clicked()
                        {
                            ctx.send_viewport_cmd(egui::ViewportCommand::Minimized(true));
                        }
                    });
                });
            });
    }

    fn render_menu_bar(&mut self, ctx: &egui::Context) {
        let focus_search = ctx.input(|i| i.modifiers.ctrl && i.key_pressed(egui::Key::F));
        egui::TopBottomPanel::top("idm_menu_bar")
            .exact_height(28.0)
            .show_separator_line(false)
            .frame(
                egui::Frame::new()
                    .fill(theme::MENU_BG)
                    .inner_margin(Margin::symmetric(10, 3))
                    .stroke(Stroke::new(1.0_f32, theme::GRID_LINE)),
            )
            .show(ctx, |ui| {
                ui.spacing_mut().interact_size.y = 20.0;
                egui::menu::bar(ui, |ui| {
                    ui.menu_button("Tasks", |ui| {
                        if ui.button("Add new download...   (Ctrl+N)").clicked() {
                            let hint = self.clipboard.current_url_hint();
                            self.add_url_dialog.show_with_url(hint);
                            ui.close_menu();
                        }
                        if ui.button("Add batch download...").clicked() {
                            self.batch_dialog.show();
                            ui.close_menu();
                        }
                        if ui.button("Run site grabber...").clicked() {
                            self.grabber_dialog.show();
                            ui.close_menu();
                        }
                        ui.separator();
                        if ui.button("Show progress window").clicked() {
                            if let Some(id) = self.selected_id {
                                self.show_task_window(id);
                            }
                            ui.close_menu();
                        }
                        ui.separator();
                        if ui.button("Exit").clicked() {
                            self.manager.persist_now();
                            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                        }
                    });

                    ui.menu_button("File", |ui| {
                        let has_sel = self.selected_id.is_some();
                        if ui
                            .add_enabled(has_sel, egui::Button::new("Open"))
                            .clicked()
                        {
                            if let Some(id) = self.selected_id {
                                self.open_task_file(id);
                            }
                            ui.close_menu();
                        }
                        if ui
                            .add_enabled(has_sel, egui::Button::new("Open folder"))
                            .clicked()
                        {
                            if let Some(id) = self.selected_id {
                                self.open_task_folder(id);
                            }
                            ui.close_menu();
                        }
                        ui.separator();
                        if ui
                            .add_enabled(has_sel, egui::Button::new("Stop download"))
                            .clicked()
                        {
                            if let Some(id) = self.selected_id {
                                self.manager.pause_task(id);
                            }
                            ui.close_menu();
                        }
                        if ui
                            .add_enabled(has_sel, egui::Button::new("Resume download"))
                            .clicked()
                        {
                            if let Some(id) = self.selected_id {
                                self.manager.start_task(id);
                            }
                            ui.close_menu();
                        }
                        if ui
                            .add_enabled(has_sel, egui::Button::new("Redownload"))
                            .clicked()
                        {
                            if let Some(id) = self.selected_id {
                                self.manager.redownload_task(id);
                            }
                            ui.close_menu();
                        }
                        ui.separator();
                        if ui
                            .add_enabled(has_sel, egui::Button::new("Remove"))
                            .clicked()
                        {
                            self.confirm_delete_id = self.selected_id;
                            self.confirm_delete_file = false;
                            ui.close_menu();
                        }
                    });

                    ui.menu_button("Downloads", |ui| {
                        if ui.button("Pause All").clicked() {
                            self.manager.pause_all();
                            ui.close_menu();
                        }
                        if ui.button("Delete all completed").clicked() {
                            self.manager.delete_completed();
                            ui.close_menu();
                        }
                        ui.separator();
                        if ui.button("Start queue").clicked() {
                            self.manager.start_queue();
                            ui.close_menu();
                        }
                        if ui.button("Stop queue").clicked() {
                            self.manager.pause_all();
                            ui.close_menu();
                        }
                        ui.separator();
                        ui.menu_button("Speed Limiter", |ui| {
                            let enabled = self.manager.settings.speed_limiter_enabled;
                            if ui
                                .button(if enabled {
                                    "Turn off"
                                } else {
                                    "Turn on"
                                })
                                .clicked()
                            {
                                let kbps = self.manager.settings.speed_limit_kbps;
                                self.manager.update_global_speed_limit(!enabled, kbps);
                                ui.close_menu();
                            }
                            if ui.button("Settings...").clicked() {
                                self.speed_limiter_dialog.show(
                                    self.manager.settings.speed_limiter_enabled,
                                    self.manager.settings.speed_limit_kbps,
                                );
                                ui.close_menu();
                            }
                        });
                        let mut cb_on = self.manager.settings.clipboard_monitor_enabled;
                        if ui
                            .checkbox(&mut cb_on, "Monitor clipboard for URLs")
                            .changed()
                        {
                            self.manager.settings.clipboard_monitor_enabled = cb_on;
                            self.manager.persist_async();
                        }
                        ui.separator();
                        if ui.button("Options...").clicked() {
                            self.options_dialog.show(&self.manager.settings);
                            ui.close_menu();
                        }
                    });

                    ui.menu_button("View", |ui| {
                        let mut sb = self.show_sidebar;
                        if ui.checkbox(&mut sb, "Categories Panel").changed() {
                            self.show_sidebar = sb;
                        }
                        ui.separator();
                        if ui.button("All Downloads").clicked() {
                            self.filter = SidebarFilter::AllDownloads;
                            ui.close_menu();
                        }
                        if ui.button("Unfinished").clicked() {
                            self.filter = SidebarFilter::Unfinished;
                            ui.close_menu();
                        }
                        if ui.button("Finished").clicked() {
                            self.filter = SidebarFilter::Finished;
                            ui.close_menu();
                        }
                        ui.separator();
                        if ui.button("Sort by File Name").clicked() {
                            self.toggle_sort(SortColumn::FileName);
                            ui.close_menu();
                        }
                        if ui.button("Sort by Size").clicked() {
                            self.toggle_sort(SortColumn::Size);
                            ui.close_menu();
                        }
                        if ui.button("Sort by Last Try Date").clicked() {
                            self.toggle_sort(SortColumn::LastTry);
                            ui.close_menu();
                        }
                    });

                    ui.menu_button("Help", |ui| {
                        if ui.button("About IDM-RS...").clicked() {
                            self.show_about = true;
                            ui.close_menu();
                        }
                    });

                    // Clean right-aligned Search box inside the spacious Menu Bar
                    let avail = ui.available_width();
                    if avail >= 110.0 {
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if !self.search_query.is_empty()
                                && ui
                                    .add(
                                        egui::Button::new(
                                            RichText::new("×").size(12.0).color(theme::TEXT_MUTED),
                                        )
                                        .frame(false),
                                    )
                                    .on_hover_text("Clear search")
                                    .clicked()
                            {
                                self.search_query.clear();
                            }
                            let box_w = (avail - if self.search_query.is_empty() { 16.0 } else { 36.0 })
                                .clamp(90.0, 190.0);
                            let hint = if box_w >= 135.0 {
                                "Search downloads... (Ctrl+F)"
                            } else {
                                "Search..."
                            };
                            let resp = ui.add(
                                egui::TextEdit::singleline(&mut self.search_query)
                                    .id(egui::Id::new("idm_menu_search"))
                                    .desired_width(box_w)
                                    .font(egui::FontId::proportional(11.4))
                                    .hint_text(hint),
                            );
                            if focus_search {
                                resp.request_focus();
                            }
                        });
                    }
                });
            });
    }

    fn render_toolbar(&mut self, ctx: &egui::Context) {
        let sel_ids = self.active_selection();
        let can_resume = sel_ids.iter().any(|id| {
            self.manager.tasks.iter().any(|t| {
                t.id == *id
                    && matches!(
                        t.status,
                        DownloadStatus::Paused | DownloadStatus::Queued | DownloadStatus::Error
                    )
            })
        });
        let can_stop = sel_ids.iter().any(|id| {
            self.manager.tasks.iter().any(|t| {
                t.id == *id
                    && matches!(
                        t.status,
                        DownloadStatus::Connecting | DownloadStatus::Downloading | DownloadStatus::Queued
                    )
            })
        });
        let can_stop_all = self.manager.has_active()
            || self
                .manager
                .tasks
                .iter()
                .any(|t| t.status == DownloadStatus::Queued);
        let can_delete = !sel_ids.is_empty();
        let can_del_done = self
            .manager
            .tasks
            .iter()
            .any(|t| t.status == DownloadStatus::Complete);
        let limiter_on = self.manager.settings.speed_limiter_enabled;

        egui::TopBottomPanel::top("idm_toolbar")
            .exact_height(74.0)
            .frame(egui::Frame::new().inner_margin(Margin::same(0)))
            .show(ctx, |ui| {
                let rect = ui.max_rect();
                theme::fill_vertical_gradient(
                    ui.painter(),
                    rect,
                    theme::TOOLBAR_TOP,
                    theme::TOOLBAR_BOTTOM,
                );
                ui.painter().line_segment(
                    [rect.left_bottom(), rect.right_bottom()],
                    Stroke::new(1.0_f32, theme::BORDER_MID),
                );

                ui.horizontal_centered(|ui| {
                    ui.add_space(4.0);
                    ui.spacing_mut().item_spacing = Vec2::new(2.0, 0.0);

                    if icons::toolbar_button(ui, ToolbarIcon::AddUrl, "Add URL", true, false, false)
                        .clicked()
                    {
                        let hint = self.clipboard.current_url_hint();
                        self.add_url_dialog.show_with_url(hint);
                    }
                    if icons::toolbar_button(ui, ToolbarIcon::Resume, "Resume", can_resume, false, false)
                        .clicked()
                    {
                        let targets = self.active_selection();
                        let show_prog = targets.len() == 1 && self.manager.settings.show_progress_on_start;
                        for id in targets {
                            let resumable = self.manager.tasks.iter().any(|t| {
                                t.id == id
                                    && matches!(
                                        t.status,
                                        DownloadStatus::Paused
                                            | DownloadStatus::Queued
                                            | DownloadStatus::Error
                                    )
                            });
                            if resumable {
                                self.manager.start_task(id);
                                if show_prog {
                                    if let Some(t) =
                                        self.manager.tasks.iter_mut().find(|x| x.id == id)
                                    {
                                        t.show_progress_window = true;
                                    }
                                }
                            }
                        }
                    }
                    if icons::toolbar_button(ui, ToolbarIcon::Stop, "Stop", can_stop, false, false)
                        .clicked()
                    {
                        for id in self.active_selection() {
                            self.manager.pause_task(id);
                        }
                    }
                    if icons::toolbar_button(
                        ui,
                        ToolbarIcon::StopAll,
                        "Stop All",
                        can_stop_all,
                        false,
                        false,
                    )
                    .clicked()
                    {
                        self.manager.pause_all();
                    }
                    if icons::toolbar_button(ui, ToolbarIcon::Delete, "Delete", can_delete, false, false)
                        .clicked()
                    {
                        let targets = self.active_selection();
                        self.request_delete_ids(targets);
                    }
                    if icons::toolbar_button(
                        ui,
                        ToolbarIcon::DeleteCompleted,
                        "Delete Co...",
                        can_del_done,
                        false,
                        false,
                    )
                    .on_hover_text("Delete Completed")
                    .clicked()
                    {
                        self.manager.delete_completed();
                    }
                    if icons::toolbar_button(ui, ToolbarIcon::Options, "Options", true, false, false)
                        .clicked()
                    {
                        self.options_dialog.show(&self.manager.settings);
                    }
                    if icons::toolbar_button(ui, ToolbarIcon::Scheduler, "Scheduler", true, false, false)
                        .clicked()
                    {
                        self.scheduler.max_concurrent = self.manager.settings.max_concurrent_downloads;
                        self.scheduler.speed_limit_enabled = self.manager.settings.speed_limiter_enabled;
                        self.scheduler.speed_limit_kbps = self.manager.settings.speed_limit_kbps;
                        self.scheduler.open = true;
                    }
                    if icons::toolbar_button(
                        ui,
                        ToolbarIcon::StartQueue,
                        "Start Qu...",
                        true,
                        false,
                        true,
                    )
                    .on_hover_text("Start Queue")
                    .clicked()
                    {
                        self.manager.start_queue();
                        self.set_toast("Queue started");
                    }
                    if icons::toolbar_button(
                        ui,
                        ToolbarIcon::StopQueue,
                        "Stop Qu...",
                        can_stop_all,
                        false,
                        true,
                    )
                    .on_hover_text("Stop Queue")
                    .clicked()
                    {
                        self.manager.pause_all();
                        self.set_toast("Queue stopped");
                    }
                    if icons::toolbar_button(ui, ToolbarIcon::Grabber, "Grabber", true, false, false)
                        .clicked()
                    {
                        self.grabber_dialog.show();
                    }
                    if icons::toolbar_button(
                        ui,
                        ToolbarIcon::SpeedLimiter,
                        "Speed Limit",
                        true,
                        limiter_on,
                        false,
                    )
                    .on_hover_text(if limiter_on {
                        format!(
                            "Speed Limiter ON ({} KB/sec) — click to configure",
                            self.manager.settings.speed_limit_kbps
                        )
                    } else {
                        "Speed Limiter OFF — click to configure".to_string()
                    })
                    .clicked()
                    {
                        self.speed_limiter_dialog.show(
                            self.manager.settings.speed_limiter_enabled,
                            self.manager.settings.speed_limit_kbps,
                        );
                    }
                    if icons::toolbar_button(ui, ToolbarIcon::TellFriend, "About", true, false, false)
                        .clicked()
                    {
                        self.show_about = true;
                    }
                });
            });
    }

    fn render_sidebar(&mut self, ctx: &egui::Context) {
        if !self.show_sidebar {
            return;
        }
        egui::SidePanel::left("idm_categories")
            .resizable(true)
            .default_width(178.0)
            .min_width(142.0)
            .max_width(280.0)
            .frame(
                egui::Frame::new()
                    .fill(theme::WINDOW_BG)
                    .inner_margin(Margin::same(4)),
            )
            .show(ctx, |ui| {
                // Header bar with tiny close × matching real IDM 6.38
                ui.horizontal(|ui| {
                    ui.label(
                        RichText::new("Categories")
                            .size(11.5)
                            .color(theme::TEXT_DARK),
                    );
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ui
                            .add(
                                egui::Label::new(
                                    RichText::new("×").strong().size(13.0).color(theme::TEXT_DARK),
                                )
                                .sense(egui::Sense::click()),
                            )
                            .on_hover_text("Hide Categories")
                            .clicked()
                        {
                            self.show_sidebar = false;
                        }
                    });
                });
                ui.add_space(1.0);
                let inner = egui::Frame::new()
                    .fill(theme::PANE_WHITE)
                    .corner_radius(egui::CornerRadius::same(8))
                    .stroke(Stroke::new(1.0_f32, theme::BORDER_MID))
                    .inner_margin(Margin::same(6))
                    .show(ui, |ui| {
                        ui.set_min_size(ui.available_size());
                        egui::ScrollArea::vertical().show(ui, |ui| {
                            ui.spacing_mut().item_spacing.y = 2.0;
                            let all_count = self.count_for(SidebarFilter::AllDownloads);
                            ui.horizontal(|ui| {
                                ui.spacing_mut().item_spacing.x = 3.0;
                                // Classic Win32 [−]/[+] tree toggle box
                                let (box_r, box_resp) =
                                    ui.allocate_exact_size(Vec2::splat(11.0), egui::Sense::click());
                                ui.painter().rect_filled(box_r, 0.0, Color32::WHITE);
                                theme::draw_flat_border(ui.painter(), box_r, theme::BORDER_DARK);
                                let sym = if self.categories_expanded { "−" } else { "+" };
                                ui.painter().text(
                                    box_r.center(),
                                    egui::Align2::CENTER_CENTER,
                                    sym,
                                    egui::FontId::proportional(10.0),
                                    theme::TEXT_DARK,
                                );
                                if box_resp.clicked() {
                                    self.categories_expanded = !self.categories_expanded;
                                }
                                self.tree_row(
                                    ui,
                                    SidebarFilter::AllDownloads,
                                    &format!("All Downloads ({all_count})"),
                                    TreeIcon::AllDownloads,
                                );
                            });

                            if self.categories_expanded {
                                for cat in Category::TREE_ORDER {
                                    let cnt = self.count_for(SidebarFilter::Category(cat));
                                    ui.horizontal(|ui| {
                                        ui.spacing_mut().item_spacing.x = 2.0;
                                        // Subtle dotted/thin tree branch guide
                                        let (br, _) = ui.allocate_exact_size(
                                            Vec2::new(20.0, 15.0),
                                            egui::Sense::hover(),
                                        );
                                        let x = br.left() + 5.0;
                                        ui.painter().line_segment(
                                            [egui::pos2(x, br.top() - 2.0), egui::pos2(x, br.bottom() + 2.0)],
                                            Stroke::new(1.0_f32, theme::TREE_LINE),
                                        );
                                        ui.painter().line_segment(
                                            [egui::pos2(x, br.center().y), egui::pos2(br.right() - 2.0, br.center().y)],
                                            Stroke::new(1.0_f32, theme::TREE_LINE),
                                        );
                                        self.tree_row(
                                            ui,
                                            SidebarFilter::Category(cat),
                                            &format!("{} ({cnt})", cat.label()),
                                            icons::category_tree_icon(cat),
                                        );
                                    });
                                }
                            }

                            ui.add_space(3.0);
                            let unfin = self.count_for(SidebarFilter::Unfinished);
                            self.tree_row(
                                ui,
                                SidebarFilter::Unfinished,
                                &format!("Unfinished ({unfin})"),
                                TreeIcon::Unfinished,
                            );
                            let fin = self.count_for(SidebarFilter::Finished);
                            self.tree_row(
                                ui,
                                SidebarFilter::Finished,
                                &format!("Finished ({fin})"),
                                TreeIcon::Finished,
                            );
                            self.tree_row(
                                ui,
                                SidebarFilter::GrabberProjects,
                                "Grabber projects",
                                TreeIcon::Grabber,
                            );
                            let q_cnt = self.count_for(SidebarFilter::Queues);
                            self.tree_row(
                                ui,
                                SidebarFilter::Queues,
                                &format!("Queues ({q_cnt})"),
                                TreeIcon::Queues,
                            );
                        });
                    });
                theme::draw_flat_border(ui.painter(), inner.response.rect, theme::BORDER_MID);
            });
    }

    fn tree_row(&mut self, ui: &mut egui::Ui, target: SidebarFilter, label: &str, icon: TreeIcon) {
        let selected = self.filter == target;
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 5.0;
            icons::draw_tree_icon(ui, icon);
            let text = RichText::new(label)
                .size(11.8)
                .color(if selected {
                    Color32::WHITE
                } else {
                    theme::TEXT_DARK
                });
            let resp = ui.add(
                egui::Label::new(text)
                    .selectable(false)
                    .sense(egui::Sense::click()),
            );
            if selected {
                let bg = resp.rect.expand2(Vec2::new(3.0, 1.0));
                ui.painter().rect_filled(bg, 0.0, theme::SELECT_BG);
                ui.painter().text(
                    resp.rect.left_center(),
                    egui::Align2::LEFT_CENTER,
                    label,
                    egui::FontId::proportional(11.8),
                    Color32::WHITE,
                );
            }
            if resp.clicked() {
                self.filter = target;
            }
        });
    }

    fn render_table(&mut self, ctx: &egui::Context) {
        let ids = self.filtered_sorted_ids();
        let mut pending_actions: Vec<RowAction> = Vec::new();

        egui::CentralPanel::default()
            .frame(
                egui::Frame::new()
                    .fill(theme::WINDOW_BG)
                    .inner_margin(Margin::same(4)),
            )
            .show(ctx, |ui| {
                ui.add_space(if self.show_sidebar { 16.0 } else { 0.0 });
                let outer = egui::Frame::new()
                    .fill(theme::PANE_WHITE)
                    .corner_radius(egui::CornerRadius::same(8))
                    .stroke(Stroke::new(1.0_f32, theme::BORDER_MID))
                    .inner_margin(Margin::same(4))
                    .show(ui, |ui| {
                        let available_h = ui.available_height();
                        let text_height = 20.0;

                        let table = TableBuilder::new(ui)
                            .striped(false)
                            .resizable(true)
                            .cell_layout(egui::Layout::left_to_right(egui::Align::Center))
                            .min_scrolled_height(0.0)
                            .max_scroll_height(available_h)
                            .sense(egui::Sense::click())
                            .column(Column::initial(220.0).at_least(120.0).clip(true)) // File Name
                            .column(Column::exact(26.0))                               // Q
                            .column(Column::initial(84.0).at_least(60.0).clip(true))   // Size
                            .column(Column::initial(108.0).at_least(70.0).clip(true))  // Status
                            .column(Column::initial(88.0).at_least(58.0).clip(true))   // Time left
                            .column(Column::initial(104.0).at_least(68.0).clip(true))  // Transfer rate
                            .column(Column::initial(120.0).at_least(80.0).clip(true))  // Last Try Date
                            .column(Column::remainder().at_least(90.0).clip(true));    // Description

                        let name_hdr = self.header_label("File Name", SortColumn::FileName);
                        let size_hdr = self.header_label("Size", SortColumn::Size);
                        let status_hdr = self.header_label("Status", SortColumn::Status);
                        let eta_hdr = self.header_label("Time left", SortColumn::TimeLeft);
                        let rate_hdr = self.header_label("Transfer rate", SortColumn::TransferRate);
                        let date_hdr = self.header_label("Last Try Date", SortColumn::LastTry);
                        let desc_hdr = self.header_label("Description", SortColumn::Description);

                        table
                            .header(22.0, |mut header| {
                                let paint_hdr = |ui: &mut egui::Ui| {
                                    let r = ui.max_rect();
                                    theme::fill_vertical_gradient(
                                        ui.painter(),
                                        r,
                                        theme::HEADER_TOP,
                                        theme::HEADER_BOTTOM,
                                    );
                                    ui.painter().line_segment(
                                        [r.right_top(), r.right_bottom()],
                                        Stroke::new(1.0_f32, theme::GRID_LINE),
                                    );
                                    ui.painter().line_segment(
                                        [r.left_bottom(), r.right_bottom()],
                                        Stroke::new(1.0_f32, theme::BORDER_MID),
                                    );
                                };
                                for (i, (title, col)) in [
                                    (name_hdr, Some(SortColumn::FileName)),
                                    ("Q".to_string(), None),
                                    (size_hdr, Some(SortColumn::Size)),
                                    (status_hdr, Some(SortColumn::Status)),
                                    (eta_hdr, Some(SortColumn::TimeLeft)),
                                    (rate_hdr, Some(SortColumn::TransferRate)),
                                    (date_hdr, Some(SortColumn::LastTry)),
                                    (desc_hdr, Some(SortColumn::Description)),
                                ]
                                .into_iter()
                                .enumerate()
                                {
                                    let _ = i;
                                    header.col(|ui| {
                                        paint_hdr(ui);
                                        let resp = ui.add(
                                            egui::Label::new(
                                                RichText::new(title)
                                                    .size(11.3)
                                                    .color(theme::TEXT_DARK),
                                            )
                                            .selectable(false)
                                            .sense(egui::Sense::click()),
                                        );
                                        if let Some(c) = col {
                                            if resp.clicked() {
                                                self.toggle_sort(c);
                                            }
                                        }
                                    });
                                }
                            })
                            .body(|body| {
                                body.rows(text_height, ids.len(), |mut row| {
                                    let row_idx = row.index();
                                    let id = ids[row_idx];
                                    let Some(task) = self.manager.tasks.iter().find(|t| t.id == id)
                                    else {
                                        return;
                                    };
                                    let is_sel = self.selected_ids.contains(&id)
                                        || self.selected_id == Some(id);
                                    row.set_selected(is_sel);

                                    let fg = if is_sel {
                                        Color32::WHITE
                                    } else {
                                        theme::TEXT_DARK
                                    };
                                    let grid_col = if is_sel {
                                        Color32::from_rgba_unmultiplied(255, 255, 255, 55)
                                    } else {
                                        theme::GRID_LINE
                                    };
                                    let paint_cell_grid = |ui: &mut egui::Ui, draw_right: bool| {
                                        let r = ui.max_rect();
                                        let stroke = Stroke::new(1.0_f32, grid_col);
                                        ui.painter().line_segment(
                                            [r.left_bottom(), r.right_bottom()],
                                            stroke,
                                        );
                                        if draw_right {
                                            ui.painter().line_segment(
                                                [r.right_top(), r.right_bottom()],
                                                stroke,
                                            );
                                        }
                                    };

                                    let (mods_shift, mods_ctrl) =
                                        ctx.input(|i| (i.modifiers.shift, i.modifiers.ctrl));
                                    let mut clicked_row = false;
                                    let mut right_clicked_row = false;

                                    let sel_for_menu: Vec<Uuid> = if self.selected_ids.contains(&id)
                                        && self.selected_ids.len() > 1
                                    {
                                        ids.iter()
                                            .copied()
                                            .filter(|x| self.selected_ids.contains(x))
                                            .collect()
                                    } else {
                                        vec![id]
                                    };
                                    let multi_count = sel_for_menu.len();

                                    let cell_menu = |ui: &mut egui::Ui, acts: &mut Vec<RowAction>| {
                                        if multi_count > 1 {
                                            ui.label(
                                                RichText::new(format!("{multi_count} selected"))
                                                    .strong()
                                                    .size(11.3)
                                                    .color(theme::TEXT_BLUE),
                                            );
                                            ui.separator();
                                            if ui
                                                .button(format!("Resume selected ({multi_count})"))
                                                .clicked()
                                            {
                                                acts.push(RowAction::ResumeMany(
                                                    sel_for_menu.clone(),
                                                ));
                                                ui.close_menu();
                                            }
                                            if ui
                                                .button(format!("Stop selected ({multi_count})"))
                                                .clicked()
                                            {
                                                acts.push(RowAction::PauseMany(
                                                    sel_for_menu.clone(),
                                                ));
                                                ui.close_menu();
                                            }
                                            ui.separator();
                                            if ui
                                                .button(format!("Copy {multi_count} URLs"))
                                                .clicked()
                                            {
                                                let joined = sel_for_menu
                                                    .iter()
                                                    .filter_map(|sid| {
                                                        self.manager
                                                            .tasks
                                                            .iter()
                                                            .find(|t| t.id == *sid)
                                                            .map(|t| t.url.clone())
                                                    })
                                                    .collect::<Vec<_>>()
                                                    .join("\n");
                                                acts.push(RowAction::CopyUrl(joined));
                                                ui.close_menu();
                                            }
                                            if ui
                                                .button(format!("Remove selected ({multi_count})"))
                                                .clicked()
                                            {
                                                acts.push(RowAction::ConfirmDeleteMany(
                                                    sel_for_menu.clone(),
                                                ));
                                                ui.close_menu();
                                            }
                                            return;
                                        }
                                        if ui.button("Open").clicked() {
                                            acts.push(RowAction::OpenFile(id));
                                            ui.close_menu();
                                        }
                                        if ui.button("Open folder").clicked() {
                                            acts.push(RowAction::OpenFolder(id));
                                            ui.close_menu();
                                        }
                                        ui.separator();
                                        if task.status.is_active() {
                                            if ui.button("Stop download").clicked() {
                                                acts.push(RowAction::Pause(id));
                                                ui.close_menu();
                                            }
                                        } else if task.status != DownloadStatus::Complete {
                                            if ui.button("Resume download").clicked() {
                                                acts.push(RowAction::Resume(id));
                                                ui.close_menu();
                                            }
                                        }
                                        if ui.button("Show progress window").clicked() {
                                            acts.push(RowAction::ShowProgress(id));
                                            ui.close_menu();
                                        }
                                        if ui.button("Redownload").clicked() {
                                            acts.push(RowAction::Redownload(id));
                                            ui.close_menu();
                                        }
                                        ui.separator();
                                        if ui.button("Properties / Move...").clicked() {
                                            acts.push(RowAction::Properties(id));
                                            ui.close_menu();
                                        }
                                        if ui.button("Copy URL").clicked() {
                                            acts.push(RowAction::CopyUrl(task.url.clone()));
                                            ui.close_menu();
                                        }
                                        if ui.button("Remove").clicked() {
                                            acts.push(RowAction::ConfirmDelete(id));
                                            ui.close_menu();
                                        }
                                    };

                                    row.col(|ui| {
                                        paint_cell_grid(ui, true);
                                        icons::draw_file_type_icon(
                                            ui,
                                            &task.file_name,
                                            task.category,
                                            task.status,
                                            16.0,
                                        );
                                        let r = ui.add(
                                            egui::Label::new(
                                                RichText::new(&task.file_name).color(fg),
                                            )
                                            .truncate()
                                            .selectable(false)
                                            .sense(egui::Sense::click()),
                                        );
                                        if r.clicked() {
                                            clicked_row = true;
                                        }
                                        if r.secondary_clicked() {
                                            right_clicked_row = true;
                                        }
                                        r.context_menu(|ui| cell_menu(ui, &mut pending_actions));
                                    });
                                    row.col(|ui| {
                                        paint_cell_grid(ui, true);
                                        icons::draw_queue_badge(ui, task.status);
                                    });
                                    row.col(|ui| {
                                        paint_cell_grid(ui, true);
                                        let s = task
                                            .total_size
                                            .map(format_bytes)
                                            .unwrap_or_else(|| "Unknown".to_string());
                                        let r = ui.add(
                                            egui::Label::new(RichText::new(s).color(fg))
                                                .selectable(false)
                                                .sense(egui::Sense::click()),
                                        );
                                        if r.clicked() {
                                            clicked_row = true;
                                        }
                                        if r.secondary_clicked() {
                                            right_clicked_row = true;
                                        }
                                        r.context_menu(|ui| cell_menu(ui, &mut pending_actions));
                                    });
                                    row.col(|ui| {
                                        paint_cell_grid(ui, true);
                                        let st_col = if is_sel {
                                            Color32::WHITE
                                        } else {
                                            match task.status {
                                                DownloadStatus::Complete => theme::TEXT_DARK,
                                                DownloadStatus::Error => theme::TEXT_RED,
                                                DownloadStatus::Downloading
                                                | DownloadStatus::Connecting => theme::TEXT_BLUE,
                                                _ => theme::TEXT_DARK,
                                            }
                                        };
                                        let r = ui.add(
                                            egui::Label::new(
                                                RichText::new(task.status_text()).color(st_col),
                                            )
                                            .truncate()
                                            .selectable(false)
                                            .sense(egui::Sense::click()),
                                        );
                                        if r.clicked() {
                                            clicked_row = true;
                                        }
                                        if r.secondary_clicked() {
                                            right_clicked_row = true;
                                        }
                                        r.context_menu(|ui| cell_menu(ui, &mut pending_actions));
                                    });
                                    row.col(|ui| {
                                        paint_cell_grid(ui, true);
                                        let eta = task
                                            .eta_seconds()
                                            .map(format_eta)
                                            .unwrap_or_default();
                                        let r = ui.add(
                                            egui::Label::new(RichText::new(eta).color(fg))
                                                .selectable(false)
                                                .sense(egui::Sense::click()),
                                        );
                                        if r.clicked() {
                                            clicked_row = true;
                                        }
                                        if r.secondary_clicked() {
                                            right_clicked_row = true;
                                        }
                                        r.context_menu(|ui| cell_menu(ui, &mut pending_actions));
                                    });
                                    row.col(|ui| {
                                        paint_cell_grid(ui, true);
                                        let rate = format_speed(task.speed_bps);
                                        let r = ui.add(
                                            egui::Label::new(RichText::new(rate).color(fg))
                                                .selectable(false)
                                                .sense(egui::Sense::click()),
                                        );
                                        if r.clicked() {
                                            clicked_row = true;
                                        }
                                        if r.secondary_clicked() {
                                            right_clicked_row = true;
                                        }
                                        r.context_menu(|ui| cell_menu(ui, &mut pending_actions));
                                    });
                                    row.col(|ui| {
                                        paint_cell_grid(ui, true);
                                        let dt = task.last_try.format("%b %d %H:%M:%S").to_string();
                                        let r = ui.add(
                                            egui::Label::new(RichText::new(dt).color(fg))
                                                .selectable(false)
                                                .sense(egui::Sense::click()),
                                        );
                                        if r.clicked() {
                                            clicked_row = true;
                                        }
                                        if r.secondary_clicked() {
                                            right_clicked_row = true;
                                        }
                                        r.context_menu(|ui| cell_menu(ui, &mut pending_actions));
                                    });
                                    row.col(|ui| {
                                        paint_cell_grid(ui, false);
                                        let r = ui.add(
                                            egui::Label::new(
                                                RichText::new(&task.description).color(fg),
                                            )
                                            .truncate()
                                            .selectable(false)
                                            .sense(egui::Sense::click()),
                                        );
                                        if r.clicked() {
                                            clicked_row = true;
                                        }
                                        if r.secondary_clicked() {
                                            right_clicked_row = true;
                                        }
                                        r.context_menu(|ui| cell_menu(ui, &mut pending_actions));
                                    });

                                    let is_complete = task.status == DownloadStatus::Complete;
                                    let resp = row.response();
                                    if resp.clicked() || clicked_row {
                                        if mods_shift {
                                            self.select_range_to(&ids, id);
                                        } else if mods_ctrl {
                                            self.toggle_select(id);
                                        } else {
                                            self.select_single(id);
                                        }
                                    }
                                    if resp.secondary_clicked() || right_clicked_row {
                                        if mods_shift {
                                            self.select_range_to(&ids, id);
                                        } else if mods_ctrl {
                                            if !self.selected_ids.contains(&id) {
                                                self.toggle_select(id);
                                            }
                                        } else if !self.selected_ids.contains(&id) {
                                            self.select_single(id);
                                        }
                                    }
                                    if resp.double_clicked() {
                                        if is_complete {
                                            pending_actions.push(RowAction::OpenFile(id));
                                        } else {
                                            pending_actions.push(RowAction::ShowProgress(id));
                                        }
                                    }
                                });
                            });

                        if ids.is_empty() {
                            ui.add_space(28.0);
                            ui.vertical_centered(|ui| {
                                ui.colored_label(
                                    theme::TEXT_MUTED,
                                    "No downloads here yet. Click \"Add URL\" (Ctrl+N) to start downloading.",
                                );
                            });
                        }
                    });
                theme::draw_sunken_border(ui.painter(), outer.response.rect);
            });

        for act in pending_actions {
            match act {
                RowAction::OpenFile(id) => self.open_task_file(id),
                RowAction::OpenFolder(id) => self.open_task_folder(id),
                RowAction::Pause(id) => self.manager.pause_task(id),
                RowAction::Resume(id) => {
                    self.manager.start_task(id);
                    if self.manager.settings.show_progress_on_start {
                        if let Some(t) = self.manager.tasks.iter_mut().find(|x| x.id == id) {
                            t.show_progress_window = true;
                        }
                    }
                }
                RowAction::ShowProgress(id) => {
                    self.show_task_window(id);
                }
                RowAction::Redownload(id) => self.manager.redownload_task(id),
                RowAction::Properties(id) => {
                    if let Some(t) = self.manager.tasks.iter().find(|x| x.id == id) {
                        self.properties_dialog.show(t);
                    }
                }
                RowAction::CopyUrl(url) => {
                    ctx.copy_text(url);
                    self.set_toast("URL(s) copied to clipboard");
                }
                RowAction::PauseMany(ids) => {
                    for id in ids {
                        self.manager.pause_task(id);
                    }
                }
                RowAction::ResumeMany(ids) => {
                    for id in ids {
                        let resumable = self.manager.tasks.iter().any(|t| {
                            t.id == id
                                && matches!(
                                    t.status,
                                    DownloadStatus::Paused
                                        | DownloadStatus::Queued
                                        | DownloadStatus::Error
                                )
                        });
                        if resumable {
                            self.manager.start_task(id);
                        }
                    }
                }
                RowAction::ConfirmDelete(id) => {
                    self.request_delete_ids(vec![id]);
                }
                RowAction::ConfirmDeleteMany(ids) => {
                    self.request_delete_ids(ids);
                }
            }
        }
    }

    fn render_status_bar(&mut self, ctx: &egui::Context) {
        let is_max = ctx.input(|i| i.viewport().maximized.unwrap_or(false));
        egui::TopBottomPanel::bottom("idm_status_bar")
            .exact_height(28.0)
            .show_separator_line(false)
            .frame(
                egui::Frame::new()
                    .fill(theme::WINDOW_BG)
                    .corner_radius(egui::CornerRadius {
                        nw: 0,
                        ne: 0,
                        sw: if is_max { 0 } else { theme::OUTER_WINDOW_RADIUS },
                        se: if is_max { 0 } else { theme::OUTER_WINDOW_RADIUS },
                    })
                    .inner_margin(Margin {
                        left: 12,
                        right: if is_max { 10 } else { 6 },
                        top: 4,
                        bottom: 4,
                    })
                    .stroke(Stroke::new(1.0_f32, theme::BORDER_MID)),
            )
            .show(ctx, |ui| {
                ui.spacing_mut().interact_size.y = 18.0;
                ui.horizontal(|ui| {
                    let active = self.manager.active_count();
                    let total = self.manager.tasks.len();
                    let sel_cnt = self.selected_ids.len();
                    let count_str = if sel_cnt > 1 {
                        format!("Downloads: {total}  |  Active: {active}  |  Selected: {sel_cnt}")
                    } else {
                        format!("Downloads: {total}  |  Active: {active}")
                    };
                    ui.label(RichText::new(count_str).size(11.0));
                    ui.separator();
                    let speed = self.manager.total_speed_bps();
                    let speed_str = if speed > 0 {
                        format_speed(speed)
                    } else {
                        "0 Bytes/sec".to_string()
                    };
                    ui.label(RichText::new(format!("Speed: {speed_str}")).size(11.0));
                    ui.separator();
                    let limiter_text = if self.manager.settings.speed_limiter_enabled {
                        format!("Limiter: {} KB/s", self.manager.settings.speed_limit_kbps)
                    } else {
                        "Limiter: Off".to_string()
                    };
                    if ui
                        .add(
                            egui::Label::new(
                                RichText::new(limiter_text).size(11.0).color(
                                    if self.manager.settings.speed_limiter_enabled {
                                        theme::TEXT_BLUE
                                    } else {
                                        theme::TEXT_MUTED
                                    },
                                ),
                            )
                            .sense(egui::Sense::click()),
                        )
                        .clicked()
                    {
                        self.speed_limiter_dialog.show(
                            self.manager.settings.speed_limiter_enabled,
                            self.manager.settings.speed_limit_kbps,
                        );
                    }
                    ui.separator();
                    let cb_text = if self.manager.settings.clipboard_monitor_enabled {
                        "Clipboard: On"
                    } else {
                        "Clipboard: Off"
                    };
                    if ui
                        .add(
                            egui::Label::new(RichText::new(cb_text).size(11.0).color(
                                if self.manager.settings.clipboard_monitor_enabled {
                                    theme::TEXT_GREEN
                                } else {
                                    theme::TEXT_MUTED
                                },
                            ))
                            .sense(egui::Sense::click()),
                        )
                        .clicked()
                    {
                        self.manager.settings.clipboard_monitor_enabled =
                            !self.manager.settings.clipboard_monitor_enabled;
                        self.manager.persist_async();
                    }
                    ui.separator();
                    let br_text = if !self.ipc_online {
                        "Browser: Offline"
                    } else if self.manager.settings.browser_integration_enabled {
                        "Browser: Ready"
                    } else {
                        "Browser: Paused"
                    };
                    if ui
                        .add(
                            egui::Label::new(RichText::new(br_text).size(11.0).color(
                                if self.ipc_online && self.manager.settings.browser_integration_enabled {
                                    theme::TEXT_GREEN
                                } else {
                                    theme::TEXT_MUTED
                                },
                            ))
                            .sense(egui::Sense::click()),
                        )
                        .clicked()
                    {
                        self.options_dialog.tab = options_dialog::OptionsTab::Browser;
                        self.options_dialog.show(&self.manager.settings);
                    }

                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if !is_max {
                            // Classic diagonal window resize grip in the bottom-right corner
                            let (grip_r, grip_resp) =
                                ui.allocate_exact_size(Vec2::new(16.0, 16.0), egui::Sense::click_and_drag());
                            let gp = ui.painter();
                            let col = if grip_resp.hovered() || grip_resp.is_pointer_button_down_on() {
                                theme::SELECT_BG
                            } else {
                                Color32::from_rgb(138, 150, 170)
                            };
                            for offset in [0.0, 4.0, 8.0] {
                                gp.line_segment(
                                    [
                                        egui::pos2(grip_r.right() - 2.0, grip_r.bottom() - 2.0 - offset - 3.0),
                                        egui::pos2(grip_r.right() - 2.0 - offset - 3.0, grip_r.bottom() - 2.0),
                                    ],
                                    Stroke::new(1.4_f32, col),
                                );
                            }
                            if grip_resp.hovered() {
                                ctx.set_cursor_icon(egui::CursorIcon::ResizeNwSe);
                            }
                            if grip_resp.drag_started_by(egui::PointerButton::Primary)
                                || (grip_resp.hovered()
                                    && ctx.input(|i| i.pointer.primary_pressed()))
                            {
                                ctx.send_viewport_cmd(egui::ViewportCommand::BeginResize(
                                    egui::ResizeDirection::SouthEast,
                                ));
                            }
                            let _ = grip_resp.on_hover_text("Drag to resize window");
                        }

                        if let Some((msg, at)) = &self.status_toast {
                            if at.elapsed() < std::time::Duration::from_secs(4) {
                                ui.add_space(6.0);
                                ui.colored_label(theme::TEXT_BLUE, msg);
                            }
                        }
                    });
                });
            });
    }

    fn render_delete_confirm(&mut self, ctx: &egui::Context) {
        if self.confirm_delete_ids.is_empty() {
            if let Some(id) = self.confirm_delete_id {
                self.confirm_delete_ids.push(id);
            } else {
                return;
            }
        }
        let ids_to_del: Vec<Uuid> = self
            .confirm_delete_ids
            .iter()
            .copied()
            .filter(|id| self.manager.tasks.iter().any(|t| t.id == *id))
            .collect();
        if ids_to_del.is_empty() {
            self.confirm_delete_id = None;
            self.confirm_delete_ids.clear();
            return;
        }
        let prompt = if ids_to_del.len() == 1 {
            let name = self
                .manager
                .tasks
                .iter()
                .find(|t| t.id == ids_to_del[0])
                .map(|t| t.file_name.clone())
                .unwrap_or_default();
            format!("Are you sure you want to remove \"{name}\" from the list?")
        } else {
            format!(
                "Are you sure you want to remove {} selected downloads from the list?",
                ids_to_del.len()
            )
        };

        let mut keep_open = true;
        egui::Window::new("Delete confirmation")
            .open(&mut keep_open)
            .collapsible(false)
            .resizable(false)
            .anchor(egui::Align2::CENTER_CENTER, Vec2::ZERO)
            .fixed_size(Vec2::new(400.0, 128.0))
            .frame(
                egui::Frame::window(&ctx.style())
                    .fill(theme::WINDOW_BG)
                    .inner_margin(Margin::same(12)),
            )
            .show(ctx, |ui| {
                ui.label(prompt);
                ui.add_space(6.0);
                ui.checkbox(
                    &mut self.confirm_delete_file,
                    if ids_to_del.len() == 1 {
                        "Also delete downloaded file from disk"
                    } else {
                        "Also delete downloaded files from disk"
                    },
                );
                ui.add_space(10.0);
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui.button("Cancel").clicked() {
                        self.confirm_delete_id = None;
                        self.confirm_delete_ids.clear();
                    }
                    if ui.button("OK").clicked() {
                        for id in &ids_to_del {
                            self.manager.remove_task(*id, self.confirm_delete_file);
                            self.selected_ids.remove(id);
                            if self.selected_id == Some(*id) {
                                self.selected_id = None;
                            }
                            self.progress_ui.remove(id);
                        }
                        if self.selected_id.is_none() {
                            self.selected_id = self.selected_ids.iter().copied().next();
                        }
                        self.confirm_delete_id = None;
                        self.confirm_delete_ids.clear();
                    }
                });
            });
        if !keep_open {
            self.confirm_delete_id = None;
            self.confirm_delete_ids.clear();
        }
    }

    fn open_task_file(&mut self, id: Uuid) {
        if let Some(t) = self.manager.tasks.iter().find(|x| x.id == id) {
            let path = t.final_path();
            if path.exists() {
                let _ = open::that_detached(path);
            } else {
                self.set_toast("File not found on disk yet");
            }
        }
    }

    fn open_task_folder(&mut self, id: Uuid) {
        if let Some(t) = self.manager.tasks.iter().find(|x| x.id == id) {
            let _ = open::that_detached(&t.save_dir);
        }
    }
}

enum RowAction {
    OpenFile(Uuid),
    OpenFolder(Uuid),
    Pause(Uuid),
    PauseMany(Vec<Uuid>),
    Resume(Uuid),
    ResumeMany(Vec<Uuid>),
    ShowProgress(Uuid),
    Redownload(Uuid),
    CopyUrl(String),
    Properties(Uuid),
    ConfirmDelete(Uuid),
    ConfirmDeleteMany(Vec<Uuid>),
}

impl eframe::App for IdmApp {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        if !self.theme_applied {
            theme::apply_classic_idm_theme(ctx);
            self.theme_applied = true;
        }

        // Open URL passed via CLI (--add-url) once on startup
        if let Some(url) = self.initial_url.take() {
            self.file_info_dialog
                .open_for_url(&self.manager, url, None, None);
        }

        // Poll engine progress events & trigger classic IDM "Download complete" dialog!
        let newly_completed = self.manager.poll_events();
        let mut popped_complete = false;
        for done_id in newly_completed {
            if let Some(t) = self.manager.tasks.iter_mut().find(|x| x.id == done_id) {
                t.show_progress_window = false;
                if self.manager.settings.show_complete_dialog {
                    self.completed_popups.retain(|c| c.id != done_id);
                    self.completed_popups.push(CompletedInfo {
                        id: t.id,
                        url: t.url.clone(),
                        file_name: t.file_name.clone(),
                        save_dir: t.save_dir.clone(),
                        category: t.category,
                        size: t.total_size,
                        minimized: false,
                        maximized: false,
                    });
                    popped_complete = true;
                }
            }
        }
        // Browser popup window may have been minimized during the download — bring the
        // "Download complete" dialog to the front like real IDM.
        if popped_complete && !self.main_window_visible {
            ctx.send_viewport_cmd(egui::ViewportCommand::Minimized(false));
            ctx.send_viewport_cmd(egui::ViewportCommand::Focus);
            ctx.send_viewport_cmd(egui::ViewportCommand::RequestUserAttention(
                egui::UserAttentionType::Informational,
            ));
        }

        // Poll browser native-messaging IPC events
        let mut pending_ipc = Vec::new();
        if let Some(rx) = self.ipc_rx.as_mut() {
            while let Ok(ev) = rx.try_recv() {
                pending_ipc.push(ev);
            }
        }
        for ev in pending_ipc {
            match ev {
                IpcEvent::ShowWindow => {
                    self.show_main_window(ctx);
                }
                IpcEvent::Download(req) => {
                    // Only open the standalone Download File Info popup — NEVER pop up the full
                    // IDM Home window (matching real Windows IDM!). The list still updates silently.
                    if self.manager.settings.browser_integration_enabled {
                        self.file_info_dialog.open_from_browser(&self.manager, req);
                        self.set_toast("Captured download from browser");
                    }
                }
            }
        }

        // Poll clipboard monitor
        if !self.file_info_dialog.open && !self.add_url_dialog.open {
            if let Some(url) = self.clipboard.poll(
                self.manager.settings.clipboard_monitor_enabled,
                &self.manager.settings.auto_capture_extensions,
            ) {
                self.file_info_dialog
                    .open_for_url(&self.manager, url, None, None);
            }
        }

        // Poll Scheduler wall-clock events
        if let Some(ev) = self.scheduler.tick() {
            match ev {
                SchedulerEvent::StartQueue => {
                    self.manager.start_queue();
                    self.set_toast("Scheduled queue started");
                }
                SchedulerEvent::StopQueue => {
                    self.manager.pause_all();
                    self.set_toast("Scheduled queue stopped");
                }
            }
        }

        // Support drag-and-drop URLs onto the window
        let dropped = ctx.input(|i| {
            i.raw
                .dropped_files
                .iter()
                .filter_map(|f| f.path.as_ref().map(|p| p.to_string_lossy().to_string()))
                .collect::<Vec<_>>()
        });
        for item in dropped {
            if item.starts_with("http://") || item.starts_with("https://") {
                self.file_info_dialog
                    .open_for_url(&self.manager, item, None, None);
            }
        }

        // Keyboard shortcuts
        if ctx.input(|i| i.modifiers.ctrl && i.key_pressed(egui::Key::N)) {
            let hint = self.clipboard.current_url_hint();
            self.add_url_dialog.show_with_url(hint);
        }
        if !ctx.wants_keyboard_input() {
            if ctx.input(|i| i.modifiers.ctrl && i.key_pressed(egui::Key::A)) {
                let visible = self.filtered_sorted_ids();
                if !visible.is_empty() {
                    self.selected_ids = visible.iter().copied().collect();
                    if self.selected_id.is_none() {
                        self.selected_id = visible.first().copied();
                    }
                }
            }
            if ctx.input(|i| i.key_pressed(egui::Key::Delete)) {
                let targets = self.active_selection();
                self.request_delete_ids(targets);
            }
            if ctx.input(|i| i.key_pressed(egui::Key::Escape)) && !ctx.is_context_menu_open() {
                self.selected_ids.clear();
                self.selected_id = None;
            }
        }

        // Single-window popup-only mode when launched with --background from browser:
        // ZERO black/ghost second window on Wayland!
        let popup_only = !self.main_window_visible;
        if popup_only {
            // Duplicate download prompt takes priority (real IDM shows it right after File Info).
            if self.pending_duplicate.is_some() {
                let (res, mh) = {
                    let prompt = self.pending_duplicate.as_mut().expect("checked above");
                    duplicate_dialog::render_duplicate_dialog(ctx, prompt)
                };
                if let Some(h) = mh {
                    self.ensure_viewport_size(ctx, Vec2::new(DUP_DIALOG_W, h));
                }
                if let Some(r) = res {
                    self.resolve_pending_duplicate(r);
                }
                ctx.request_repaint_after(std::time::Duration::from_millis(250));
                return;
            }
            let mut open_home = false;
            let fi_submit = if self.file_info_dialog.open {
                let (submit, measured_h) =
                    self.file_info_dialog.render(ctx, &self.manager, true);
                if self.file_info_dialog.open_home_requested {
                    self.file_info_dialog.open_home_requested = false;
                    open_home = true;
                }
                if let Some(h) = measured_h {
                    self.ensure_viewport_size(ctx, Vec2::new(536.0, h));
                }
                submit
            } else {
                None
            };
            if let Some(fi) = fi_submit {
                self.handle_file_info_submit(fi);
            } else if !self.file_info_dialog.open {
                // ALWAYS show pending "Download complete" dialog immediately when a download
                // finishes (matching real Windows IDM), even if another download is active!
                if let Some(info) = self.completed_popups.first().cloned() {
                    let target_w = if info.minimized {
                        340.0
                    } else if info.maximized {
                        860.0
                    } else {
                        476.0
                    };
                    let (act_opt, measured_h) = render_complete_dialog(
                        ctx,
                        &info,
                        &mut self.dont_show_complete_draft,
                        true,
                    );
                    if let Some(h) = measured_h {
                        self.ensure_viewport_size(ctx, Vec2::new(target_w, h));
                    }
                    if let Some(act) = act_opt {
                        match act {
                            CompleteAction::OpenFile(path) => {
                                let _ = open::that_detached(path);
                            }
                            CompleteAction::OpenWith(path) => {
                                if open::that_detached(&path).is_err() {
                                    if let Some(parent) = path.parent() {
                                        let _ = open::that_detached(parent);
                                    }
                                }
                            }
                            CompleteAction::OpenFolder(dir) => {
                                let _ = open::that_detached(dir);
                            }
                            CompleteAction::ToggleMinimize(id) => {
                                if let Some(c) =
                                    self.completed_popups.iter_mut().find(|x| x.id == id)
                                {
                                    c.minimized = !c.minimized;
                                    if c.minimized {
                                        c.maximized = false;
                                    }
                                }
                            }
                            CompleteAction::ToggleMaximize(id) => {
                                if let Some(c) =
                                    self.completed_popups.iter_mut().find(|x| x.id == id)
                                {
                                    c.maximized = !c.maximized;
                                    if c.maximized {
                                        c.minimized = false;
                                    }
                                }
                            }
                            CompleteAction::OpenHome => {
                                open_home = true;
                            }
                            CompleteAction::Close(id) => {
                                self.completed_popups.retain(|c| c.id != id);
                            }
                            CompleteAction::DisablePopup(id) => {
                                self.manager.settings.show_complete_dialog = false;
                                self.manager.persist_async();
                                self.dont_show_complete_draft = false;
                                self.completed_popups.retain(|c| c.id != id);
                            }
                        }
                    }
                } else {
                    let active_prog_id = self
                        .manager
                        .tasks
                        .iter()
                        .find(|t| t.show_progress_window && t.status != DownloadStatus::Complete)
                        .map(|t| t.id);

                    if let Some(id) = active_prog_id {
                        let mut prog_actions = Vec::new();
                        let mut measured_h = None;
                        if let Some(task) = self.manager.tasks.iter().find(|t| t.id == id) {
                            let ui_state = self.progress_ui.entry(id).or_default();
                            let minimize_on_close = task.status.is_active();
                            let (acts, mh) = render_progress_window(
                                ctx,
                                task,
                                ui_state,
                                true,
                                minimize_on_close,
                            );
                            prog_actions = acts;
                            measured_h = mh;
                        }
                        if let Some(h) = measured_h {
                            self.ensure_viewport_size(ctx, Vec2::new(536.0, h));
                        }
                        for act in prog_actions {
                            match act {
                                ProgressAction::Pause(id) => self.manager.pause_task(id),
                                ProgressAction::Resume(id) => self.manager.start_task(id),
                                ProgressAction::CancelAndRemove(id) => {
                                    self.manager.pause_task(id);
                                    if let Some(t) =
                                        self.manager.tasks.iter_mut().find(|x| x.id == id)
                                    {
                                        t.show_progress_window = false;
                                    }
                                    self.manager.remove_task(id, false);
                                }
                                ProgressAction::OpenFile(id) => self.open_task_file(id),
                                ProgressAction::OpenFolder(id) => self.open_task_folder(id),
                                ProgressAction::UpdateTaskLimit { id, enabled, kbps } => {
                                    self.manager.update_task_speed_limit(id, enabled, kbps);
                                }
                                ProgressAction::UpdateCompletionAction { id, action } => {
                                    if let Some(t) =
                                        self.manager.tasks.iter_mut().find(|x| x.id == id)
                                    {
                                        t.on_complete = action;
                                    }
                                }
                                ProgressAction::OpenHome => {
                                    open_home = true;
                                }
                                ProgressAction::Close(id) => {
                                    if let Some(t) =
                                        self.manager.tasks.iter_mut().find(|x| x.id == id)
                                    {
                                        t.show_progress_window = false;
                                    }
                                    self.manager.persist_async();
                                }
                            }
                        }
                    } else if !self.manager.has_active() {
                        // User closed/cancelled the last popup with no active downloads — exit cleanly
                        // so no empty black window ever lingers!
                        self.manager.persist_now();
                        ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                    }
                }
            }

            if open_home {
                self.show_main_window(ctx);
            }

            if self.manager.has_active() || self.file_info_dialog.probing {
                ctx.request_repaint_after(std::time::Duration::from_millis(65));
            } else {
                ctx.request_repaint_after(std::time::Duration::from_millis(450));
            }
            return;
        }

        // Main IDM Home chrome
        self.render_title_bar(ctx);
        self.render_menu_bar(ctx);
        self.render_toolbar(ctx);
        self.render_status_bar(ctx);
        self.render_sidebar(ctx);
        self.render_table(ctx);

        // Classic floating dialogs inside IDM Home
        if let Some(submit) = self.add_url_dialog.render(ctx) {
            self.file_info_dialog.open_for_url(
                &self.manager,
                submit.url,
                submit.auth_user,
                submit.auth_password,
            );
        }

        // Standalone desktop-movable File Info OS window (can be dragged anywhere on screen!)
        let mut fi_submit = None;
        if self.file_info_dialog.open {
            let vp_id = egui::ViewportId::from_hash_of("idm_fi_child_vp");
            let init_h = self
                .child_viewport_heights
                .get(&vp_id)
                .copied()
                .unwrap_or(if self.file_info_dialog.is_media_site {
                    386.0
                } else {
                    352.0
                });
            let builder = egui::ViewportBuilder::default()
                .with_title(if self.file_info_dialog.is_media_site {
                    "Download Video / Audio Info"
                } else {
                    "Download File Info"
                })
                .with_app_id("idm-rs-popup")
                .with_decorations(false)
                .with_transparent(!cfg!(windows))
                .with_resizable(true)
                .with_min_inner_size([320.0, 200.0])
                .with_inner_size([536.0, init_h]);
            ctx.show_viewport_immediate(vp_id, builder, |vctx, _class| {
                let (sub, measured_h) = self.file_info_dialog.render(vctx, &self.manager, true);
                fi_submit = sub;
                if self.file_info_dialog.open_home_requested {
                    self.file_info_dialog.open_home_requested = false;
                    ctx.send_viewport_cmd(egui::ViewportCommand::Focus);
                }
                Self::sync_child_viewport_size(
                    &mut self.child_viewport_heights,
                    vctx,
                    vp_id,
                    536.0,
                    measured_h,
                );
                if vctx.input(|i| i.viewport().close_requested()) {
                    self.file_info_dialog.open = false;
                }
            });
            if !self.file_info_dialog.open {
                self.child_viewport_heights.remove(&vp_id);
            }
        }
        if let Some(fi) = fi_submit {
            self.handle_file_info_submit(fi);
        }

        // Standalone "Duplicate download link detected" OS window
        if self.pending_duplicate.is_some() {
            let vp_id = egui::ViewportId::from_hash_of("idm_dup_child_vp");
            let init_h = self
                .child_viewport_heights
                .get(&vp_id)
                .copied()
                .unwrap_or(380.0);
            let builder = egui::ViewportBuilder::default()
                .with_title("Duplicate download link detected")
                .with_app_id("idm-rs-popup")
                .with_decorations(false)
                .with_transparent(!cfg!(windows))
                .with_resizable(true)
                .with_min_inner_size([380.0, 200.0])
                .with_inner_size([DUP_DIALOG_W, init_h]);
            let mut res = None;
            ctx.show_viewport_immediate(vp_id, builder, |vctx, _class| {
                if let Some(prompt) = self.pending_duplicate.as_mut() {
                    let (r, mh) = duplicate_dialog::render_duplicate_dialog(vctx, prompt);
                    res = r;
                    Self::sync_child_viewport_size(
                        &mut self.child_viewport_heights,
                        vctx,
                        vp_id,
                        DUP_DIALOG_W,
                        mh,
                    );
                }
                if vctx.input(|i| i.viewport().close_requested()) {
                    res = Some(DuplicateResult::Cancel);
                }
            });
            if let Some(r) = res {
                self.child_viewport_heights.remove(&vp_id);
                self.resolve_pending_duplicate(r);
            }
        }

        if let Some(new_settings) = self.options_dialog.render(ctx) {
            let lim_on = new_settings.speed_limiter_enabled;
            let lim_kbps = new_settings.speed_limit_kbps;
            self.manager.settings = new_settings;
            self.manager.update_global_speed_limit(lim_on, lim_kbps);
            self.set_toast("Options saved");
        }
        if self.options_dialog.take_open_browser_setup() {
            self.browser_setup_dialog.show();
        }
        if let Some(ev) = self.browser_setup_dialog.render(ctx, &self.manager.rt, &self.manager.settings) {
            match ev {
                BrowserSetupEvent::Dismissed { dont_ask_again } => {
                    self.manager.settings.browser_setup_prompted = true;
                    if dont_ask_again {
                        self.manager.settings.browser_setup_skip_missing = true;
                    }
                    self.manager.persist_async();
                }
                BrowserSetupEvent::Connected(msg) => {
                    self.manager.settings.browser_setup_prompted = true;
                    self.manager.settings.browser_setup_skip_missing = false;
                    self.manager.persist_async();
                    self.set_toast(msg);
                }
            }
        }

        if let Some((enabled, kbps)) = self.speed_limiter_dialog.render(ctx) {
            self.manager.update_global_speed_limit(enabled, kbps);
            self.set_toast(if enabled {
                format!("Speed Limiter enabled ({kbps} KB/sec)")
            } else {
                "Speed Limiter disabled".to_string()
            });
        }

        self.render_delete_confirm(ctx);
        about_dialog::render_about_dialog(ctx, &mut self.show_about);

        if let Some(urls) = self.batch_dialog.render(ctx) {
            let count = urls.len();
            for url in urls {
                let fname = extract_filename_from_url(&url);
                let cat = classify_filename(&fname, None);
                let dir = self.manager.settings.save_dir_for(cat);
                self.manager.add_task(
                    url,
                    fname,
                    dir,
                    cat,
                    "Batch download".to_string(),
                    None,
                    None,
                    None,
                    None,
                    None,
                    None,
                    None,
                    false,
                );
            }
            self.set_toast(format!("Queued {count} batch download(s)"));
        }

        if let Some(items) =
            self.grabber_dialog
                .render(ctx, &self.manager.rt, &self.manager.settings)
        {
            let count = items.len();
            for it in items {
                let dir = self.manager.settings.save_dir_for(it.category);
                self.manager.add_task(
                    it.url,
                    it.file_name,
                    dir,
                    it.category,
                    "Site Grabber".to_string(),
                    None,
                    None,
                    None,
                    None,
                    None,
                    None,
                    None,
                    false,
                );
            }
            self.set_toast(format!("Queued {count} grabbed file(s)"));
        }

        if let Some(s_act) = self
            .scheduler
            .render(ctx, &self.manager.tasks, &self.manager.rt)
        {
            match s_act {
                SchedulerAction::StartNow => {
                    self.manager.start_queue();
                    self.set_toast("Queue started");
                }
                SchedulerAction::StopNow => {
                    self.manager.pause_all();
                    self.set_toast("Queue stopped");
                }
                SchedulerAction::ApplySettings {
                    max_concurrent,
                    retry_attempts,
                    speed_limit_enabled,
                    speed_limit_kbps,
                } => {
                    self.manager.settings.max_concurrent_downloads = max_concurrent;
                    if let Some(r) = retry_attempts {
                        self.manager.settings.retry_attempts = r;
                    }
                    self.manager
                        .update_global_speed_limit(speed_limit_enabled, speed_limit_kbps);
                    self.set_toast("Scheduler settings saved");
                }
                SchedulerAction::StartTask(id) => {
                    self.manager.start_task(id);
                }
            }
        }

        let prop_task = self
            .properties_dialog
            .task_id
            .and_then(|id| self.manager.tasks.iter().find(|t| t.id == id));
        if let Some(save) = self.properties_dialog.render(ctx, prop_task) {
            if let Some(t) = self.manager.tasks.iter_mut().find(|x| x.id == save.id) {
                let old_path = t.final_path();
                let new_path = save.save_dir.join(&save.file_name);
                if t.status == DownloadStatus::Complete && old_path != new_path && old_path.exists()
                {
                    let _ = std::fs::create_dir_all(&save.save_dir);
                    let _ = std::fs::rename(&old_path, &new_path);
                }
                t.file_name = save.file_name;
                t.save_dir = save.save_dir;
                t.category = save.category;
                t.description = save.description;
                t.max_connections = save.max_connections.max(1);
                self.manager.persist_async();
                self.set_toast("Task properties saved");
            }
        }

        // Per-download standalone floating OS progress windows (draggable anywhere on screen!)
        let open_ids: Vec<Uuid> = self
            .manager
            .tasks
            .iter()
            .filter(|t| t.show_progress_window && t.status != DownloadStatus::Complete)
            .map(|t| t.id)
            .collect();

        let mut prog_actions = Vec::new();
        for id in open_ids {
            if let Some(task) = self.manager.tasks.iter().find(|t| t.id == id) {
                let vp_id = egui::ViewportId::from_hash_of(("idm_prog_child_vp", id));
                let ui_state = self.progress_ui.entry(id).or_default();
                let fallback_h = if ui_state.show_details
                    && ui_state.tab == progress_dialog::ProgressTab::DownloadStatus
                {
                    568.0
                } else {
                    352.0
                };
                let init_h = self
                    .child_viewport_heights
                    .get(&vp_id)
                    .copied()
                    .unwrap_or(fallback_h);
                let builder = egui::ViewportBuilder::default()
                    .with_title(&task.file_name)
                    .with_app_id("idm-rs-popup")
                    .with_decorations(false)
                    .with_transparent(!cfg!(windows))
                    .with_resizable(true)
                    .with_min_inner_size([320.0, 200.0])
                    .with_inner_size([536.0, init_h]);
                ctx.show_viewport_immediate(vp_id, builder, |vctx, _class| {
                    let (acts, measured_h) =
                        render_progress_window(vctx, task, ui_state, true, false);
                    prog_actions.extend(acts);
                    Self::sync_child_viewport_size(
                        &mut self.child_viewport_heights,
                        vctx,
                        vp_id,
                        536.0,
                        measured_h,
                    );
                    if vctx.input(|i| i.viewport().close_requested()) {
                        prog_actions.push(ProgressAction::Close(id));
                    }
                });
            }
        }

        for act in prog_actions {
            match act {
                ProgressAction::Pause(id) => self.manager.pause_task(id),
                ProgressAction::Resume(id) => self.manager.start_task(id),
                ProgressAction::CancelAndRemove(id) => {
                    self.manager.pause_task(id);
                    if let Some(t) = self.manager.tasks.iter_mut().find(|x| x.id == id) {
                        t.show_progress_window = false;
                    }
                    self.child_viewport_heights
                        .remove(&egui::ViewportId::from_hash_of(("idm_prog_child_vp", id)));
                    self.confirm_delete_id = Some(id);
                    self.confirm_delete_file = false;
                }
                ProgressAction::OpenFile(id) => self.open_task_file(id),
                ProgressAction::OpenFolder(id) => self.open_task_folder(id),
                ProgressAction::UpdateTaskLimit { id, enabled, kbps } => {
                    self.manager.update_task_speed_limit(id, enabled, kbps);
                    self.set_toast("Per-download speed limit updated");
                }
                ProgressAction::UpdateCompletionAction { id, action } => {
                    if let Some(t) = self.manager.tasks.iter_mut().find(|x| x.id == id) {
                        t.on_complete = action;
                    }
                }
                ProgressAction::OpenHome => {
                    ctx.send_viewport_cmd(egui::ViewportCommand::Focus);
                }
                ProgressAction::Close(id) => {
                    if let Some(t) = self.manager.tasks.iter_mut().find(|x| x.id == id) {
                        t.show_progress_window = false;
                    }
                    self.child_viewport_heights
                        .remove(&egui::ViewportId::from_hash_of(("idm_prog_child_vp", id)));
                    self.manager.persist_async();
                }
            }
        }

        // Classic IDM "Download complete" standalone floating OS windows (draggable anywhere!)
        let mut comp_actions = Vec::new();
        let completed_snapshot = self.completed_popups.clone();
        for info in &completed_snapshot {
            let vp_id = egui::ViewportId::from_hash_of(("idm_comp_child_vp", info.id));
            let (target_w, fallback_h) = if info.minimized {
                (340.0, 44.0)
            } else if info.maximized {
                (860.0, 500.0)
            } else {
                (476.0, 336.0)
            };
            let init_h = self
                .child_viewport_heights
                .get(&vp_id)
                .copied()
                .unwrap_or(fallback_h);
            let builder = egui::ViewportBuilder::default()
                .with_title("Download complete")
                .with_app_id("idm-rs-popup")
                .with_decorations(false)
                .with_transparent(!cfg!(windows))
                .with_resizable(true)
                .with_min_inner_size([320.0, 40.0])
                .with_inner_size([target_w, init_h]);
            ctx.show_viewport_immediate(vp_id, builder, |vctx, _class| {
                let (act_opt, measured_h) = render_complete_dialog(
                    vctx,
                    info,
                    &mut self.dont_show_complete_draft,
                    true,
                );
                if let Some(act) = act_opt {
                    comp_actions.push(act);
                }
                Self::sync_child_viewport_size(
                    &mut self.child_viewport_heights,
                    vctx,
                    vp_id,
                    target_w,
                    measured_h,
                );
                if vctx.input(|i| i.viewport().close_requested()) {
                    comp_actions.push(CompleteAction::Close(info.id));
                }
            });
        }
        for act in comp_actions {
            match act {
                CompleteAction::OpenFile(path) => {
                    let _ = open::that_detached(path);
                }
                CompleteAction::OpenWith(path) => {
                    // Use system default file-association opener (or folder fallback)
                    if open::that_detached(&path).is_err() {
                        if let Some(parent) = path.parent() {
                            let _ = open::that_detached(parent);
                        }
                    }
                }
                CompleteAction::OpenFolder(dir) => {
                    let _ = open::that_detached(dir);
                }
                CompleteAction::ToggleMinimize(id) => {
                    if let Some(c) = self.completed_popups.iter_mut().find(|x| x.id == id) {
                        c.minimized = !c.minimized;
                        if c.minimized {
                            c.maximized = false;
                        }
                    }
                }
                CompleteAction::ToggleMaximize(id) => {
                    if let Some(c) = self.completed_popups.iter_mut().find(|x| x.id == id) {
                        c.maximized = !c.maximized;
                        if c.maximized {
                            c.minimized = false;
                        }
                    }
                }
                CompleteAction::OpenHome => {
                    ctx.send_viewport_cmd(egui::ViewportCommand::Focus);
                }
                CompleteAction::Close(id) => {
                    self.child_viewport_heights
                        .remove(&egui::ViewportId::from_hash_of(("idm_comp_child_vp", id)));
                    self.completed_popups.retain(|c| c.id != id);
                }
                CompleteAction::DisablePopup(id) => {
                    self.manager.settings.show_complete_dialog = false;
                    self.manager.persist_async();
                    self.dont_show_complete_draft = false;
                    self.child_viewport_heights
                        .remove(&egui::ViewportId::from_hash_of(("idm_comp_child_vp", id)));
                    self.completed_popups.retain(|c| c.id != id);
                }
            }
        }

        // Enable edge/corner drag resizing for frameless IDM Home window
        self.render_window_resize_handles(ctx);

        // Smooth, low-CPU repaint pacing across multiple open progress windows
        if self.manager.has_active() || self.file_info_dialog.probing || self.browser_setup_dialog.is_busy() {
            ctx.request_repaint_after(std::time::Duration::from_millis(65));
        } else {
            ctx.request_repaint_after(std::time::Duration::from_millis(1000));
        }
    }

    fn clear_color(&self, _visuals: &egui::Visuals) -> [f32; 4] {
        #[cfg(windows)]
        {
            theme::WINDOW_BG.to_normalized_gamma_f32()
        }
        #[cfg(not(windows))]
        {
            [0.0, 0.0, 0.0, 0.0]
        }
    }

    fn on_exit(&mut self, _gl: Option<&eframe::glow::Context>) {
        self.manager.persist_now();
        cleanup_socket();
    }
}
