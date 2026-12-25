use crate::theme;
use eframe::egui::{self, Margin, RichText, Stroke, Vec2};

pub struct BatchDialog {
    pub open: bool,
    pub pattern: String,
    pub error: Option<String>,
}

impl Default for BatchDialog {
    fn default() -> Self {
        Self {
            open: false,
            pattern: String::new(),
            error: None,
        }
    }
}

/// Expands a single `[01-10]` numeric range or `[a-f]` letter range in a URL pattern.
pub fn expand_batch_pattern(pattern: &str) -> Result<Vec<String>, String> {
    let trimmed = pattern.trim();
    if !trimmed.starts_with("http://") && !trimmed.starts_with("https://") {
        return Err("Pattern must start with http:// or https://".to_string());
    }
    let Some(open) = trimmed.find('[') else {
        return Ok(vec![trimmed.to_string()]);
    };
    let Some(close_rel) = trimmed[open + 1..].find(']') else {
        return Err("Missing closing ']' in pattern.".to_string());
    };
    let close = open + 1 + close_rel;
    let prefix = &trimmed[..open];
    let range_spec = &trimmed[open + 1..close];
    let suffix = &trimmed[close + 1..];

    let Some((start_s, end_s)) = range_spec.split_once('-') else {
        return Err("Use range syntax like [01-10] or [a-f].".to_string());
    };

    if let (Ok(start), Ok(end)) = (start_s.parse::<u32>(), end_s.parse::<u32>()) {
        if start > end {
            return Err("Range start must be <= range end.".to_string());
        }
        if end - start > 500 {
            return Err("Batch range is limited to 500 items at once.".to_string());
        }
        let width = start_s.len();
        return Ok((start..=end)
            .map(|n| format!("{prefix}{n:0width$}{suffix}"))
            .collect());
    }

    if start_s.len() == 1 && end_s.len() == 1 {
        let sc = start_s.chars().next().unwrap();
        let ec = end_s.chars().next().unwrap();
        if sc.is_ascii_alphabetic() && ec.is_ascii_alphabetic() && sc <= ec {
            return Ok((sc..=ec).map(|c| format!("{prefix}{c}{suffix}")).collect());
        }
    }

    Err("Invalid range — use [01-10] or [a-f].".to_string())
}

impl BatchDialog {
    pub fn show(&mut self) {
        self.open = true;
        self.error = None;
    }

    pub fn render(&mut self, ctx: &egui::Context) -> Option<Vec<String>> {
        if !self.open {
            return None;
        }
        let mut keep_open = self.open;
        let mut submitted = None;

        egui::Window::new("Add batch download")
            .open(&mut keep_open)
            .collapsible(false)
            .resizable(false)
            .anchor(egui::Align2::CENTER_CENTER, Vec2::ZERO)
            .fixed_size(Vec2::new(500.0, 225.0))
            .frame(
                egui::Frame::window(&ctx.style())
                    .fill(theme::WINDOW_BG)
                    .inner_margin(Margin::same(14)),
            )
            .show(ctx, |ui| {
                ui.label("Address pattern (use [01-10] or [a-f] wildcard):");
                ui.add(
                    egui::TextEdit::singleline(&mut self.pattern)
                        .desired_width(f32::INFINITY)
                        .hint_text("https://example.com/images/photo_[01-12].jpg"),
                );
                ui.add_space(6.0);

                let preview = expand_batch_pattern(&self.pattern);
                egui::Frame::new()
                    .fill(theme::PANE_WHITE)
                    .corner_radius(egui::CornerRadius::same(6))
                    .stroke(Stroke::new(1.0_f32, theme::BORDER_MID))
                    .inner_margin(Margin::same(8))
                    .show(ui, |ui| {
                        ui.set_min_width(ui.available_width());
                        ui.set_min_height(70.0);
                        match &preview {
                            Ok(list) if !self.pattern.trim().is_empty() => {
                                ui.label(
                                    RichText::new(format!("Will queue {} file(s):", list.len()))
                                        .strong()
                                        .color(theme::TEXT_GREEN),
                                );
                                if let Some(first) = list.first() {
                                    ui.label(RichText::new(format!("First: {first}")).size(11.0));
                                }
                                if list.len() > 1 {
                                    if let Some(last) = list.last() {
                                        ui.label(
                                            RichText::new(format!("Last:  {last}")).size(11.0),
                                        );
                                    }
                                }
                            }
                            _ => {
                                ui.colored_label(
                                    theme::TEXT_MUTED,
                                    "Enter a URL pattern above to preview generated downloads.",
                                );
                            }
                        }
                    });

                if let Some(err) = &self.error {
                    ui.colored_label(theme::TEXT_RED, err);
                }

                ui.add_space(10.0);
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui.button("Cancel").clicked() {
                        self.open = false;
                    }
                    if ui.button("Queue All").clicked() {
                        match preview {
                            Ok(list) => {
                                submitted = Some(list);
                                self.open = false;
                            }
                            Err(e) => self.error = Some(e),
                        }
                    }
                });
            });

        if !keep_open {
            self.open = false;
        }
        submitted
    }
}
