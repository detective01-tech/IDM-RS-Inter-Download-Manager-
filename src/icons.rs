use crate::model::{Category, DownloadStatus};
use crate::theme;
use eframe::egui::{self, Color32, Painter, Pos2, Rect, Stroke, Vec2};
use std::path::Path;

#[derive(Clone, Copy, Debug)]
pub enum ToolbarIcon {
    AddUrl,
    Resume,
    Stop,
    StopAll,
    Delete,
    DeleteCompleted,
    Options,
    Scheduler,
    StartQueue,
    StopQueue,
    Grabber,
    SpeedLimiter,
    TellFriend,
}

#[derive(Clone, Copy, Debug)]
pub enum TreeIcon {
    AllDownloads,
    Compressed,
    Documents,
    Music,
    Programs,
    Video,
    Unfinished,
    Finished,
    Grabber,
    Queues,
}

#[derive(Clone, Copy, Debug)]
pub enum WindowBtn {
    Minimize,
    Maximize(bool),
    Close,
}

/// Crisp modern IDM-RS globe + green arrow app logo for the custom title bar.
pub fn draw_app_logo(ui: &mut egui::Ui, size: f32) {
    let _ = draw_app_logo_inner(ui, size, egui::Sense::hover());
}

/// Clickable IDM-RS globe + green arrow app logo (used on popups to open IDM Home).
pub fn draw_app_logo_button(ui: &mut egui::Ui, size: f32) -> egui::Response {
    draw_app_logo_inner(ui, size, egui::Sense::click())
        .on_hover_cursor(egui::CursorIcon::PointingHand)
}

pub const APP_LOGO_SIZE: usize = 64;
pub const APP_LOGO_RGBA: &[u8] = include_bytes!("../assets/idm-rs-64.rgba");
const VIDEO_FOLDER_SIZE: usize = 64;
const VIDEO_FOLDER_RGBA: &[u8] = include_bytes!("../assets/video-folder-64.rgba");
const VIDEO_FILE_SIZE: usize = 64;
const VIDEO_FILE_RGBA: &[u8] = include_bytes!("../assets/video-file-64.rgba");
const QUEUE_ICON_SIZE: usize = 64;
const QUEUE_ICON_RGBA: &[u8] = include_bytes!("../assets/queue-icon-64.rgba");

fn cached_rgba_texture(
    ctx: &egui::Context,
    id_key: &'static str,
    size: usize,
    rgba: &[u8],
) -> egui::TextureHandle {
    let key = egui::Id::new(id_key);
    if let Some(tex) = ctx.data(|d| d.get_temp::<egui::TextureHandle>(key)) {
        return tex;
    }
    let img = egui::ColorImage::from_rgba_unmultiplied([size, size], rgba);
    let tex = ctx.load_texture(id_key, img, egui::TextureOptions::LINEAR);
    ctx.data_mut(|d| d.insert_temp(key, tex.clone()));
    tex
}

fn app_logo_texture(ctx: &egui::Context) -> egui::TextureHandle {
    cached_rgba_texture(ctx, "idmrs_exact_app_logo_tex", APP_LOGO_SIZE, APP_LOGO_RGBA)
}

fn video_folder_texture(ctx: &egui::Context) -> egui::TextureHandle {
    cached_rgba_texture(
        ctx,
        "idmrs_exact_video_folder_tex",
        VIDEO_FOLDER_SIZE,
        VIDEO_FOLDER_RGBA,
    )
}

fn video_file_texture(ctx: &egui::Context) -> egui::TextureHandle {
    cached_rgba_texture(
        ctx,
        "idmrs_exact_video_file_tex",
        VIDEO_FILE_SIZE,
        VIDEO_FILE_RGBA,
    )
}

fn queue_icon_texture(ctx: &egui::Context) -> egui::TextureHandle {
    cached_rgba_texture(
        ctx,
        "idmrs_exact_queue_icon_tex",
        QUEUE_ICON_SIZE,
        QUEUE_ICON_RGBA,
    )
}

fn draw_app_logo_inner(ui: &mut egui::Ui, size: f32, sense: egui::Sense) -> egui::Response {
    let (rect, resp) = ui.allocate_exact_size(Vec2::splat(size), sense);
    let tex = app_logo_texture(ui.ctx());
    let uv = Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0));
    ui.painter().image(tex.id(), rect, uv, Color32::WHITE);
    resp
}

/// Modern rounded window control buttons (Minimize / Maximize / Close) matching modern Fluent/macOS-clean style.
pub fn window_control_button(ui: &mut egui::Ui, kind: WindowBtn) -> egui::Response {
    let size = Vec2::new(34.0, 26.0);
    let (rect, resp) = ui.allocate_exact_size(size, egui::Sense::click());
    let p = ui.painter();
    let is_close = matches!(kind, WindowBtn::Close);

    if resp.hovered() || resp.is_pointer_button_down_on() {
        let bg = if is_close {
            if resp.is_pointer_button_down_on() {
                Color32::from_rgb(196, 34, 42)
            } else {
                Color32::from_rgb(232, 60, 68)
            }
        } else if resp.is_pointer_button_down_on() {
            Color32::from_rgb(198, 210, 226)
        } else {
            Color32::from_rgb(214, 224, 238)
        };
        p.rect_filled(rect.shrink(1.5), 6.0, bg);
    }

    let fg = if is_close && (resp.hovered() || resp.is_pointer_button_down_on()) {
        Color32::WHITE
    } else {
        Color32::from_rgb(52, 62, 78)
    };
    let st = Stroke::new(1.4_f32, fg);
    let c = rect.center();

    match kind {
        WindowBtn::Minimize => {
            p.line_segment([c + Vec2::new(-5.0, 1.0), c + Vec2::new(5.0, 1.0)], st);
        }
        WindowBtn::Maximize(is_max) => {
            if is_max {
                let back = Rect::from_center_size(c + Vec2::new(1.5, -1.5), Vec2::splat(7.5));
                p.rect_stroke(back, 1.5, st, egui::StrokeKind::Inside);
                let front = Rect::from_center_size(c + Vec2::new(-1.5, 1.5), Vec2::splat(7.5));
                p.rect_filled(front, 1.5, theme::TITLEBAR_BG);
                p.rect_stroke(front, 1.5, st, egui::StrokeKind::Inside);
            } else {
                let sq = Rect::from_center_size(c, Vec2::splat(9.0));
                p.rect_stroke(sq, 2.0, st, egui::StrokeKind::Inside);
            }
        }
        WindowBtn::Close => {
            p.line_segment([c + Vec2::new(-4.5, -4.5), c + Vec2::new(4.5, 4.5)], st);
            p.line_segment([c + Vec2::new(4.5, -4.5), c + Vec2::new(-4.5, 4.5)], st);
        }
    }

    resp
}

/// Modern colorful Fluent-inspired toolbar button with soft rounded squircle icon badge.
pub fn toolbar_button(
    ui: &mut egui::Ui,
    icon: ToolbarIcon,
    label: &str,
    enabled: bool,
    active_tint: bool,
    dropdown_arrow: bool,
) -> egui::Response {
    let min_w = (label.len() as f32 * 6.1 + if dropdown_arrow { 24.0 } else { 18.0 }).clamp(60.0, 92.0);
    let size = Vec2::new(min_w, 64.0);
    let (rect, response) = ui.allocate_exact_size(size, egui::Sense::click());

    if ui.is_rect_visible(rect) {
        let p = ui.painter();
        if enabled && active_tint {
            p.rect_filled(rect.shrink(2.0), 8.0, Color32::from_rgb(220, 236, 255));
            p.rect_stroke(
                rect.shrink(2.0),
                8.0,
                Stroke::new(1.0_f32, theme::SELECT_BG),
                egui::StrokeKind::Inside,
            );
        } else if enabled && response.is_pointer_button_down_on() {
            p.rect_filled(rect.shrink(2.0), 8.0, Color32::from_rgb(212, 228, 248));
        } else if enabled && response.hovered() {
            p.rect_filled(rect.shrink(2.0), 8.0, Color32::from_rgb(235, 243, 253));
            p.rect_stroke(
                rect.shrink(2.0),
                8.0,
                Stroke::new(1.0_f32, Color32::from_rgb(186, 212, 242)),
                egui::StrokeKind::Inside,
            );
        }

        let badge_center = Pos2::new(
            rect.center().x - if dropdown_arrow { 4.0 } else { 0.0 },
            rect.top() + 23.0,
        );
        draw_modern_toolbar_icon(p, badge_center, icon, enabled);

        if dropdown_arrow {
            let ax = rect.right() - 8.0;
            let ay = rect.top() + 24.0;
            let tri = vec![
                Pos2::new(ax - 3.0, ay - 1.5),
                Pos2::new(ax + 3.0, ay - 1.5),
                Pos2::new(ax, ay + 2.5),
            ];
            let col = if enabled {
                Color32::from_rgb(76, 88, 108)
            } else {
                Color32::from_rgb(180, 186, 198)
            };
            p.add(egui::Shape::convex_polygon(tri, col, Stroke::NONE));
        }

        let text_color = if enabled {
            theme::TEXT_DARK
        } else {
            Color32::from_rgb(158, 166, 180)
        };
        p.text(
            Pos2::new(rect.center().x, rect.bottom() - 11.0),
            egui::Align2::CENTER_CENTER,
            label,
            egui::FontId::proportional(11.0),
            text_color,
        );
    }

    if enabled {
        response
    } else {
        response.on_disabled_hover_text("Unavailable for current selection")
    }
}

/// Draws a crisp thin-line outlined IDM 6.37 style toolbar icon (scalable vector art).
fn draw_modern_toolbar_icon(p: &Painter, c: Pos2, icon: ToolbarIcon, enabled: bool) {
    let muted = Color32::from_rgb(180, 186, 198);
    let muted_fill = Color32::from_rgb(248, 249, 251);
    let tint = |col: Color32| if enabled { col } else { muted };
    let fill_tint = |col: Color32| if enabled { col } else { muted_fill };

    match icon {
        // Hollow teal-green outlined '+' cross
        ToolbarIcon::AddUrl => {
            let col = tint(Color32::from_rgb(44, 182, 150));
            let bg = fill_tint(Color32::from_rgb(238, 251, 247));
            let w = 13.5;
            let t = 3.8;
            // Fill with two clean rectangles (no concave polygon fan artifacts!)
            p.rect_filled(Rect::from_center_size(c, Vec2::new(t * 2.0, w * 2.0)), 0.8, bg);
            p.rect_filled(Rect::from_center_size(c, Vec2::new(w * 2.0, t * 2.0)), 0.8, bg);
            let pts = vec![
                c + Vec2::new(-t, -w),
                c + Vec2::new(t, -w),
                c + Vec2::new(t, -t),
                c + Vec2::new(w, -t),
                c + Vec2::new(w, t),
                c + Vec2::new(t, t),
                c + Vec2::new(t, w),
                c + Vec2::new(-t, w),
                c + Vec2::new(-t, t),
                c + Vec2::new(-w, t),
                c + Vec2::new(-w, -t),
                c + Vec2::new(-t, -t),
            ];
            p.add(egui::Shape::closed_line(pts, Stroke::new(1.6_f32, col)));
        }
        // Hollow sky-blue circle with downward arrow
        ToolbarIcon::Resume => {
            let col = tint(Color32::from_rgb(48, 146, 224));
            let bg = fill_tint(Color32::from_rgb(242, 249, 255));
            p.circle_filled(c, 14.0, bg);
            p.circle_stroke(c, 14.0, Stroke::new(1.6_f32, col));
            p.line_segment([c + Vec2::new(0.0, -7.0), c + Vec2::new(0.0, 6.5)], Stroke::new(1.7_f32, col));
            p.line_segment([c + Vec2::new(-5.2, 1.5), c + Vec2::new(0.0, 6.8)], Stroke::new(1.7_f32, col));
            p.line_segment([c + Vec2::new(5.2, 1.5), c + Vec2::new(0.0, 6.8)], Stroke::new(1.7_f32, col));
        }
        // Hollow circle with rounded stop square
        ToolbarIcon::Stop => {
            let col = tint(Color32::from_rgb(106, 120, 140));
            let bg = fill_tint(Color32::from_rgb(242, 245, 249));
            p.circle_filled(c, 14.0, bg);
            p.circle_stroke(c, 14.0, Stroke::new(1.6_f32, col));
            let sq = Rect::from_center_size(c, Vec2::splat(11.0));
            p.rect_stroke(sq, 2.0, Stroke::new(1.6_f32, col), egui::StrokeKind::Inside);
        }
        // Smooth thin-line outlined open hand (Stop All)
        ToolbarIcon::StopAll => {
            let col = tint(Color32::from_rgb(206, 86, 82));
            let bg = fill_tint(Color32::from_rgb(255, 245, 244));
            let palm = Rect::from_center_size(c + Vec2::new(0.5, 4.5), Vec2::new(18.0, 13.0));
            p.rect_filled(palm, 6.0, bg);
            p.rect_stroke(palm, 6.0, Stroke::new(1.5_f32, col), egui::StrokeKind::Inside);
            // Smooth finger silhouettes
            let fingers = [
                (-11.8, 3.0, 4.2, 9.0),  // thumb
                (-6.5, -4.5, 4.2, 14.5), // index
                (-2.0, -6.5, 4.3, 16.5), // middle
                (2.5, -5.0, 4.2, 15.0),  // ring
                (6.8, -2.0, 4.0, 12.0),  // pinky
            ];
            for (fx, fy, fw, fh) in fingers {
                let fr = Rect::from_center_size(c + Vec2::new(fx, fy), Vec2::new(fw, fh));
                p.rect_filled(fr, 2.1, bg);
                p.rect_stroke(fr, 2.1, Stroke::new(1.4_f32, col), egui::StrokeKind::Inside);
            }
            // Blend palm interior cleanly so it reads as one seamless open palm
            let blend = Rect::from_center_size(c + Vec2::new(0.5, 3.8), Vec2::new(15.2, 9.2));
            p.rect_filled(blend, 3.5, bg);
        }
        // Hollow coral-red outlined trash can with lid & slats
        ToolbarIcon::Delete => {
            let col = tint(Color32::from_rgb(232, 92, 86));
            let bg = fill_tint(Color32::from_rgb(255, 245, 244));
            let handle = Rect::from_center_size(c + Vec2::new(0.0, -12.0), Vec2::new(8.5, 4.0));
            p.rect_stroke(handle, 1.5, Stroke::new(1.5_f32, col), egui::StrokeKind::Inside);
            let lid = Rect::from_center_size(c + Vec2::new(0.0, -8.5), Vec2::new(23.0, 3.4));
            p.rect_filled(lid, 1.5, bg);
            p.rect_stroke(lid, 1.5, Stroke::new(1.5_f32, col), egui::StrokeKind::Inside);
            let body = vec![
                c + Vec2::new(-9.2, -6.5),
                c + Vec2::new(9.2, -6.5),
                c + Vec2::new(7.6, 12.5),
                c + Vec2::new(-7.6, 12.5),
            ];
            p.add(egui::Shape::convex_polygon(body.clone(), bg, Stroke::NONE));
            p.add(egui::Shape::closed_line(body, Stroke::new(1.5_f32, col)));
            p.line_segment([c + Vec2::new(-3.0, -3.0), c + Vec2::new(-2.5, 8.8)], Stroke::new(1.4_f32, col));
            p.line_segment([c + Vec2::new(3.0, -3.0), c + Vec2::new(2.5, 8.8)], Stroke::new(1.4_f32, col));
        }
        // Hollow magenta-pink outlined box with checkmark
        ToolbarIcon::DeleteCompleted => {
            let col = tint(Color32::from_rgb(206, 76, 134));
            let bg = fill_tint(Color32::from_rgb(254, 244, 249));
            let handle = Rect::from_center_size(c + Vec2::new(0.0, -11.0), Vec2::new(8.5, 3.8));
            p.rect_stroke(handle, 1.5, Stroke::new(1.4_f32, col), egui::StrokeKind::Inside);
            p.line_segment([c + Vec2::new(-11.5, -8.5), c + Vec2::new(11.5, -8.5)], Stroke::new(1.6_f32, col));
            let body = Rect::from_center_size(c + Vec2::new(0.0, 2.0), Vec2::new(19.5, 20.0));
            p.rect_filled(body, 2.2, bg);
            p.rect_stroke(body, 2.2, Stroke::new(1.5_f32, col), egui::StrokeKind::Inside);
            p.line_segment([c + Vec2::new(-4.8, 2.0), c + Vec2::new(-1.2, 6.0)], Stroke::new(1.8_f32, col));
            p.line_segment([c + Vec2::new(-1.2, 6.0), c + Vec2::new(5.4, -2.0)], Stroke::new(1.8_f32, col));
        }
        // Hollow indigo-violet 8-tooth gear/cog
        ToolbarIcon::Options => {
            let col = tint(Color32::from_rgb(94, 102, 200));
            let bg = fill_tint(Color32::from_rgb(244, 245, 255));
            let outer = 13.8;
            let inner = 10.0;
            let mut pts = Vec::with_capacity(32);
            for i in 0..8 {
                let a = i as f32 * std::f32::consts::FRAC_PI_4;
                for (off, rad) in [(-0.20, inner), (-0.11, outer), (0.11, outer), (0.20, inner)] {
                    let ang = a + off;
                    pts.push(c + Vec2::new(ang.cos() * rad, ang.sin() * rad));
                }
            }
            p.circle_filled(c, inner + 1.0, bg);
            p.add(egui::Shape::closed_line(pts, Stroke::new(1.5_f32, col)));
            p.circle_filled(c, 5.2, Color32::WHITE);
            p.circle_stroke(c, 5.2, Stroke::new(1.5_f32, col));
        }
        // Hollow lavender-purple alarm clock with bells & feet
        ToolbarIcon::Scheduler => {
            let col = tint(Color32::from_rgb(166, 116, 204));
            let bg = fill_tint(Color32::from_rgb(249, 244, 255));
            p.circle_stroke(c + Vec2::new(-9.5, -9.8), 4.0, Stroke::new(1.6_f32, col));
            p.circle_stroke(c + Vec2::new(9.5, -9.8), 4.0, Stroke::new(1.6_f32, col));
            p.line_segment([c + Vec2::new(-7.0, 10.5), c + Vec2::new(-10.2, 14.2)], Stroke::new(1.7_f32, col));
            p.line_segment([c + Vec2::new(7.0, 10.5), c + Vec2::new(10.2, 14.2)], Stroke::new(1.7_f32, col));
            p.circle_filled(c + Vec2::new(0.0, 1.0), 11.8, bg);
            p.circle_stroke(c + Vec2::new(0.0, 1.0), 11.8, Stroke::new(1.6_f32, col));
            p.line_segment([c + Vec2::new(0.0, 1.0), c + Vec2::new(0.0, -5.5)], Stroke::new(1.6_f32, col));
            p.line_segment([c + Vec2::new(0.0, 1.0), c + Vec2::new(4.8, 3.6)], Stroke::new(1.6_f32, col));
            p.circle_filled(c + Vec2::new(0.0, 1.0), 1.5, col);
        }
        // Dual overlapping hollow teal squares with downward arrow
        ToolbarIcon::StartQueue => {
            let col = tint(Color32::from_rgb(48, 166, 152));
            let back_col = tint(Color32::from_rgb(120, 198, 188));
            let bg = fill_tint(Color32::from_rgb(238, 251, 249));
            let r_back = Rect::from_center_size(c + Vec2::new(-4.0, -3.5), Vec2::splat(16.5));
            p.rect_filled(r_back, 2.0, fill_tint(Color32::from_rgb(248, 254, 253)));
            p.rect_stroke(r_back, 2.0, Stroke::new(1.4_f32, back_col), egui::StrokeKind::Inside);
            let r_front = Rect::from_center_size(c + Vec2::new(3.5, 3.5), Vec2::splat(16.5));
            p.rect_filled(r_front, 2.0, bg);
            p.rect_stroke(r_front, 2.0, Stroke::new(1.5_f32, col), egui::StrokeKind::Inside);
            let fc = r_front.center();
            p.line_segment([fc + Vec2::new(0.0, -4.5), fc + Vec2::new(0.0, 4.5)], Stroke::new(1.6_f32, col));
            p.line_segment([fc + Vec2::new(-3.8, 1.2), fc + Vec2::new(0.0, 4.8)], Stroke::new(1.6_f32, col));
            p.line_segment([fc + Vec2::new(3.8, 1.2), fc + Vec2::new(0.0, 4.8)], Stroke::new(1.6_f32, col));
        }
        // Dual overlapping hollow plum/magenta squares with stop square
        ToolbarIcon::StopQueue => {
            let col = tint(Color32::from_rgb(168, 86, 138));
            let back_col = tint(Color32::from_rgb(170, 168, 200));
            let bg = fill_tint(Color32::from_rgb(252, 245, 250));
            let r_back = Rect::from_center_size(c + Vec2::new(-4.0, -3.5), Vec2::splat(16.5));
            p.rect_filled(r_back, 2.0, fill_tint(Color32::from_rgb(248, 248, 254)));
            p.rect_stroke(r_back, 2.0, Stroke::new(1.4_f32, back_col), egui::StrokeKind::Inside);
            let r_front = Rect::from_center_size(c + Vec2::new(3.5, 3.5), Vec2::splat(16.5));
            p.rect_filled(r_front, 2.0, bg);
            p.rect_stroke(r_front, 2.0, Stroke::new(1.5_f32, col), egui::StrokeKind::Inside);
            let sq = Rect::from_center_size(r_front.center(), Vec2::splat(7.5));
            p.rect_stroke(sq, 1.5, Stroke::new(1.4_f32, col), egui::StrokeKind::Inside);
        }
        // Hollow purple wireframe globe with warm orange ribbon arrow
        ToolbarIcon::Grabber => {
            let cp = tint(Color32::from_rgb(122, 92, 184));
            let co = tint(Color32::from_rgb(218, 128, 62));
            let bg = fill_tint(Color32::from_rgb(246, 243, 254));
            let gc = c + Vec2::new(0.0, -2.0);
            p.circle_filled(gc, 11.2, bg);
            p.circle_stroke(gc, 11.2, Stroke::new(1.5_f32, cp));
            p.line_segment([gc + Vec2::new(-10.8, 0.0), gc + Vec2::new(10.8, 0.0)], Stroke::new(1.2_f32, cp));
            p.line_segment([gc + Vec2::new(0.0, -11.0), gc + Vec2::new(0.0, 11.0)], Stroke::new(1.2_f32, cp));
            p.rect_filled(Rect::from_center_size(c + Vec2::new(-5.5, 6.2), Vec2::new(15.0, 6.2)), 3.0, fill_tint(Color32::from_rgb(255, 248, 240)));
            p.rect_stroke(Rect::from_center_size(c + Vec2::new(-5.5, 6.2), Vec2::new(15.0, 6.2)), 3.0, Stroke::new(1.4_f32, co), egui::StrokeKind::Inside);
            p.rect_filled(Rect::from_center_size(c + Vec2::new(6.0, 8.8), Vec2::new(15.0, 6.2)), 3.0, bg);
            p.rect_stroke(Rect::from_center_size(c + Vec2::new(6.0, 8.8), Vec2::new(15.0, 6.2)), 3.0, Stroke::new(1.4_f32, cp), egui::StrokeKind::Inside);
            p.line_segment([c + Vec2::new(11.0, 3.0), c + Vec2::new(14.5, 6.0)], Stroke::new(1.5_f32, co));
            p.line_segment([c + Vec2::new(14.5, 6.0), c + Vec2::new(11.0, 9.0)], Stroke::new(1.5_f32, co));
        }
        // Thin-line blue speedometer gauge dial with red zone & needle
        ToolbarIcon::SpeedLimiter => {
            let col = tint(Color32::from_rgb(38, 122, 206));
            let red = tint(Color32::from_rgb(226, 86, 82));
            let bg = fill_tint(Color32::from_rgb(242, 248, 255));
            p.circle_filled(c + Vec2::new(0.0, 1.0), 13.5, bg);
            p.circle_stroke(c + Vec2::new(0.0, 1.0), 13.5, Stroke::new(1.5_f32, col));
            for deg in [165.0_f32, 215.0, 270.0, 325.0, 375.0] {
                let a = deg.to_radians();
                let tc = if deg >= 325.0 { red } else { col };
                p.line_segment(
                    [
                        c + Vec2::new(a.cos() * 8.6, 1.0 + a.sin() * 8.6),
                        c + Vec2::new(a.cos() * 11.6, 1.0 + a.sin() * 11.6),
                    ],
                    Stroke::new(1.4_f32, tc),
                );
            }
            p.line_segment([c + Vec2::new(0.0, 2.0), c + Vec2::new(6.8, -5.0)], Stroke::new(1.9_f32, red));
            p.circle_filled(c + Vec2::new(0.0, 2.0), 2.1, col);
        }
        // Classic IDM 6.37 indigo-blue thin-line thumbs-up icon
        ToolbarIcon::TellFriend => {
            let col = tint(Color32::from_rgb(84, 118, 198));
            let bg = fill_tint(Color32::from_rgb(242, 246, 255));
            let cuff = Rect::from_min_size(c + Vec2::new(-12.5, -1.0), Vec2::new(6.2, 12.2));
            p.rect_filled(cuff, 1.6, bg);
            p.rect_stroke(cuff, 1.6, Stroke::new(1.5_f32, col), egui::StrokeKind::Inside);
            // Clean two-rect fill (no concave polygon fan artifacts!)
            p.rect_filled(Rect::from_min_max(c + Vec2::new(-6.0, -1.8), c + Vec2::new(11.8, 11.0)), 2.5, bg);
            p.rect_filled(Rect::from_min_max(c + Vec2::new(-1.8, -11.5), c + Vec2::new(3.4, 0.0)), 2.0, bg);
            let hand = vec![
                c + Vec2::new(-6.3, 1.2),
                c + Vec2::new(-1.5, -5.0),
                c + Vec2::new(-0.8, -11.8),
                c + Vec2::new(2.0, -12.0),
                c + Vec2::new(3.6, -8.8),
                c + Vec2::new(2.8, -2.0),
                c + Vec2::new(10.5, -2.0),
                c + Vec2::new(12.6, 0.4),
                c + Vec2::new(10.8, 9.5),
                c + Vec2::new(8.2, 11.2),
                c + Vec2::new(-6.3, 11.2),
            ];
            p.add(egui::Shape::closed_line(hand, Stroke::new(1.5_f32, col)));
        }
    }
}

/// Classic IDM 6.37 crisp 18x16 category folder icons.
pub fn draw_tree_icon(ui: &mut egui::Ui, kind: TreeIcon) {
    let (rect, _) = ui.allocate_exact_size(Vec2::new(18.0, 16.0), egui::Sense::hover());
    let p = ui.painter();
    let o = rect.min;

    let draw_folder = |back: Color32, front: Color32, rim: Color32| {
        let tab = Rect::from_min_size(o + Vec2::new(1.0, 2.0), Vec2::new(6.8, 3.8));
        let body = Rect::from_min_size(o + Vec2::new(1.0, 4.0), Vec2::new(15.2, 10.2));
        p.rect_filled(tab, 1.2, back);
        p.rect_stroke(tab, 1.2, Stroke::new(0.8_f32, rim), egui::StrokeKind::Inside);
        p.rect_filled(body, 1.8, back);
        let flap = Rect::from_min_size(o + Vec2::new(1.0, 6.0), Vec2::new(15.2, 8.2));
        p.rect_filled(flap, 1.8, front);
        p.rect_stroke(body, 1.8, Stroke::new(0.9_f32, rim), egui::StrokeKind::Inside);
    };

    match kind {
        TreeIcon::AllDownloads => {
            draw_folder(
                Color32::from_rgb(232, 192, 74),
                Color32::from_rgb(252, 224, 124),
                Color32::from_rgb(176, 138, 42),
            );
        }
        TreeIcon::Compressed => {
            let r = Rect::from_min_size(o + Vec2::new(2.2, 1.2), Vec2::new(13.2, 13.8));
            p.rect_filled(r, 1.8, Color32::from_rgb(246, 214, 114));
            p.rect_stroke(r, 1.8, Stroke::new(0.9_f32, Color32::from_rgb(170, 128, 36)), egui::StrokeKind::Inside);
            for yy in [3.2, 5.8, 8.4, 11.0] {
                p.rect_filled(Rect::from_min_size(o + Vec2::new(7.4, yy), Vec2::new(2.8, 1.6)), 0.3, Color32::from_rgb(120, 96, 52));
            }
        }
        TreeIcon::Documents => {
            let r = Rect::from_min_size(o + Vec2::new(2.5, 1.0), Vec2::new(12.5, 14.0));
            p.rect_filled(r, 1.6, Color32::from_rgb(250, 252, 255));
            p.rect_stroke(r, 1.6, Stroke::new(1.0_f32, Color32::from_rgb(108, 136, 178)), egui::StrokeKind::Inside);
            for y in [4.6, 7.6, 10.6] {
                p.line_segment([o + Vec2::new(5.0, y), o + Vec2::new(12.5, y)], Stroke::new(1.2_f32, Color32::from_rgb(82, 132, 206)));
            }
        }
        TreeIcon::Music => {
            let col = Color32::from_rgb(44, 122, 214);
            p.circle_filled(o + Vec2::new(5.6, 12.0), 2.3, col);
            p.circle_filled(o + Vec2::new(12.2, 10.8), 2.3, col);
            p.line_segment([o + Vec2::new(7.5, 11.8), o + Vec2::new(7.5, 3.8)], Stroke::new(1.6_f32, col));
            p.line_segment([o + Vec2::new(14.1, 10.5), o + Vec2::new(14.1, 2.5)], Stroke::new(1.6_f32, col));
            p.line_segment([o + Vec2::new(7.5, 3.8), o + Vec2::new(14.1, 2.5)], Stroke::new(2.2_f32, col));
        }
        TreeIcon::Programs => {
            let r = Rect::from_min_size(o + Vec2::new(1.5, 2.0), Vec2::new(14.5, 12.5));
            p.rect_filled(r, 1.8, Color32::from_rgb(246, 248, 255));
            p.rect_stroke(r, 1.8, Stroke::new(1.0_f32, Color32::from_rgb(94, 108, 174)), egui::StrokeKind::Inside);
            p.rect_filled(Rect::from_min_size(o + Vec2::new(2.0, 2.5), Vec2::new(13.5, 3.8)), 1.0, Color32::from_rgb(104, 126, 208));
        }
        TreeIcon::Video => {
            let tex = video_folder_texture(ui.ctx());
            let uv = Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0));
            let icon_r = Rect::from_center_size(rect.center(), Vec2::splat(17.0));
            p.image(tex.id(), icon_r, uv, Color32::WHITE);
        }
        TreeIcon::Unfinished => {
            draw_folder(
                Color32::from_rgb(232, 192, 74),
                Color32::from_rgb(252, 224, 124),
                Color32::from_rgb(176, 138, 42),
            );
            let b = o + Vec2::new(13.0, 11.4);
            p.circle_filled(b, 4.3, Color32::WHITE);
            p.circle_filled(b, 3.6, Color32::from_rgb(42, 176, 78));
            p.line_segment([b + Vec2::new(0.0, -1.9), b + Vec2::new(0.0, 1.6)], Stroke::new(1.3_f32, Color32::WHITE));
            p.line_segment([b + Vec2::new(-1.6, 0.3), b + Vec2::new(0.0, 1.8)], Stroke::new(1.2_f32, Color32::WHITE));
            p.line_segment([b + Vec2::new(1.6, 0.3), b + Vec2::new(0.0, 1.8)], Stroke::new(1.2_f32, Color32::WHITE));
        }
        TreeIcon::Finished => {
            draw_folder(
                Color32::from_rgb(232, 192, 74),
                Color32::from_rgb(252, 224, 124),
                Color32::from_rgb(176, 138, 42),
            );
            let b = o + Vec2::new(13.0, 11.4);
            p.circle_filled(b, 4.3, Color32::WHITE);
            p.circle_filled(b, 3.6, Color32::from_rgb(36, 128, 224));
            p.line_segment([b + Vec2::new(-1.8, 0.2), b + Vec2::new(-0.3, 1.6)], Stroke::new(1.3_f32, Color32::WHITE));
            p.line_segment([b + Vec2::new(-0.3, 1.6), b + Vec2::new(2.0, -1.5)], Stroke::new(1.3_f32, Color32::WHITE));
        }
        TreeIcon::Grabber => {
            let col = Color32::from_rgb(46, 134, 214);
            let gc = o + Vec2::new(9.0, 8.2);
            p.circle_filled(gc, 6.8, Color32::from_rgb(230, 244, 255));
            p.circle_stroke(gc, 6.8, Stroke::new(1.0_f32, col));
            p.line_segment([gc + Vec2::new(-6.6, 0.0), gc + Vec2::new(6.6, 0.0)], Stroke::new(0.9_f32, col));
            p.line_segment([gc + Vec2::new(0.0, -6.6), gc + Vec2::new(0.0, 6.6)], Stroke::new(0.9_f32, col));
        }
        TreeIcon::Queues => {
            let tex = queue_icon_texture(ui.ctx());
            let uv = Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0));
            let icon_r = Rect::from_center_size(rect.center(), Vec2::splat(17.0));
            p.image(tex.id(), icon_r, uv, Color32::WHITE);
        }
    }
}

pub fn category_tree_icon(cat: Category) -> TreeIcon {
    match cat {
        Category::Compressed => TreeIcon::Compressed,
        Category::Documents => TreeIcon::Documents,
        Category::Music => TreeIcon::Music,
        Category::Programs => TreeIcon::Programs,
        Category::Video => TreeIcon::Video,
        Category::General => TreeIcon::AllDownloads,
    }
}

/// Clean IDM 6.37 color-coded file-type pill badges for every media & archive format.
pub fn draw_file_type_icon(
    ui: &mut egui::Ui,
    file_name: &str,
    category: Category,
    status: DownloadStatus,
    size: f32,
) {
    let (rect, _) = ui.allocate_exact_size(Vec2::splat(size), egui::Sense::hover());
    let p = ui.painter();
    let ext = Path::new(file_name)
        .extension()
        .and_then(|e| e.to_str())
        .map(|s| s.to_ascii_lowercase())
        .unwrap_or_default();

    let o = rect.min;
    let is_video = matches!(
        ext.as_str(),
        "mp4" | "mkv" | "webm" | "avi" | "mov" | "flv" | "m4v"
    ) || (ext.is_empty() && category == Category::Video);
    let is_audio = matches!(
        ext.as_str(),
        "mp3" | "flac" | "wav" | "m4a" | "ogg" | "aac" | "opus"
    ) || (ext.is_empty() && category == Category::Music);

    if is_video {
        // User's exact purple film-frame video file icon (transparent background)
        let tex = video_file_texture(ui.ctx());
        let uv = Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0));
        p.image(tex.id(), rect, uv, Color32::WHITE);
    } else if is_audio {
        // Real unmistakable Audio icon: vibrant royal-blue rounded music note tile
        let tile = Rect::from_min_size(
            o + Vec2::new(size * 0.08, size * 0.08),
            Vec2::splat(size * 0.84),
        );
        p.rect_filled(tile, size * 0.22, Color32::from_rgb(38, 128, 240));
        p.rect_stroke(
            tile,
            size * 0.22,
            Stroke::new(0.9_f32, Color32::from_rgb(22, 92, 186)),
            egui::StrokeKind::Inside,
        );
        p.circle_filled(o + Vec2::new(size * 0.36, size * 0.68), size * 0.125, Color32::WHITE);
        p.circle_filled(o + Vec2::new(size * 0.68, size * 0.60), size * 0.125, Color32::WHITE);
        p.line_segment(
            [
                o + Vec2::new(size * 0.45, size * 0.66),
                o + Vec2::new(size * 0.45, size * 0.28),
            ],
            Stroke::new(1.5_f32, Color32::WHITE),
        );
        p.line_segment(
            [
                o + Vec2::new(size * 0.77, size * 0.58),
                o + Vec2::new(size * 0.77, size * 0.22),
            ],
            Stroke::new(1.5_f32, Color32::WHITE),
        );
        p.line_segment(
            [
                o + Vec2::new(size * 0.45, size * 0.28),
                o + Vec2::new(size * 0.77, size * 0.22),
            ],
            Stroke::new(2.1_f32, Color32::WHITE),
        );
    } else {
        let (accent, fill, label) = match ext.as_str() {
            "zip" => (Color32::from_rgb(222, 166, 36), Color32::from_rgb(255, 250, 234), "ZIP"),
            "rar" | "r00" | "r01" => {
                (Color32::from_rgb(148, 68, 178), Color32::from_rgb(250, 242, 255), "RAR")
            }
            "gz" | "tgz" | "tar" | "7z" | "xz" | "bz2" | "zst" => {
                (Color32::from_rgb(48, 164, 118), Color32::from_rgb(240, 252, 246), "7Z")
            }
            "pdf" => (Color32::from_rgb(206, 56, 52), Color32::from_rgb(255, 244, 244), "PDF"),
            "xls" | "xlsx" | "csv" | "ods" => {
                (Color32::from_rgb(32, 152, 82), Color32::from_rgb(240, 252, 244), "XLS")
            }
            "exe" | "msi" | "deb" | "rpm" | "appimage" | "iso" | "apk" | "dmg" => {
                (Color32::from_rgb(84, 108, 200), Color32::from_rgb(244, 246, 255), "EXE")
            }
            "png" | "jpg" | "jpeg" | "webp" | "gif" | "svg" => {
                (Color32::from_rgb(224, 128, 42), Color32::from_rgb(255, 248, 240), "IMG")
            }
            _ => match category {
                Category::Video => (Color32::from_rgb(224, 64, 72), Color32::from_rgb(255, 244, 245), "VID"),
                Category::Music => (Color32::from_rgb(44, 134, 224), Color32::from_rgb(242, 249, 255), "AUD"),
                Category::Compressed => (Color32::from_rgb(222, 166, 36), Color32::from_rgb(255, 250, 234), "ARC"),
                Category::Programs => (Color32::from_rgb(84, 108, 200), Color32::from_rgb(244, 246, 255), "APP"),
                Category::Documents => (Color32::from_rgb(76, 128, 206), Color32::from_rgb(244, 248, 255), "DOC"),
                Category::General => (Color32::from_rgb(120, 132, 150), Color32::from_rgb(246, 248, 251), "FILE"),
            },
        };

        let doc = Rect::from_min_size(o + Vec2::new(size * 0.14, size * 0.08), Vec2::new(size * 0.72, size * 0.84));
        p.rect_filled(doc, 2.0, fill);
        p.rect_stroke(doc, 2.0, Stroke::new(1.0_f32, accent), egui::StrokeKind::Inside);
        let fold = vec![
            Pos2::new(doc.right() - size * 0.24, doc.top()),
            Pos2::new(doc.right(), doc.top() + size * 0.24),
            Pos2::new(doc.right() - size * 0.24, doc.top() + size * 0.24),
        ];
        p.add(egui::Shape::convex_polygon(fold, Color32::WHITE, Stroke::new(0.7_f32, accent)));
        let pill = Rect::from_min_size(
            Pos2::new(o.x + size * 0.04, o.y + size * 0.50),
            Vec2::new(size * 0.92, size * 0.36),
        );
        p.rect_filled(pill, 1.8, accent);
        p.text(
            pill.center(),
            egui::Align2::CENTER_CENTER,
            label,
            egui::FontId::proportional((size * 0.27).max(4.5)),
            Color32::WHITE,
        );
    }

    // Subtle status dot/check on bottom-right for table rows
    if size <= 20.0 {
        let badge = Pos2::new(rect.right() - 2.6, rect.bottom() - 2.6);
        match status {
            DownloadStatus::Complete => {
                p.circle_filled(badge, 3.5, Color32::WHITE);
                p.circle_filled(badge, 2.8, Color32::from_rgb(38, 178, 78));
                p.line_segment([badge + Vec2::new(-1.3, 0.0), badge + Vec2::new(-0.2, 1.2)], Stroke::new(1.0_f32, Color32::WHITE));
                p.line_segment([badge + Vec2::new(-0.2, 1.2), badge + Vec2::new(1.5, -1.2)], Stroke::new(1.0_f32, Color32::WHITE));
            }
            DownloadStatus::Downloading | DownloadStatus::Connecting => {
                p.circle_filled(badge, 3.3, Color32::WHITE);
                p.circle_filled(badge, 2.6, Color32::from_rgb(36, 130, 232));
            }
            DownloadStatus::Error => {
                p.circle_filled(badge, 3.3, Color32::WHITE);
                p.circle_filled(badge, 2.6, Color32::from_rgb(220, 48, 52));
            }
            DownloadStatus::Paused | DownloadStatus::Queued => {}
        }
    }
}

/// Real Windows IDM-style `Q` column queue icon — shown only when downloading or queued.
pub fn draw_queue_badge(ui: &mut egui::Ui, status: DownloadStatus) {
    let (rect, _) = ui.allocate_exact_size(Vec2::new(16.0, 16.0), egui::Sense::hover());
    match status {
        DownloadStatus::Downloading | DownloadStatus::Connecting | DownloadStatus::Queued => {
            let tex = queue_icon_texture(ui.ctx());
            let uv = Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0));
            ui.painter().image(tex.id(), rect, uv, Color32::WHITE);
        }
        DownloadStatus::Complete | DownloadStatus::Paused | DownloadStatus::Error => {}
    }
}
