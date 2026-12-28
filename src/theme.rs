use eframe::egui::{self, Color32, CornerRadius, Margin, Rect, Stroke, Style, Visuals};

// Modern Fluent-Classic IDM palette (soft rounded cards, airy spacing, crisp colorful accents)
pub const WINDOW_BG: Color32 = Color32::from_rgb(242, 245, 250);
/// Outer OS-window corner radius: `12` on Linux (transparent Wayland/X11 frame) and `0` on Windows
/// (hardware-accelerated opaque swapchain — prevents DWM layered-window lag & "Not Responding" freezes).
pub const OUTER_WINDOW_RADIUS: u8 = if cfg!(windows) { 0 } else { 12 };
pub const OUTER_TITLE_RADIUS: u8 = if cfg!(windows) { 0 } else { 11 };
pub const TITLEBAR_BG: Color32 = Color32::from_rgb(232, 238, 246);
pub const TOOLBAR_TOP: Color32 = Color32::from_rgb(255, 255, 255);
pub const TOOLBAR_BOTTOM: Color32 = Color32::from_rgb(249, 251, 254);
pub const MENU_BG: Color32 = Color32::from_rgb(248, 250, 253);
pub const PANE_WHITE: Color32 = Color32::from_rgb(255, 255, 255);
pub const ROW_ALT: Color32 = Color32::from_rgb(249, 251, 254);
pub const GRID_LINE: Color32 = Color32::from_rgb(234, 238, 244);
pub const TREE_LINE: Color32 = Color32::from_rgb(192, 200, 212);
pub const BORDER_DARK: Color32 = Color32::from_rgb(198, 206, 218);
pub const BORDER_MID: Color32 = Color32::from_rgb(218, 224, 234);
pub const SELECT_BG: Color32 = Color32::from_rgb(18, 112, 214);
pub const HOVER_BG: Color32 = Color32::from_rgb(232, 242, 254);
pub const HOVER_BORDER: Color32 = Color32::from_rgb(120, 174, 232);
pub const HEADER_TOP: Color32 = Color32::from_rgb(252, 253, 255);
pub const HEADER_BOTTOM: Color32 = Color32::from_rgb(240, 244, 249);
pub const TEXT_DARK: Color32 = Color32::from_rgb(24, 30, 42);
pub const TEXT_MUTED: Color32 = Color32::from_rgb(104, 114, 130);
pub const TEXT_GREEN: Color32 = Color32::from_rgb(22, 148, 56);
pub const TEXT_RED: Color32 = Color32::from_rgb(204, 42, 42);
pub const TEXT_BLUE: Color32 = Color32::from_rgb(16, 102, 204);

// Dual Progress Bar colors (classic IDM green overall + multi-segment blue connections)
pub const OVERALL_GREEN_TOP: Color32 = Color32::from_rgb(68, 214, 102);
pub const OVERALL_GREEN_MID: Color32 = Color32::from_rgb(26, 182, 62);
pub const OVERALL_GREEN_BOT: Color32 = Color32::from_rgb(16, 144, 44);
pub const BAR_TRACK_BG: Color32 = Color32::from_rgb(226, 232, 240);
pub const SEG_BLUE_TOP: Color32 = Color32::from_rgb(96, 180, 255);
pub const SEG_BLUE_MID: Color32 = Color32::from_rgb(24, 124, 236);
pub const SEG_BLUE_BOT: Color32 = Color32::from_rgb(12, 82, 188);
pub const SEG_RED_DIV: Color32 = Color32::from_rgb(222, 68, 64);
pub const SEG_WAIT_BG: Color32 = Color32::from_rgb(236, 241, 248);

pub fn apply_classic_idm_theme(ctx: &egui::Context) {
    let mut style = Style::default();
    let mut visuals = Visuals::light();

    visuals.window_fill = WINDOW_BG;
    visuals.panel_fill = WINDOW_BG;
    visuals.faint_bg_color = ROW_ALT;
    visuals.extreme_bg_color = PANE_WHITE;
    visuals.window_corner_radius = CornerRadius::same(10);
    visuals.menu_corner_radius = CornerRadius::same(6);
    visuals.window_stroke = Stroke::new(1.0_f32, BORDER_DARK);
    visuals.window_shadow = egui::epaint::Shadow {
        offset: [0, 6],
        blur: 18,
        spread: 0,
        color: Color32::from_black_alpha(45),
    };

    visuals.selection.bg_fill = SELECT_BG;
    visuals.selection.stroke = Stroke::new(1.0_f32, Color32::WHITE);
    visuals.override_text_color = Some(TEXT_DARK);
    visuals.hyperlink_color = TEXT_BLUE;

    // Soft rounded modern desktop controls
    visuals.widgets.noninteractive.bg_fill = WINDOW_BG;
    visuals.widgets.noninteractive.bg_stroke = Stroke::new(1.0_f32, BORDER_MID);
    visuals.widgets.noninteractive.corner_radius = CornerRadius::same(5);
    visuals.widgets.noninteractive.fg_stroke = Stroke::new(1.0_f32, TEXT_DARK);

    visuals.widgets.inactive.bg_fill = Color32::from_rgb(246, 248, 252);
    visuals.widgets.inactive.weak_bg_fill = Color32::from_rgb(240, 244, 249);
    visuals.widgets.inactive.bg_stroke = Stroke::new(1.0_f32, Color32::from_rgb(198, 206, 218));
    visuals.widgets.inactive.corner_radius = CornerRadius::same(6);
    visuals.widgets.inactive.fg_stroke = Stroke::new(1.0_f32, TEXT_DARK);

    visuals.widgets.hovered.bg_fill = HOVER_BG;
    visuals.widgets.hovered.weak_bg_fill = HOVER_BG;
    visuals.widgets.hovered.bg_stroke = Stroke::new(1.0_f32, HOVER_BORDER);
    visuals.widgets.hovered.corner_radius = CornerRadius::same(6);
    visuals.widgets.hovered.fg_stroke = Stroke::new(1.0_f32, TEXT_DARK);

    visuals.widgets.active.bg_fill = Color32::from_rgb(208, 228, 252);
    visuals.widgets.active.weak_bg_fill = Color32::from_rgb(208, 228, 252);
    visuals.widgets.active.bg_stroke = Stroke::new(1.0_f32, SELECT_BG);
    visuals.widgets.active.corner_radius = CornerRadius::same(6);
    visuals.widgets.active.fg_stroke = Stroke::new(1.0_f32, TEXT_DARK);

    visuals.widgets.open.bg_fill = HOVER_BG;
    visuals.widgets.open.bg_stroke = Stroke::new(1.0_f32, HOVER_BORDER);
    visuals.widgets.open.corner_radius = CornerRadius::same(6);

    style.visuals = visuals;
    style.spacing.item_spacing = egui::vec2(6.0, 5.0);
    style.spacing.button_padding = egui::vec2(12.0, 4.0);
    style.spacing.window_margin = Margin::same(12);
    style.spacing.indent = 16.0;
    style.spacing.interact_size = egui::vec2(32.0, 22.0);
    style.spacing.scroll = egui::style::ScrollStyle {
        floating: true,
        bar_width: 6.0,
        handle_min_length: 24.0,
        bar_inner_margin: 3.0,
        bar_outer_margin: 2.0,
        floating_width: 4.0,
        floating_allocated_width: 8.0,
        foreground_color: true,
        dormant_background_opacity: 0.0,
        active_background_opacity: 0.0,
        interact_background_opacity: 0.0,
        dormant_handle_opacity: 0.20,
        active_handle_opacity: 0.34,
        interact_handle_opacity: 0.52,
    };

    style.text_styles.insert(
        egui::TextStyle::Body,
        egui::FontId::proportional(12.2),
    );
    style.text_styles.insert(
        egui::TextStyle::Button,
        egui::FontId::proportional(12.0),
    );
    style.text_styles.insert(
        egui::TextStyle::Small,
        egui::FontId::proportional(11.0),
    );
    style.text_styles.insert(
        egui::TextStyle::Heading,
        egui::FontId::proportional(13.8),
    );
    style.text_styles.insert(
        egui::TextStyle::Monospace,
        egui::FontId::monospace(11.2),
    );

    ctx.set_style(style);
}

/// Draws a subtle modern rounded sunken border around `rect`.
pub fn draw_sunken_border(painter: &egui::Painter, rect: Rect) {
    painter.rect_stroke(
        rect,
        6.0,
        Stroke::new(1.0_f32, BORDER_DARK),
        egui::StrokeKind::Inside,
    );
}

/// Draws a clean rounded hairline border around `rect`.
pub fn draw_flat_border(painter: &egui::Painter, rect: Rect, color: Color32) {
    painter.rect_stroke(
        rect,
        6.0,
        Stroke::new(1.0_f32, color),
        egui::StrokeKind::Inside,
    );
}

/// Draws a crisp vertical gradient filled rect.
pub fn fill_vertical_gradient(painter: &egui::Painter, rect: Rect, top: Color32, bottom: Color32) {
    let mut mesh = egui::Mesh::default();
    let idx = mesh.vertices.len() as u32;
    mesh.vertices.push(egui::epaint::Vertex {
        pos: rect.left_top(),
        uv: egui::epaint::WHITE_UV,
        color: top,
    });
    mesh.vertices.push(egui::epaint::Vertex {
        pos: rect.right_top(),
        uv: egui::epaint::WHITE_UV,
        color: top,
    });
    mesh.vertices.push(egui::epaint::Vertex {
        pos: rect.right_bottom(),
        uv: egui::epaint::WHITE_UV,
        color: bottom,
    });
    mesh.vertices.push(egui::epaint::Vertex {
        pos: rect.left_bottom(),
        uv: egui::epaint::WHITE_UV,
        color: bottom,
    });
    mesh.indices
        .extend_from_slice(&[idx, idx + 1, idx + 2, idx, idx + 2, idx + 3]);
    painter.add(mesh);
}

/// Draws a glossy 3-stop vertical gradient (overall green bar & blue segment bars).
pub fn fill_glossy_gradient(
    painter: &egui::Painter,
    rect: Rect,
    top: Color32,
    mid: Color32,
    bottom: Color32,
) {
    let split = rect.top() + rect.height() * 0.45;
    let upper = Rect::from_min_max(rect.min, egui::pos2(rect.right(), split));
    let lower = Rect::from_min_max(egui::pos2(rect.left(), split), rect.max);
    fill_vertical_gradient(painter, upper, top, mid);
    fill_vertical_gradient(painter, lower, mid, bottom);
}

/// Modern softly rounded connected tabs for the Progress & Options dialogs.
pub fn classic_tab_strip(ui: &mut egui::Ui, labels: &[&str], active: usize) -> Option<usize> {
    let mut clicked = None;
    let total_w = ui.available_width();
    let tab_h = 26.0;

    let (strip_rect, _) =
        ui.allocate_exact_size(egui::vec2(total_w, tab_h + 1.0), egui::Sense::hover());
    let p = ui.painter();

    let base_y = strip_rect.bottom() - 0.5;
    p.line_segment(
        [
            egui::pos2(strip_rect.left() + 6.0, base_y),
            egui::pos2(strip_rect.right() - 6.0, base_y),
        ],
        Stroke::new(1.0_f32, BORDER_MID),
    );

    let mut x = strip_rect.left() + 4.0;
    for (idx, label) in labels.iter().enumerate() {
        let is_active = idx == active;
        let galley = ui.painter().layout_no_wrap(
            (*label).to_string(),
            egui::FontId::proportional(11.8),
            if is_active { TEXT_BLUE } else { TEXT_DARK },
        );
        let tab_w = galley.size().x + 22.0;
        let top_offset = if is_active { 0.0 } else { 2.0 };
        let tab_rect = Rect::from_min_max(
            egui::pos2(x, strip_rect.top() + top_offset),
            egui::pos2(x + tab_w, if is_active { base_y + 1.0 } else { base_y }),
        );
        let resp = ui.interact(
            tab_rect,
            ui.id().with(("modern_tab", idx, *label)),
            egui::Sense::click(),
        );

        let bg = if is_active {
            PANE_WHITE
        } else if resp.hovered() {
            Color32::from_rgb(236, 243, 252)
        } else {
            Color32::from_rgb(238, 242, 248)
        };
        let r = CornerRadius {
            nw: 6,
            ne: 6,
            sw: 0,
            se: 0,
        };
        p.rect_filled(tab_rect, r, bg);
        p.rect_stroke(
            tab_rect,
            r,
            Stroke::new(1.0_f32, BORDER_MID),
            egui::StrokeKind::Inside,
        );
        if is_active {
            p.line_segment(
                [
                    egui::pos2(tab_rect.left() + 1.0, base_y),
                    egui::pos2(tab_rect.right() - 1.0, base_y),
                ],
                Stroke::new(2.0_f32, PANE_WHITE),
            );
            // Crisp modern blue top accent stripe on active tab
            p.line_segment(
                [
                    egui::pos2(tab_rect.left() + 6.0, tab_rect.top() + 1.5),
                    egui::pos2(tab_rect.right() - 6.0, tab_rect.top() + 1.5),
                ],
                Stroke::new(2.0_f32, SELECT_BG),
            );
        }

        let text_pos = egui::pos2(
            tab_rect.center().x - galley.size().x * 0.5,
            tab_rect.center().y - galley.size().y * 0.5,
        );
        p.galley(text_pos, galley, if is_active { TEXT_BLUE } else { TEXT_DARK });

        if resp.clicked() {
            clicked = Some(idx);
        }
        x += tab_w + 4.0;
    }

    clicked
}
