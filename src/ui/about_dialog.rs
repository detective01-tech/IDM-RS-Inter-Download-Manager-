use crate::theme;
use eframe::egui::{self, Vec2};

pub fn render_about_dialog(ctx: &egui::Context, open: &mut bool) {
    if !*open {
        return;
    }
    let mut keep_open = *open;
    egui::Window::new("About IDM-RS")
        .open(&mut keep_open)
        .collapsible(false)
        .resizable(false)
        .anchor(egui::Align2::CENTER_CENTER, Vec2::ZERO)
        .fixed_size(Vec2::new(380.0, 175.0))
        .frame(
            egui::Frame::window(&ctx.style())
                .fill(theme::WINDOW_BG)
                .inner_margin(egui::Margin::same(14)),
        )
        .show(ctx, |ui| {
            ui.strong("Internet Download Manager (IDM-RS)");
            ui.label(concat!("Version ", env!("CARGO_PKG_VERSION")));
            ui.add_space(6.0);
            ui.label("A pure-Rust modern classic IDM desktop experience for Linux & Windows:");
            ui.label("• Dynamic multi-connection HTTP/HTTPS segmentation");
            ui.label("• Atomic pause/resume, Queue Scheduler & Site Grabber");
            ui.label("• Batch pattern downloads, Task Properties & duplicate detection");
            ui.label("• Browser extension (Chrome/Brave/Edge/Firefox) + Native Messaging");
            ui.label("• YouTube & streaming Video/Audio downloads (4K/2K/1080p/MP3/M4A)");
            ui.add_space(10.0);
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if ui.button("OK").clicked() {
                    *open = false;
                }
            });
        });
    if !keep_open {
        *open = false;
    }
}
