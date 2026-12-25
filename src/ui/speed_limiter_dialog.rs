use crate::theme;
use eframe::egui::{self, Vec2};

pub struct SpeedLimiterDialog {
    pub open: bool,
    pub enabled: bool,
    pub kbps_text: String,
}

impl Default for SpeedLimiterDialog {
    fn default() -> Self {
        Self {
            open: false,
            enabled: false,
            kbps_text: "1024".to_string(),
        }
    }
}

impl SpeedLimiterDialog {
    pub fn show(&mut self, enabled: bool, kbps: u64) {
        self.enabled = enabled;
        self.kbps_text = kbps.to_string();
        self.open = true;
    }

    pub fn render(&mut self, ctx: &egui::Context) -> Option<(bool, u64)> {
        if !self.open {
            return None;
        }
        let mut out = None;
        let mut keep_open = self.open;

        egui::Window::new("Speed Limiter Settings")
            .open(&mut keep_open)
            .collapsible(false)
            .resizable(false)
            .anchor(egui::Align2::CENTER_CENTER, Vec2::ZERO)
            .fixed_size(Vec2::new(340.0, 140.0))
            .frame(
                egui::Frame::window(&ctx.style())
                    .fill(theme::WINDOW_BG)
                    .inner_margin(egui::Margin::same(12)),
            )
            .show(ctx, |ui| {
                ui.checkbox(&mut self.enabled, "Enable Speed Limiter");
                ui.add_space(6.0);
                ui.horizontal(|ui| {
                    ui.label("Maximum download speed:");
                    ui.add_enabled(
                        self.enabled,
                        egui::TextEdit::singleline(&mut self.kbps_text).desired_width(80.0),
                    );
                    ui.label("KB/sec");
                });
                ui.add_space(12.0);
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui.button("Cancel").clicked() {
                        self.open = false;
                    }
                    if ui.button("OK").clicked() {
                        let kbps = self.kbps_text.trim().parse::<u64>().unwrap_or(1024).max(1);
                        out = Some((self.enabled, kbps));
                        self.open = false;
                    }
                });
            });

        if !keep_open {
            self.open = false;
        }
        out
    }
}
