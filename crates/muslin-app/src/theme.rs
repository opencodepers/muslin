//! Meridian design tokens and shared widgets for the Muslin editor.

use crate::icons::draw_icon;
use eframe::egui::{
    self, Align2, Color32, CornerRadius, FontData, FontDefinitions, FontFamily, FontId, Margin,
    Painter, Rect, Response, Sense, Stroke, StrokeKind, TextStyle, Ui, Vec2,
};
use std::sync::Arc;

// Meridian v1.1 tokens (dark studio).
pub const BG: Color32 = Color32::from_rgb(0x0B, 0x0B, 0x0C);
pub const SURFACE: Color32 = Color32::from_rgb(0x14, 0x14, 0x15);
pub const SURFACE_2: Color32 = Color32::from_rgb(0x1C, 0x1C, 0x1E);
pub const SURFACE_3: Color32 = Color32::from_rgb(0x23, 0x23, 0x26);
pub const LINE: Color32 = Color32::from_rgb(0x26, 0x26, 0x2A);
pub const LINE_STRONG: Color32 = Color32::from_rgb(0x3A, 0x3A, 0x40);
pub const TEXT: Color32 = Color32::from_rgb(0xF4, 0xF4, 0xF5);
pub const MUTED: Color32 = Color32::from_rgb(0xA1, 0xA1, 0xA9);
pub const FAINT: Color32 = Color32::from_rgb(0x76, 0x76, 0x7E);
pub const BRAND: Color32 = Color32::from_rgb(0xF4, 0xF4, 0xF5);
pub const ON_BRAND: Color32 = Color32::from_rgb(0x0B, 0x0B, 0x0C);
pub const SUCCESS: Color32 = Color32::from_rgb(0x1E, 0x9E, 0x6A);
pub const WARNING: Color32 = Color32::from_rgb(0xC9, 0x8A, 0x1B);
pub const DANGER: Color32 = Color32::from_rgb(0xD6, 0x45, 0x45);
pub const INFO: Color32 = Color32::from_rgb(0x4F, 0x7C, 0xFF);

pub fn alpha(color: Color32, a: u8) -> Color32 {
    Color32::from_rgba_unmultiplied(color.r(), color.g(), color.b(), a)
}

/// Install Inter and JetBrains Mono and the dark studio style on an egui context.
pub fn setup(ctx: &egui::Context) {
    let mut fonts = FontDefinitions::default();
    fonts.font_data.insert(
        "Inter".to_owned(),
        Arc::new(FontData::from_static(include_bytes!(
            "../assets/fonts/Inter.ttf"
        ))),
    );
    fonts.font_data.insert(
        "JetBrains Mono".to_owned(),
        Arc::new(FontData::from_static(include_bytes!(
            "../assets/fonts/JetBrainsMono.ttf"
        ))),
    );
    fonts
        .families
        .entry(FontFamily::Proportional)
        .or_default()
        .insert(0, "Inter".to_owned());
    fonts
        .families
        .entry(FontFamily::Monospace)
        .or_default()
        .insert(0, "JetBrains Mono".to_owned());
    ctx.set_fonts(fonts);

    let mut style = (*ctx.style()).clone();
    style.visuals = egui::Visuals::dark();
    style.visuals.panel_fill = BG;
    style.visuals.window_fill = SURFACE;
    style.visuals.faint_bg_color = SURFACE_2;
    style.visuals.extreme_bg_color = BG;
    style.visuals.override_text_color = Some(TEXT);
    style.visuals.widgets.noninteractive.bg_fill = SURFACE;
    style.visuals.widgets.noninteractive.fg_stroke = Stroke::new(1.0_f32, MUTED);
    style.visuals.widgets.inactive.bg_fill = SURFACE_2;
    style.visuals.widgets.inactive.weak_bg_fill = SURFACE_2;
    style.visuals.widgets.inactive.bg_stroke = Stroke::new(1.0_f32, LINE);
    style.visuals.widgets.inactive.fg_stroke = Stroke::new(1.0_f32, TEXT);
    style.visuals.widgets.hovered.bg_fill = SURFACE_3;
    style.visuals.widgets.hovered.weak_bg_fill = SURFACE_3;
    style.visuals.widgets.hovered.bg_stroke = Stroke::new(1.0_f32, LINE_STRONG);
    style.visuals.widgets.hovered.fg_stroke = Stroke::new(1.0_f32, TEXT);
    style.visuals.widgets.active.bg_fill = SURFACE_3;
    style.visuals.widgets.active.weak_bg_fill = SURFACE_3;
    style.visuals.widgets.active.bg_stroke = Stroke::new(1.0_f32, BRAND);
    style.visuals.widgets.active.fg_stroke = Stroke::new(1.0_f32, TEXT);
    style.visuals.selection.bg_fill = alpha(INFO, 60);
    style.visuals.selection.stroke = Stroke::new(1.0_f32, INFO);
    style.visuals.window_stroke = Stroke::new(1.0_f32, LINE_STRONG);
    style.visuals.window_corner_radius = CornerRadius::same(12);
    style.spacing.item_spacing = Vec2::new(8.0, 8.0);
    style.spacing.button_padding = Vec2::new(10.0, 6.0);
    style.spacing.window_margin = Margin::same(16);
    style.text_styles.insert(
        TextStyle::Heading,
        FontId::new(17.0, FontFamily::Proportional),
    );
    style
        .text_styles
        .insert(TextStyle::Body, FontId::new(13.0, FontFamily::Proportional));
    style.text_styles.insert(
        TextStyle::Button,
        FontId::new(13.0, FontFamily::Proportional),
    );
    style.text_styles.insert(
        TextStyle::Small,
        FontId::new(11.0, FontFamily::Proportional),
    );
    style.text_styles.insert(
        TextStyle::Monospace,
        FontId::new(12.0, FontFamily::Monospace),
    );
    ctx.set_style(style);
}

/// Meridian brand mark: a solid circle split by a horizontal gap.
pub fn draw_mark(painter: &Painter, center: egui::Pos2, radius: f32) {
    painter.circle_filled(center, radius, BRAND);
    painter.rect_filled(
        Rect::from_center_size(center, Vec2::new(radius * 2.2, radius * 0.34)),
        0.0,
        SURFACE,
    );
}

/// A square icon-only button with a tooltip.
pub fn icon_button(
    ui: &mut Ui,
    icon: &str,
    tooltip: &str,
    active: bool,
    enabled: bool,
) -> Response {
    let size = Vec2::new(32.0, 32.0);
    let (rect, response) = ui.allocate_exact_size(size, Sense::click());
    let hovered = response.hovered() && enabled;
    let painter = ui.painter();
    if active {
        painter.rect_filled(rect, CornerRadius::same(8), SURFACE_3);
        painter.rect_stroke(
            rect,
            CornerRadius::same(8),
            Stroke::new(1.0_f32, LINE_STRONG),
            StrokeKind::Inside,
        );
    } else if hovered {
        painter.rect_filled(rect, CornerRadius::same(8), SURFACE_2);
    }
    let color = if !enabled {
        FAINT
    } else if active || hovered {
        TEXT
    } else {
        MUTED
    };
    draw_icon(painter, rect.shrink(8.0), icon, color, 1.55);
    if response.hovered() {
        response.on_hover_text(tooltip)
    } else {
        response
    }
}

/// A button with a Lucide icon and a text label. Primary uses the brand fill.
pub fn action_button(
    ui: &mut Ui,
    icon: &str,
    label: &str,
    primary: bool,
    enabled: bool,
) -> Response {
    let font = FontId::new(13.0, FontFamily::Proportional);
    let galley = ui
        .painter()
        .layout_no_wrap(label.to_owned(), font.clone(), TEXT);
    let width = galley.size().x + 46.0;
    let height = 32.0;
    let (rect, response) = ui.allocate_exact_size(Vec2::new(width, height), Sense::click());
    let hovered = response.hovered() && enabled;
    let painter = ui.painter();
    let fill = if !enabled {
        SURFACE_2
    } else if primary {
        if hovered {
            Color32::from_rgb(0xFF, 0xFF, 0xFF)
        } else {
            BRAND
        }
    } else if hovered {
        SURFACE_3
    } else {
        SURFACE_2
    };
    painter.rect_filled(rect, CornerRadius::same(8), fill);
    if !primary {
        painter.rect_stroke(
            rect,
            CornerRadius::same(8),
            Stroke::new(1.0_f32, if hovered { LINE_STRONG } else { LINE }),
            StrokeKind::Inside,
        );
    }
    let fg = if !enabled {
        FAINT
    } else if primary {
        ON_BRAND
    } else {
        TEXT
    };
    let icon_rect = Rect::from_center_size(
        egui::pos2(rect.left() + 18.0, rect.center().y),
        Vec2::splat(16.0),
    );
    draw_icon(painter, icon_rect, icon, fg, 1.6);
    painter.text(
        egui::pos2(rect.left() + 32.0, rect.center().y),
        Align2::LEFT_CENTER,
        label,
        font,
        fg,
    );
    response
}

/// A compact pill label.
pub fn pill(ui: &mut Ui, text: &str, color: Color32) -> Response {
    let font = FontId::new(11.0, FontFamily::Proportional);
    let galley = ui
        .painter()
        .layout_no_wrap(text.to_owned(), font.clone(), color);
    let size = Vec2::new(galley.size().x + 16.0, 20.0);
    let (rect, response) = ui.allocate_exact_size(size, Sense::hover());
    ui.painter()
        .rect_filled(rect, CornerRadius::same(10), alpha(color, 26));
    ui.painter().rect_stroke(
        rect,
        CornerRadius::same(10),
        Stroke::new(1.0_f32, alpha(color, 80)),
        StrokeKind::Inside,
    );
    ui.painter()
        .text(rect.center(), Align2::CENTER_CENTER, text, font, color);
    response
}

pub fn section_label(ui: &mut Ui, text: &str) {
    ui.label(
        egui::RichText::new(text.to_uppercase())
            .size(10.5)
            .color(FAINT)
            .strong(),
    );
}
