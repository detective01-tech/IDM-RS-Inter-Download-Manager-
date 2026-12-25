use crate::classify::is_valid_http_url;
use crate::theme;
use eframe::egui::{self, Vec2};

pub struct AddUrlDialog {
    pub open: bool,
    pub url: String,
    pub use_auth: bool,
    pub user: String,
    pub password: String,
    pub error: Option<String>,
    pub focus_requested: bool,
}

impl Default for AddUrlDialog {
    fn default() -> Self {
        Self {
            open: false,
            url: String::new(),
            use_auth: false,
            user: String::new(),
            password: String::new(),
            error: None,
            focus_requested: false,
        }
    }
}

pub struct AddUrlSubmit {
    pub url: String,
    pub auth_user: Option<String>,
    pub auth_password: Option<String>,
}

impl AddUrlDialog {
    pub fn show_with_url(&mut self, prefill: Option<String>) {
        self.open = true;
        self.error = None;
        self.focus_requested = true;
        if let Some(u) = prefill {
            self.url = u;
        }
    }

    pub fn render(&mut self, ctx: &egui::Context) -> Option<AddUrlSubmit> {
        if !self.open {
            return None;
        }
        let mut submit = None;
        let mut keep_open = self.open;

        egui::Window::new("Enter new address to download")
            .open(&mut keep_open)
            .collapsible(false)
            .resizable(false)
            .anchor(egui::Align2::CENTER_CENTER, Vec2::ZERO)
            .fixed_size(Vec2::new(470.0, 165.0))
            .frame(
                egui::Frame::window(&ctx.style())
                    .fill(theme::WINDOW_BG)
                    .inner_margin(egui::Margin::same(12)),
            )
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    ui.label("Address:");
                    let te = egui::TextEdit::singleline(&mut self.url)
                        .desired_width(365.0)
                        .hint_text("https://example.com/file.zip");
                    let resp = ui.add(te);
                    if self.focus_requested {
                        resp.request_focus();
                        self.focus_requested = false;
                    }
                    if resp.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                        submit = self.validate_and_build();
                    }
                });

                ui.add_space(6.0);
                ui.checkbox(&mut self.use_auth, "Use authorization");

                ui.add_enabled_ui(self.use_auth, |ui| {
                    egui::Grid::new("add_url_auth_grid")
                        .num_columns(2)
                        .spacing([12.0, 4.0])
                        .show(ui, |ui| {
                            ui.label("Login:");
                            ui.add(egui::TextEdit::singleline(&mut self.user).desired_width(220.0));
                            ui.end_row();
                            ui.label("Password:");
                            ui.add(
                                egui::TextEdit::singleline(&mut self.password)
                                    .password(true)
                                    .desired_width(220.0),
                            );
                            ui.end_row();
                        });
                });

                if let Some(err) = &self.error {
                    ui.add_space(4.0);
                    ui.colored_label(theme::TEXT_RED, err);
                }

                ui.add_space(10.0);
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui.button("Cancel").clicked() {
                        self.open = false;
                    }
                    if ui.button("OK").clicked() {
                        submit = self.validate_and_build();
                    }
                });
            });

        if !keep_open {
            self.open = false;
        }
        if submit.is_some() {
            self.open = false;
        }
        submit
    }

    fn validate_and_build(&mut self) -> Option<AddUrlSubmit> {
        let trimmed = self.url.trim().to_string();
        if !is_valid_http_url(&trimmed) {
            self.error = Some("Please enter a valid http:// or https:// URL.".to_string());
            return None;
        }
        self.error = None;
        Some(AddUrlSubmit {
            url: trimmed,
            auth_user: self.use_auth.then(|| self.user.clone()).filter(|s| !s.is_empty()),
            auth_password: self.use_auth.then(|| self.password.clone()),
        })
    }
}
