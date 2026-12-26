use crate::checksum::sha256_file;
use crate::classify::format_bytes;
use crate::model::{Category, DownloadStatus, DownloadTask};
use crate::theme;
use eframe::egui::{self, Color32, Margin, Stroke, Vec2};
use std::path::PathBuf;
use std::sync::mpsc;
use uuid::Uuid;

pub struct PropertiesDialog {
    pub open: bool,
    pub task_id: Option<Uuid>,
    pub file_name: String,
    pub save_dir: String,
    pub category: Category,
    pub description: String,
    pub max_connections: usize,
    sha256_value: Option<Result<String, String>>,
    sha256_computing: bool,
    sha256_rx: Option<mpsc::Receiver<Result<String, String>>>,
    expected_sha256: String,
}

impl Default for PropertiesDialog {
    fn default() -> Self {
        Self {
            open: false,
            task_id: None,
            file_name: String::new(),
            save_dir: String::new(),
            category: Category::General,
            description: String::new(),
            max_connections: 8,
            sha256_value: None,
            sha256_computing: false,
            sha256_rx: None,
            expected_sha256: String::new(),
        }
    }
}

pub struct PropertiesSave {
    pub id: Uuid,
    pub file_name: String,
    pub save_dir: PathBuf,
    pub category: Category,
    pub description: String,
    pub max_connections: usize,
}

impl PropertiesDialog {
    pub fn show(&mut self, task: &DownloadTask) {
        self.open = true;
        self.task_id = Some(task.id);
        self.file_name = task.file_name.clone();
        self.save_dir = task.save_dir.to_string_lossy().to_string();
        self.category = task.category;
        self.description = task.description.clone();
        self.max_connections = task.max_connections.max(1);
        self.sha256_value = None;
        self.sha256_computing = false;
        self.sha256_rx = None;
        self.expected_sha256.clear();
    }

    pub fn render(&mut self, ctx: &egui::Context, task: Option<&DownloadTask>) -> Option<PropertiesSave> {
        if let Some(rx) = self.sha256_rx.as_ref() {
            if let Ok(res) = rx.try_recv() {
                self.sha256_value = Some(res);
                self.sha256_computing = false;
                self.sha256_rx = None;
            }
        }
        if !self.open {
            return None;
        }
        let Some(t) = task else {
            self.open = false;
            return None;
        };

        let mut keep_open = self.open;
        let mut save = None;
        let is_complete = t.status == DownloadStatus::Complete;

        egui::Window::new("File Properties / Move & Rename")
            .open(&mut keep_open)
            .collapsible(false)
            .resizable(false)
            .anchor(egui::Align2::CENTER_CENTER, Vec2::ZERO)
            .fixed_size(Vec2::new(500.0, if is_complete { 350.0 } else { 290.0 }))
            .frame(
                egui::Frame::window(&ctx.style())
                    .fill(theme::WINDOW_BG)
                    .inner_margin(Margin::same(14)),
            )
            .show(ctx, |ui| {
                egui::Frame::new()
                    .fill(theme::PANE_WHITE)
                    .corner_radius(egui::CornerRadius::same(8))
                    .stroke(Stroke::new(1.0_f32, theme::BORDER_MID))
                    .inner_margin(Margin::same(12))
                    .show(ui, |ui| {
                        egui::Grid::new("props_grid")
                            .num_columns(2)
                            .spacing([12.0, 6.0])
                            .show(ui, |ui| {
                                ui.label("URL:");
                                ui.add(
                                    egui::Label::new(egui::RichText::new(&t.url).size(11.2))
                                        .truncate(),
                                );
                                ui.end_row();

                                ui.label("Size:");
                                ui.label(
                                    t.total_size
                                        .map(format_bytes)
                                        .unwrap_or_else(|| "Unknown".to_string()),
                                );
                                ui.end_row();

                                ui.label("File name:");
                                ui.add(
                                    egui::TextEdit::singleline(&mut self.file_name)
                                        .desired_width(340.0),
                                );
                                ui.end_row();

                                ui.label("Save to:");
                                ui.add(
                                    egui::TextEdit::singleline(&mut self.save_dir)
                                        .desired_width(340.0),
                                );
                                ui.end_row();

                                ui.label("Category:");
                                egui::ComboBox::from_id_salt("props_cat")
                                    .selected_text(self.category.label())
                                    .show_ui(ui, |ui| {
                                        for c in Category::ALL {
                                            ui.selectable_value(&mut self.category, c, c.label());
                                        }
                                    });
                                ui.end_row();

                                ui.label("Description:");
                                ui.add(
                                    egui::TextEdit::singleline(&mut self.description)
                                        .desired_width(340.0),
                                );
                                ui.end_row();

                                ui.label("Max connections:");
                                ui.add(egui::Slider::new(&mut self.max_connections, 1..=32));
                                ui.end_row();

                                if is_complete {
                                    ui.label("SHA-256:");
                                    ui.horizontal(|ui| {
                                        if self.sha256_computing {
                                            ui.spinner();
                                            ui.label("Computing SHA-256...");
                                        } else {
                                            match &self.sha256_value {
                                                Some(Ok(hash)) => {
                                                    let mut readonly = hash.clone();
                                                    ui.add(
                                                        egui::TextEdit::singleline(&mut readonly)
                                                            .desired_width(275.0)
                                                            .font(egui::FontId::monospace(10.2)),
                                                    );
                                                    if ui.small_button("Copy").clicked() {
                                                        ctx.copy_text(hash.clone());
                                                    }
                                                }
                                                Some(Err(err)) => {
                                                    ui.colored_label(theme::TEXT_RED, err);
                                                }
                                                None => {
                                                    if ui.small_button("Compute SHA-256").clicked() {
                                                        let path = t.final_path();
                                                        let (tx, rx) = mpsc::channel();
                                                        self.sha256_computing = true;
                                                        self.sha256_rx = Some(rx);
                                                        std::thread::spawn(move || {
                                                            let _ = tx.send(sha256_file(&path));
                                                        });
                                                    }
                                                }
                                            }
                                        }
                                    });
                                    ui.end_row();

                                    if let Some(Ok(hash)) = &self.sha256_value {
                                        ui.label("Verify hash:");
                                        ui.horizontal(|ui| {
                                            ui.add(
                                                egui::TextEdit::singleline(&mut self.expected_sha256)
                                                    .desired_width(250.0)
                                                    .hint_text("Paste expected SHA-256 to verify")
                                                    .font(egui::FontId::monospace(10.2)),
                                            );
                                            let exp = self.expected_sha256.trim().to_ascii_lowercase();
                                            if !exp.is_empty() {
                                                if exp == *hash {
                                                    ui.colored_label(theme::TEXT_GREEN, "Match ✓");
                                                } else {
                                                    ui.colored_label(
                                                        Color32::from_rgb(195, 35, 35),
                                                        "Mismatch ✗",
                                                    );
                                                }
                                            }
                                        });
                                        ui.end_row();
                                    }
                                }
                            });
                    });

                ui.add_space(10.0);
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui.button("Cancel").clicked() {
                        self.open = false;
                    }
                    if ui.button("Save").clicked() {
                        save = Some(PropertiesSave {
                            id: t.id,
                            file_name: self.file_name.trim().to_string(),
                            save_dir: PathBuf::from(self.save_dir.trim()),
                            category: self.category,
                            description: self.description.trim().to_string(),
                            max_connections: self.max_connections,
                        });
                        self.open = false;
                    }
                });
            });

        if !keep_open {
            self.open = false;
        }
        save
    }
}
