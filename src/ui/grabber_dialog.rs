use crate::classify::{classify_filename, extract_filename_from_url, is_valid_http_url};
use crate::engine::build_client;
use crate::model::{AppSettings, Category};
use crate::theme;
use eframe::egui::{self, Margin, RichText, Stroke, Vec2};
use std::collections::HashSet;
use tokio::sync::mpsc;
use url::Url;

#[derive(Debug, Clone)]
pub struct GrabbedItem {
    pub url: String,
    pub file_name: String,
    pub category: Category,
    pub selected: bool,
}

pub struct GrabberDialog {
    pub open: bool,
    pub page_url: String,
    pub crawling: bool,
    pub error: Option<String>,
    pub items: Vec<GrabbedItem>,
    pub filter_video: bool,
    pub filter_audio: bool,
    pub filter_archives: bool,
    pub filter_docs: bool,
    pub filter_programs: bool,
    rx: Option<mpsc::UnboundedReceiver<Result<Vec<GrabbedItem>, String>>>,
}

impl Default for GrabberDialog {
    fn default() -> Self {
        Self {
            open: false,
            page_url: String::new(),
            crawling: false,
            error: None,
            items: Vec::new(),
            filter_video: true,
            filter_audio: true,
            filter_archives: true,
            filter_docs: true,
            filter_programs: true,
            rx: None,
        }
    }
}

impl GrabberDialog {
    pub fn show(&mut self) {
        self.open = true;
    }

    pub fn render(
        &mut self,
        ctx: &egui::Context,
        rt: &tokio::runtime::Runtime,
        settings: &AppSettings,
    ) -> Option<Vec<GrabbedItem>> {
        if !self.open {
            return None;
        }
        if let Some(rx) = self.rx.as_mut() {
            if let Ok(res) = rx.try_recv() {
                self.crawling = false;
                self.rx = None;
                match res {
                    Ok(list) => {
                        self.items = list;
                        self.error = None;
                    }
                    Err(e) => {
                        self.error = Some(e);
                    }
                }
            }
        }

        let mut keep_open = self.open;
        let mut download_batch = None;

        egui::Window::new("Site Grabber")
            .open(&mut keep_open)
            .collapsible(false)
            .resizable(true)
            .default_size(Vec2::new(620.0, 420.0))
            .anchor(egui::Align2::CENTER_CENTER, Vec2::ZERO)
            .frame(
                egui::Frame::window(&ctx.style())
                    .fill(theme::WINDOW_BG)
                    .inner_margin(Margin::same(12)),
            )
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    ui.label("Web page URL:");
                    ui.add(
                        egui::TextEdit::singleline(&mut self.page_url)
                            .desired_width(390.0)
                            .hint_text("https://example.com/downloads"),
                    );
                    if ui
                        .add_enabled(!self.crawling, egui::Button::new("Scan Links"))
                        .clicked()
                    {
                        let raw = self.page_url.trim().to_string();
                        if !is_valid_http_url(&raw) {
                            self.error = Some("Enter a valid http:// or https:// URL.".to_string());
                        } else {
                            self.error = None;
                            self.crawling = true;
                            let (tx, rx) = mpsc::unbounded_channel();
                            self.rx = Some(rx);
                            let s = settings.clone();
                            rt.spawn(async move {
                                let _ = tx.send(crawl_page_links(&raw, &s).await);
                            });
                        }
                    }
                });

                ui.add_space(4.0);
                ui.horizontal(|ui| {
                    ui.label("Filter:");
                    ui.checkbox(&mut self.filter_video, "Video");
                    ui.checkbox(&mut self.filter_audio, "Audio");
                    ui.checkbox(&mut self.filter_archives, "Archives");
                    ui.checkbox(&mut self.filter_docs, "Docs");
                    ui.checkbox(&mut self.filter_programs, "Programs");
                });

                if self.crawling {
                    ui.horizontal(|ui| {
                        ui.spinner();
                        ui.colored_label(theme::TEXT_BLUE, "Scanning page for downloadable links...");
                    });
                }
                if let Some(err) = &self.error {
                    ui.colored_label(theme::TEXT_RED, err);
                }

                ui.add_space(4.0);
                egui::Frame::new()
                    .fill(theme::PANE_WHITE)
                    .corner_radius(egui::CornerRadius::same(8))
                    .stroke(Stroke::new(1.0_f32, theme::BORDER_MID))
                    .inner_margin(Margin::same(6))
                    .show(ui, |ui| {
                        ui.set_min_width(ui.available_width());
                        ui.set_min_height(220.0);
                        egui::ScrollArea::vertical()
                            .max_height(240.0)
                            .show(ui, |ui| {
                                let mut shown = 0usize;
                                for item in &mut self.items {
                                    let visible = match item.category {
                                        Category::Video => self.filter_video,
                                        Category::Music => self.filter_audio,
                                        Category::Compressed => self.filter_archives,
                                        Category::Documents => self.filter_docs,
                                        Category::Programs => self.filter_programs,
                                        Category::General => false,
                                    };
                                    if !visible {
                                        continue;
                                    }
                                    shown += 1;
                                    ui.horizontal(|ui| {
                                        ui.checkbox(&mut item.selected, "");
                                        ui.label(
                                            RichText::new(item.category.label())
                                                .size(11.0)
                                                .color(theme::TEXT_BLUE),
                                        );
                                        ui.add(
                                            egui::Label::new(
                                                RichText::new(&item.file_name).strong(),
                                            )
                                            .truncate(),
                                        );
                                    });
                                }
                                if shown == 0 && !self.crawling {
                                    ui.colored_label(
                                        theme::TEXT_MUTED,
                                        "No matching downloadable files found yet.",
                                    );
                                }
                            });
                    });

                ui.add_space(8.0);
                ui.horizontal(|ui| {
                    if ui.button("Select All").clicked() {
                        for it in &mut self.items {
                            it.selected = true;
                        }
                    }
                    if ui.button("Select None").clicked() {
                        for it in &mut self.items {
                            it.selected = false;
                        }
                    }
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ui.button("Close").clicked() {
                            self.open = false;
                        }
                        if ui.button("Download Selected").clicked() {
                            let chosen: Vec<GrabbedItem> =
                                self.items.iter().filter(|i| i.selected).cloned().collect();
                            if !chosen.is_empty() {
                                download_batch = Some(chosen);
                                self.open = false;
                            }
                        }
                    });
                });
            });

        if !keep_open {
            self.open = false;
        }
        download_batch
    }
}

async fn crawl_page_links(
    page_url: &str,
    settings: &AppSettings,
) -> Result<Vec<GrabbedItem>, String> {
    let client = build_client(settings)?;
    let resp = client
        .get(page_url)
        .send()
        .await
        .map_err(|e| format!("Failed to fetch page: {e}"))?;
    let base = resp.url().clone();
    let html = resp
        .text()
        .await
        .map_err(|e| format!("Failed to read page: {e}"))?;

    Ok(extract_links_from_html(&base, &html))
}

pub fn extract_links_from_html(base: &Url, html: &str) -> Vec<GrabbedItem> {
    let mut seen = HashSet::new();
    let mut results = Vec::new();
    for attr in ["href=\"", "href='", "src=\"", "src='"] {
        let quote = attr.chars().last().unwrap_or('"');
        let mut cursor = html;
        while let Some(pos) = cursor.find(attr) {
            let after = &cursor[pos + attr.len()..];
            let Some(end) = after.find(quote) else {
                break;
            };
            let raw_link = after[..end].trim();
            cursor = &after[end + 1..];

            if raw_link.is_empty()
                || raw_link.starts_with('#')
                || raw_link.starts_with("javascript:")
                || raw_link.starts_with("data:")
            {
                continue;
            }
            if let Ok(resolved) = base.join(raw_link) {
                let s = resolved.to_string();
                if !matches!(resolved.scheme(), "http" | "https") || !seen.insert(s.clone()) {
                    continue;
                }
                let fname = extract_filename_from_url(&s);
                let cat = classify_filename(&fname, None);
                if cat != Category::General {
                    results.push(GrabbedItem {
                        url: s,
                        file_name: fname,
                        category: cat,
                        selected: true,
                    });
                }
            }
        }
    }
    results
}
