use crate::classify::format_bytes;
use crate::icons;
use crate::model::{DownloadStatus, DownloadTask};
use crate::theme;
use chrono::{Datelike, Local, Timelike};
use eframe::egui::{self, Color32, Margin, Rect, RichText, Stroke, Vec2};
use std::time::{Duration, Instant};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum QueueTab {
    Schedule,
    FilesInQueue,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PowerAction {
    ShutDown,
    Suspend,
    Hibernate,
}

impl PowerAction {
    pub fn label(self) -> &'static str {
        match self {
            PowerAction::ShutDown => "Shut down",
            PowerAction::Suspend => "Suspend",
            PowerAction::Hibernate => "Hibernate",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum QueueMode {
    OneTime,
    Periodic,
}

#[derive(Debug, Clone)]
pub struct QueueSchedule {
    pub name: String,
    pub builtin: bool,
    pub mode: QueueMode,
    pub start_on_startup: bool,
    pub start_enabled: bool,
    pub start_hour: u32,
    pub start_minute: u32,
    pub start_second: u32,
    pub repeat_enabled: bool,
    pub repeat_hours: u32,
    pub repeat_minutes: u32,
    /// Sun..=Sat (matches real IDM Scheduler layout)
    pub days: [bool; 7],
    pub stop_enabled: bool,
    pub stop_hour: u32,
    pub stop_minute: u32,
    pub stop_second: u32,
    pub retry_enabled: bool,
    pub retry_count: u32,
    pub open_file_enabled: bool,
    pub open_file_path: String,
    pub exit_when_done: bool,
    pub power_off_enabled: bool,
    pub power_action: PowerAction,
    pub force_terminate: bool,
}

impl QueueSchedule {
    fn new(name: impl Into<String>, builtin: bool, mode: QueueMode) -> Self {
        Self {
            name: name.into(),
            builtin,
            mode,
            start_on_startup: false,
            start_enabled: false,
            start_hour: 23,
            start_minute: 0,
            start_second: 0,
            repeat_enabled: false,
            repeat_hours: 2,
            repeat_minutes: 0,
            days: [true; 7],
            stop_enabled: false,
            stop_hour: 7,
            stop_minute: 30,
            stop_second: 0,
            retry_enabled: false,
            retry_count: 10,
            open_file_enabled: false,
            open_file_path: String::new(),
            exit_when_done: false,
            power_off_enabled: false,
            power_action: PowerAction::ShutDown,
            force_terminate: false,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum SidebarItem {
    Queue(usize),
    DownloadLimits,
}

#[derive(Debug, Clone)]
pub struct SchedulerState {
    pub open: bool,
    pub queues: Vec<QueueSchedule>,
    selected: SidebarItem,
    tab: QueueTab,
    pub max_concurrent: usize,
    pub speed_limit_enabled: bool,
    pub speed_limit_kbps: u64,
    pub adding_queue: bool,
    pub new_queue_name: String,
    show_help: bool,
    last_trigger_minute: Option<(u32, u32)>,
    last_periodic_fire: Instant,
}

impl Default for SchedulerState {
    fn default() -> Self {
        Self {
            open: false,
            queues: vec![
                QueueSchedule::new("Main download queue", true, QueueMode::OneTime),
                QueueSchedule::new("Synchronization queue", true, QueueMode::Periodic),
            ],
            selected: SidebarItem::Queue(0),
            tab: QueueTab::Schedule,
            max_concurrent: 4,
            speed_limit_enabled: false,
            speed_limit_kbps: 2048,
            adding_queue: false,
            new_queue_name: String::new(),
            show_help: false,
            last_trigger_minute: None,
            last_periodic_fire: Instant::now(),
        }
    }
}

pub enum SchedulerEvent {
    StartQueue,
    StopQueue,
}

pub enum SchedulerAction {
    StartNow,
    StopNow,
    ApplySettings {
        max_concurrent: usize,
        retry_attempts: Option<u32>,
        speed_limit_enabled: bool,
        speed_limit_kbps: u64,
    },
    StartTask(uuid::Uuid),
}

impl SchedulerState {
    /// Checks wall clock once per minute (and periodic interval); fires StartQueue / StopQueue.
    pub fn tick(&mut self) -> Option<SchedulerEvent> {
        let now = Local::now();
        // Map Sun=0, Mon=1 .. Sat=6
        let sun_idx = now.weekday().num_days_from_sunday() as usize;
        let cur = (now.hour(), now.minute());

        for q in &self.queues {
            if !q.days.get(sun_idx).copied().unwrap_or(false) {
                continue;
            }
            if q.start_enabled
                && cur == (q.start_hour, q.start_minute)
                && self.last_trigger_minute != Some(cur)
            {
                self.last_trigger_minute = Some(cur);
                self.last_periodic_fire = Instant::now();
                return Some(SchedulerEvent::StartQueue);
            }
            if q.stop_enabled
                && cur == (q.stop_hour, q.stop_minute)
                && self.last_trigger_minute != Some(cur)
            {
                self.last_trigger_minute = Some(cur);
                return Some(SchedulerEvent::StopQueue);
            }
            if q.mode == QueueMode::Periodic && q.repeat_enabled {
                let interval_secs = (q.repeat_hours as u64) * 3600 + (q.repeat_minutes as u64) * 60;
                if interval_secs >= 60
                    && self.last_periodic_fire.elapsed() >= Duration::from_secs(interval_secs)
                {
                    self.last_periodic_fire = Instant::now();
                    return Some(SchedulerEvent::StartQueue);
                }
            }
        }
        None
    }

    pub fn render(
        &mut self,
        ctx: &egui::Context,
        tasks: &[DownloadTask],
        rt: &tokio::runtime::Runtime,
    ) -> Option<SchedulerAction> {
        if !self.open {
            return None;
        }
        let mut keep_open = self.open;
        let mut action = None;

        egui::Window::new("Scheduler")
            .open(&mut keep_open)
            .collapsible(false)
            .resizable(false)
            .anchor(egui::Align2::CENTER_CENTER, Vec2::ZERO)
            .fixed_size(Vec2::new(660.0, 480.0))
            .frame(
                egui::Frame::window(&ctx.style())
                    .fill(theme::WINDOW_BG)
                    .corner_radius(egui::CornerRadius::same(10))
                    .stroke(Stroke::new(1.0_f32, theme::BORDER_DARK))
                    .inner_margin(Margin::same(12)),
            )
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    // Left column: Queues list
                    ui.vertical(|ui| {
                        ui.set_width(188.0);
                        ui.horizontal(|ui| {
                            draw_scheduler_header_icon(ui);
                            ui.add_space(6.0);
                            ui.vertical(|ui| {
                                ui.add_space(8.0);
                                ui.label(RichText::new("Queues").strong().size(12.2));
                            });
                        });
                        ui.add_space(4.0);

                        egui::Frame::new()
                            .fill(theme::PANE_WHITE)
                            .corner_radius(egui::CornerRadius::same(6))
                            .stroke(Stroke::new(1.0_f32, theme::BORDER_DARK))
                            .inner_margin(Margin::same(4))
                            .show(ui, |ui| {
                                ui.set_min_size(Vec2::new(178.0, 326.0));
                                egui::ScrollArea::vertical().show(ui, |ui| {
                                    for i in 0..self.queues.len() {
                                        let is_sel = self.selected == SidebarItem::Queue(i);
                                        let name = self.queues[i].name.clone();
                                        let is_sync = self.queues[i].mode == QueueMode::Periodic;
                                        ui.horizontal(|ui| {
                                            ui.spacing_mut().item_spacing.x = 5.0;
                                            draw_queue_item_icon(ui, is_sync, false);
                                            let txt = RichText::new(&name).size(11.6).color(
                                                if is_sel {
                                                    Color32::WHITE
                                                } else {
                                                    theme::TEXT_DARK
                                                },
                                            );
                                            let resp = ui.add(
                                                egui::Label::new(txt)
                                                    .selectable(false)
                                                    .truncate()
                                                    .sense(egui::Sense::click()),
                                            );
                                            if is_sel {
                                                let bg = resp.rect.expand2(Vec2::new(3.0, 2.0));
                                                ui.painter().rect_filled(bg, 3.0, theme::SELECT_BG);
                                                ui.painter().text(
                                                    resp.rect.left_center(),
                                                    egui::Align2::LEFT_CENTER,
                                                    &name,
                                                    egui::FontId::proportional(11.6),
                                                    Color32::WHITE,
                                                );
                                            }
                                            if resp.clicked() {
                                                self.selected = SidebarItem::Queue(i);
                                            }
                                        });
                                    }

                                    // Download limits entry
                                    let is_lim_sel = self.selected == SidebarItem::DownloadLimits;
                                    ui.horizontal(|ui| {
                                        ui.spacing_mut().item_spacing.x = 5.0;
                                        draw_queue_item_icon(ui, false, true);
                                        let label = "Download limits";
                                        let txt = RichText::new(label).size(11.6).color(
                                            if is_lim_sel {
                                                Color32::WHITE
                                            } else {
                                                theme::TEXT_DARK
                                            },
                                        );
                                        let resp = ui.add(
                                            egui::Label::new(txt)
                                                .selectable(false)
                                                .sense(egui::Sense::click()),
                                        );
                                        if is_lim_sel {
                                            let bg = resp.rect.expand2(Vec2::new(3.0, 2.0));
                                            ui.painter().rect_filled(bg, 3.0, theme::SELECT_BG);
                                            ui.painter().text(
                                                resp.rect.left_center(),
                                                egui::Align2::LEFT_CENTER,
                                                label,
                                                egui::FontId::proportional(11.6),
                                                Color32::WHITE,
                                            );
                                        }
                                        if resp.clicked() {
                                            self.selected = SidebarItem::DownloadLimits;
                                        }
                                    });
                                });
                            });

                        if self.adding_queue {
                            ui.add_space(4.0);
                            ui.horizontal(|ui| {
                                ui.add(
                                    egui::TextEdit::singleline(&mut self.new_queue_name)
                                        .desired_width(116.0)
                                        .hint_text("Queue name..."),
                                );
                                if ui.button("Add").clicked() {
                                    let nm = self.new_queue_name.trim().to_string();
                                    if !nm.is_empty() {
                                        self.queues
                                            .push(QueueSchedule::new(nm, false, QueueMode::OneTime));
                                        self.selected = SidebarItem::Queue(self.queues.len() - 1);
                                    }
                                    self.new_queue_name.clear();
                                    self.adding_queue = false;
                                }
                            });
                        }

                        ui.add_space(6.0);
                        ui.horizontal(|ui| {
                            if ui
                                .add_sized([88.0, 24.0], egui::Button::new("New queue"))
                                .clicked()
                            {
                                self.adding_queue = true;
                                self.new_queue_name.clear();
                            }
                            let can_del = match self.selected {
                                SidebarItem::Queue(idx) => {
                                    self.queues.get(idx).is_some_and(|q| !q.builtin)
                                }
                                SidebarItem::DownloadLimits => false,
                            };
                            if ui
                                .add_enabled(
                                    can_del,
                                    egui::Button::new("Delete").min_size(Vec2::new(82.0, 24.0)),
                                )
                                .clicked()
                            {
                                if let SidebarItem::Queue(idx) = self.selected {
                                    if idx < self.queues.len() && !self.queues[idx].builtin {
                                        self.queues.remove(idx);
                                        self.selected = SidebarItem::Queue(0);
                                    }
                                }
                            }
                        });
                    });

                    ui.add_space(10.0);

                    // Right column: Selected queue settings OR Download limits
                    ui.vertical(|ui| {
                        let right_w = ui.available_width();
                        let header_title = match self.selected {
                            SidebarItem::Queue(idx) => self
                                .queues
                                .get(idx)
                                .map(|q| q.name.clone())
                                .unwrap_or_else(|| "Main download queue".to_string()),
                            SidebarItem::DownloadLimits => "Download limits".to_string(),
                        };
                        ui.vertical_centered(|ui| {
                            ui.label(
                                RichText::new(header_title)
                                    .strong()
                                    .size(12.2)
                                    .color(theme::TEXT_DARK),
                            );
                        });
                        ui.add_space(4.0);

                        match self.selected {
                            SidebarItem::DownloadLimits => {
                                egui::Frame::new()
                                    .fill(theme::PANE_WHITE)
                                    .corner_radius(egui::CornerRadius::same(8))
                                    .stroke(Stroke::new(1.0_f32, theme::BORDER_MID))
                                    .inner_margin(Margin::same(14))
                                    .show(ui, |ui| {
                                        ui.set_min_size(Vec2::new(right_w - 28.0, 344.0));
                                        ui.label(
                                            RichText::new("Global concurrency & bandwidth limits")
                                                .strong()
                                                .size(12.0),
                                        );
                                        ui.add_space(10.0);
                                        ui.horizontal(|ui| {
                                            ui.label("Max. simultaneous downloads:");
                                            ui.add(egui::Slider::new(
                                                &mut self.max_concurrent,
                                                1..=16,
                                            ));
                                        });
                                        ui.add_space(14.0);
                                        ui.separator();
                                        ui.add_space(10.0);
                                        ui.checkbox(
                                            &mut self.speed_limit_enabled,
                                            "Enable global speed limiter",
                                        );
                                        ui.add_space(6.0);
                                        ui.horizontal(|ui| {
                                            ui.label("Maximum download speed:");
                                            ui.add_enabled(
                                                self.speed_limit_enabled,
                                                egui::DragValue::new(&mut self.speed_limit_kbps)
                                                    .range(16..=500_000)
                                                    .suffix(" KB/sec"),
                                            );
                                        });
                                        ui.add_space(12.0);
                                        ui.label(
                                            RichText::new(
                                                "Click Apply below to save these limits immediately.",
                                            )
                                            .size(11.2)
                                            .color(theme::TEXT_MUTED),
                                        );
                                    });
                            }
                            SidebarItem::Queue(idx) => {
                                let tab_idx = match self.tab {
                                    QueueTab::Schedule => 0,
                                    QueueTab::FilesInQueue => 1,
                                };
                                if let Some(new_idx) = theme::classic_tab_strip(
                                    ui,
                                    &["Schedule", "Files in the queue"],
                                    tab_idx,
                                ) {
                                    self.tab = if new_idx == 1 {
                                        QueueTab::FilesInQueue
                                    } else {
                                        QueueTab::Schedule
                                    };
                                }

                                egui::Frame::new()
                                    .fill(theme::PANE_WHITE)
                                    .corner_radius(egui::CornerRadius {
                                        nw: 0,
                                        ne: 8,
                                        sw: 8,
                                        se: 8,
                                    })
                                    .stroke(Stroke::new(1.0_f32, theme::BORDER_MID))
                                    .inner_margin(Margin::same(12))
                                    .show(ui, |ui| {
                                        ui.set_min_size(Vec2::new(right_w - 24.0, 326.0));
                                        ui.spacing_mut().item_spacing.y = 4.0;
                                        match self.tab {
                                            QueueTab::Schedule => {
                                                if let Some(q) = self.queues.get_mut(idx) {
                                                    render_schedule_tab(ui, q, rt);
                                                }
                                            }
                                            QueueTab::FilesInQueue => {
                                                if let Some(act) =
                                                    render_files_in_queue_tab(ui, tasks)
                                                {
                                                    action = Some(act);
                                                }
                                            }
                                        }
                                    });
                            }
                        }

                        ui.add_space(10.0);
                        ui.horizontal(|ui| {
                            if ui
                                .add_sized([76.0, 25.0], egui::Button::new("Start now"))
                                .clicked()
                            {
                                action = Some(SchedulerAction::StartNow);
                            }
                            if ui
                                .add_sized([68.0, 25.0], egui::Button::new("Stop"))
                                .clicked()
                            {
                                action = Some(SchedulerAction::StopNow);
                            }
                            ui.with_layout(
                                egui::Layout::right_to_left(egui::Align::Center),
                                |ui| {
                                    if ui
                                        .add_sized([68.0, 25.0], egui::Button::new("Close"))
                                        .clicked()
                                    {
                                        self.open = false;
                                    }
                                    if ui
                                        .add_sized([68.0, 25.0], egui::Button::new("Apply"))
                                        .clicked()
                                    {
                                        let retry_attempts = match self.selected {
                                            SidebarItem::Queue(i) => self
                                                .queues
                                                .get(i)
                                                .filter(|q| q.retry_enabled)
                                                .map(|q| q.retry_count.max(1)),
                                            SidebarItem::DownloadLimits => None,
                                        };
                                        action = Some(SchedulerAction::ApplySettings {
                                            max_concurrent: self.max_concurrent,
                                            retry_attempts,
                                            speed_limit_enabled: self.speed_limit_enabled,
                                            speed_limit_kbps: self.speed_limit_kbps,
                                        });
                                    }
                                    if ui
                                        .add_sized([68.0, 25.0], egui::Button::new("Help"))
                                        .clicked()
                                    {
                                        self.show_help = !self.show_help;
                                    }
                                },
                            );
                        });
                    });
                });

                if self.show_help {
                    ui.add_space(4.0);
                    ui.colored_label(
                        theme::TEXT_BLUE,
                        "Tip: Enable 'Start download at' or 'Start again every' and click Apply. Active queues run automatically while IDM-RS is open.",
                    );
                }
            });

        if !keep_open {
            self.open = false;
        }
        action
    }
}

fn render_schedule_tab(ui: &mut egui::Ui, q: &mut QueueSchedule, rt: &tokio::runtime::Runtime) {
    // Mode radio row
    ui.horizontal(|ui| {
        ui.radio_value(&mut q.mode, QueueMode::OneTime, "One-time downloading");
        ui.add_space(28.0);
        ui.radio_value(
            &mut q.mode,
            QueueMode::Periodic,
            "Periodic synchronization",
        );
    });
    ui.separator();

    ui.checkbox(&mut q.start_on_startup, "Start download on IDM-RS startup");

    // Start download at HH:MM:SS
    ui.horizontal(|ui| {
        ui.checkbox(&mut q.start_enabled, "Start download at");
        ui.add_space(16.0);
        ui.add_enabled_ui(q.start_enabled, |ui| {
            ui.add(
                egui::DragValue::new(&mut q.start_hour)
                    .range(0..=23)
                    .fixed_decimals(0)
                    .custom_formatter(|n, _| format!("{:02}", n as u32)),
            );
            ui.label(":");
            ui.add(
                egui::DragValue::new(&mut q.start_minute)
                    .range(0..=59)
                    .fixed_decimals(0)
                    .custom_formatter(|n, _| format!("{:02}", n as u32)),
            );
            ui.label(":");
            ui.add(
                egui::DragValue::new(&mut q.start_second)
                    .range(0..=59)
                    .fixed_decimals(0)
                    .custom_formatter(|n, _| format!("{:02}", n as u32)),
            );
        });
    });

    // Start again every H hours M min
    ui.horizontal(|ui| {
        ui.checkbox(&mut q.repeat_enabled, "Start again every");
        ui.add_space(10.0);
        ui.add_enabled_ui(q.repeat_enabled, |ui| {
            ui.add(egui::DragValue::new(&mut q.repeat_hours).range(0..=168));
            ui.label("hours");
            ui.add(egui::DragValue::new(&mut q.repeat_minutes).range(0..=59));
            ui.label("min");
        });
    });

    // Daily checkbox grid (Sun..Sat, 3 columns matching real IDM!)
    ui.horizontal(|ui| {
        ui.add_space(18.0);
        ui.label("Daily");
        ui.add_space(18.0);
        egui::Grid::new("sched_days_grid")
            .num_columns(3)
            .spacing([18.0, 2.0])
            .show(ui, |ui| {
                ui.checkbox(&mut q.days[0], "Sunday");
                ui.checkbox(&mut q.days[3], "Wednesday");
                ui.checkbox(&mut q.days[6], "Saturday");
                ui.end_row();
                ui.checkbox(&mut q.days[1], "Monday");
                ui.checkbox(&mut q.days[4], "Thursday");
                ui.label("");
                ui.end_row();
                ui.checkbox(&mut q.days[2], "Tuesday");
                ui.checkbox(&mut q.days[5], "Friday");
                ui.label("");
                ui.end_row();
            });
    });

    ui.separator();

    // Stop download at HH:MM:SS
    ui.horizontal(|ui| {
        ui.checkbox(&mut q.stop_enabled, "Stop download at");
        ui.add_space(18.0);
        ui.add_enabled_ui(q.stop_enabled, |ui| {
            ui.add(
                egui::DragValue::new(&mut q.stop_hour)
                    .range(0..=23)
                    .fixed_decimals(0)
                    .custom_formatter(|n, _| format!("{:02}", n as u32)),
            );
            ui.label(":");
            ui.add(
                egui::DragValue::new(&mut q.stop_minute)
                    .range(0..=59)
                    .fixed_decimals(0)
                    .custom_formatter(|n, _| format!("{:02}", n as u32)),
            );
            ui.label(":");
            ui.add(
                egui::DragValue::new(&mut q.stop_second)
                    .range(0..=59)
                    .fixed_decimals(0)
                    .custom_formatter(|n, _| format!("{:02}", n as u32)),
            );
        });
    });

    // Number of retries
    ui.horizontal(|ui| {
        ui.checkbox(
            &mut q.retry_enabled,
            "Number of retries for each file if downloading failed:",
        );
        ui.add_enabled(
            q.retry_enabled,
            egui::DragValue::new(&mut q.retry_count).range(1..=100),
        );
    });

    ui.separator();

    // Open file when done
    ui.checkbox(&mut q.open_file_enabled, "Open the following file when done:");
    ui.horizontal(|ui| {
        ui.add_enabled(
            q.open_file_enabled,
            egui::TextEdit::singleline(&mut q.open_file_path).desired_width(356.0),
        );
        if ui
            .add_enabled(q.open_file_enabled, egui::Button::new("..."))
            .clicked()
        {
            let picked = rt.block_on(async { rfd::AsyncFileDialog::new().pick_file().await });
            if let Some(file) = picked {
                q.open_file_path = file.path().to_string_lossy().to_string();
            }
        }
    });

    ui.checkbox(&mut q.exit_when_done, "Exit IDM-RS when done");

    ui.horizontal(|ui| {
        ui.checkbox(&mut q.power_off_enabled, "Turn off computer when done");
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            ui.add_enabled_ui(q.power_off_enabled, |ui| {
                egui::ComboBox::from_id_salt("sched_power_action")
                    .selected_text(q.power_action.label())
                    .width(105.0)
                    .show_ui(ui, |ui| {
                        ui.selectable_value(
                            &mut q.power_action,
                            PowerAction::ShutDown,
                            PowerAction::ShutDown.label(),
                        );
                        ui.selectable_value(
                            &mut q.power_action,
                            PowerAction::Suspend,
                            PowerAction::Suspend.label(),
                        );
                        ui.selectable_value(
                            &mut q.power_action,
                            PowerAction::Hibernate,
                            PowerAction::Hibernate.label(),
                        );
                    });
            });
        });
    });

    ui.horizontal(|ui| {
        ui.add_space(18.0);
        ui.add_enabled(
            q.power_off_enabled,
            egui::Checkbox::new(&mut q.force_terminate, "Force processes to terminate"),
        );
    });
}

fn render_files_in_queue_tab(
    ui: &mut egui::Ui,
    tasks: &[DownloadTask],
) -> Option<SchedulerAction> {
    let mut act = None;
    let queued: Vec<&DownloadTask> = tasks
        .iter()
        .filter(|t| t.status != DownloadStatus::Complete)
        .collect();

    if queued.is_empty() {
        ui.add_space(28.0);
        ui.vertical_centered(|ui| {
            ui.colored_label(
                theme::TEXT_MUTED,
                "No queued or unfinished downloads right now.",
            );
        });
        return None;
    }

    egui::ScrollArea::vertical()
        .max_height(310.0)
        .show(ui, |ui| {
            for t in queued {
                ui.horizontal(|ui| {
                    icons::draw_file_type_icon(ui, &t.file_name, t.category, t.status, 16.0);
                    ui.add(
                        egui::Label::new(RichText::new(&t.file_name).size(11.4))
                            .truncate(),
                    );
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if !t.status.is_active() && ui.small_button("Start").clicked() {
                            act = Some(SchedulerAction::StartTask(t.id));
                        }
                        let sz = t
                            .total_size
                            .map(format_bytes)
                            .unwrap_or_else(|| "Unknown".to_string());
                        ui.colored_label(theme::TEXT_MUTED, RichText::new(sz).size(11.0));
                    });
                });
                ui.separator();
            }
        });
    act
}

fn draw_scheduler_header_icon(ui: &mut egui::Ui) {
    let (r, _) = ui.allocate_exact_size(Vec2::new(34.0, 32.0), egui::Sense::hover());
    let p = ui.painter();
    let o = r.min;
    // Folder back
    let back = Rect::from_min_size(o + Vec2::new(2.0, 8.0), Vec2::new(24.0, 18.0));
    p.rect_filled(back, 2.0, Color32::from_rgb(232, 188, 72));
    p.rect_stroke(back, 2.0, Stroke::new(1.0_f32, Color32::from_rgb(168, 122, 24)), egui::StrokeKind::Inside);
    // Green clock overlay badge
    let c = o + Vec2::new(23.0, 22.0);
    p.circle_filled(c, 8.0, Color32::WHITE);
    p.circle_filled(c, 7.0, Color32::from_rgb(42, 172, 82));
    p.line_segment([c, c + Vec2::new(0.0, -4.0)], Stroke::new(1.4_f32, Color32::WHITE));
    p.line_segment([c, c + Vec2::new(3.2, 1.5)], Stroke::new(1.4_f32, Color32::WHITE));
}

fn draw_queue_item_icon(ui: &mut egui::Ui, is_sync: bool, is_limit: bool) {
    let (r, _) = ui.allocate_exact_size(Vec2::new(16.0, 15.0), egui::Sense::hover());
    let p = ui.painter();
    let o = r.min;
    if is_limit {
        p.circle_filled(r.center(), 5.8, Color32::from_rgb(255, 240, 238));
        p.circle_stroke(r.center(), 5.8, Stroke::new(1.3_f32, Color32::from_rgb(214, 72, 62)));
        p.line_segment([r.center() + Vec2::new(-3.2, -3.2), r.center() + Vec2::new(3.2, 3.2)], Stroke::new(1.4_f32, Color32::from_rgb(214, 72, 62)));
    } else if is_sync {
        let b = Rect::from_min_size(o + Vec2::new(1.0, 3.0), Vec2::new(13.5, 9.5));
        p.rect_filled(b, 1.8, Color32::from_rgb(108, 206, 118));
        p.rect_stroke(b, 1.8, Stroke::new(0.9_f32, Color32::from_rgb(46, 138, 56)), egui::StrokeKind::Inside);
    } else {
        let b = Rect::from_min_size(o + Vec2::new(1.0, 3.0), Vec2::new(13.5, 9.5));
        p.rect_filled(b, 1.8, Color32::from_rgb(248, 214, 108));
        p.rect_stroke(b, 1.8, Stroke::new(0.9_f32, Color32::from_rgb(174, 132, 36)), egui::StrokeKind::Inside);
    }
}
