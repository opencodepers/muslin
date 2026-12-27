#![allow(dead_code)]
//! GitHub Primer design tokens and shared widgets for the Muslin editor.
//!
//! Colour roles, type scale, spacing scale, radii and control sizes are taken from
//! `@primer/primitives` 11.10.1 (`dist/internalCss/light.css` and `dark.css`,
//! `dist/css/functional/typography/typography.css`, `dist/css/functional/spacing/space.css`
//! and `dist/css/functional/size/radius.css`). Icons come from `@primer/octicons` 19.44.0.
//!
//! Values marked `base` are the Primer base scale steps used by the functional roles.

use crate::icons::draw_icon;
use eframe::egui::{
    self, Align2, Color32, CornerRadius, CursorIcon, FontData, FontDefinitions, FontFamily, FontId,
    Margin, Painter, Rect, Response, Sense, Shadow, Stroke, StrokeKind, TextStyle, Ui, Vec2,
};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, OnceLock};

// ---------------------------------------------------------------------------------------------
// Primer functional tokens (resolved values from @primer/primitives 11.10.1).
// ---------------------------------------------------------------------------------------------

/// Primer `fontStack-sansSerif`: 'Mona Sans VF', system UI stack, sans-serif.
/// egui cannot query OS font stacks, so the bundled Inter face stands in for the first
/// available family of this stack. The token string is kept verbatim for reference.
pub const FONT_STACK_SANS: &str = "'Mona Sans VF', -apple-system, BlinkMacSystemFont, 'Segoe UI', 'Noto Sans Backtick Fix', 'Noto Sans', Helvetica, Arial, sans-serif, 'Apple Color Emoji', 'Segoe UI Emoji'";
/// Primer `fontStack-monospace`.
pub const FONT_STACK_MONO: &str =
    "ui-monospace, SFMono-Regular, SF Mono, Menlo, Consolas, Liberation Mono, monospace";

// Primer type scale (`text-*` tokens, rem at 16 px root).
pub const TEXT_CAPTION: f32 = 12.0; // 0.75rem
pub const TEXT_BODY_SMALL: f32 = 12.0; // 0.75rem
pub const TEXT_BODY_MEDIUM: f32 = 14.0; // 0.875rem
pub const TEXT_BODY_LARGE: f32 = 16.0; // 1rem
pub const TEXT_CODE_BLOCK: f32 = 13.0; // 0.8125rem
pub const TEXT_TITLE_SMALL: f32 = 16.0; // 1rem, 600
pub const TEXT_TITLE_MEDIUM: f32 = 20.0; // 1.25rem, 600
pub const TEXT_TITLE_LARGE: f32 = 32.0; // 2rem, 600
pub const TEXT_SUBTITLE: f32 = 20.0; // 1.25rem
pub const TEXT_DISPLAY: f32 = 40.0; // 2.5rem

// Primer 4 px spacing scale (`space-*`: 0.125rem, 0.25rem, 0.5rem, 0.75rem, 1rem, 1.5rem).
pub const SPACE_XXS: f32 = 2.0;
pub const SPACE_XS: f32 = 4.0;
pub const SPACE_SM: f32 = 8.0;
pub const SPACE_MD: f32 = 12.0;
pub const SPACE_LG: f32 = 16.0;
pub const SPACE_XL: f32 = 24.0;

// Primer border radii (`borderRadius-*`).
pub const RADIUS_SMALL: f32 = 3.0; // 0.1875rem
pub const RADIUS_DEFAULT: f32 = 6.0; // 0.375rem, borderRadius-medium/default
pub const RADIUS_LARGE: f32 = 12.0; // 0.75rem
pub const RADIUS_FULL: f32 = 999.0;

// Primer control sizes (`control-*-size`) and border widths (`borderWidth-*`).
pub const CONTROL_SMALL: f32 = 28.0; // 1.75rem
pub const CONTROL_MEDIUM: f32 = 32.0; // 2rem
pub const CONTROL_LARGE: f32 = 40.0; // 2.5rem
pub const BORDER_DEFAULT: f32 = 1.0;

const fn c6(hex: u32) -> Color32 {
    Color32::from_rgb(
        ((hex >> 16) & 0xff) as u8,
        ((hex >> 8) & 0xff) as u8,
        (hex & 0xff) as u8,
    )
}

/// Primitive 8-digit hex `#RRGGBBAA` stored as premultiplied `Color32`.
const fn c8(hex: u32) -> Color32 {
    let r = (hex >> 24) & 0xff;
    let g = (hex >> 16) & 0xff;
    let b = (hex >> 8) & 0xff;
    let a = hex & 0xff;
    Color32::from_rgba_premultiplied(
        ((r * a + 127) / 255) as u8,
        ((g * a + 127) / 255) as u8,
        ((b * a + 127) / 255) as u8,
        a as u8,
    )
}

pub struct Palette {
    pub fg_default: Color32,
    pub fg_muted: Color32,
    pub fg_disabled: Color32,
    pub fg_on_emphasis: Color32,
    /// Text on a danger fill (hovered or active danger button).
    pub fg_on_danger: Color32,
    pub fg_accent: Color32,
    pub fg_success: Color32,
    pub fg_attention: Color32,
    pub fg_danger: Color32,
    pub bg_default: Color32,
    pub bg_muted: Color32,
    pub bg_inset: Color32,
    pub bg_disabled: Color32,
    pub bg_neutral_muted: Color32,
    pub bg_accent_muted: Color32,
    pub bg_accent_emphasis: Color32,
    pub bg_success_muted: Color32,
    pub bg_danger_muted: Color32,
    pub bg_attention_muted: Color32,
    pub bg_success_emphasis: Color32,
    pub bg_danger_emphasis: Color32,
    pub border_default: Color32,
    pub border_muted: Color32,
    pub border_emphasis: Color32,
    pub border_disabled: Color32,
    pub border_accent_muted: Color32,
    pub border_danger_muted: Color32,
    pub border_attention_muted: Color32,
    pub control_bg_rest: Color32,
    pub control_bg_hover: Color32,
    pub control_bg_active: Color32,
    pub control_checked: Color32,
    pub control_checked_hover: Color32,
    pub control_checked_active: Color32,
    pub button_primary_hover: Color32,
    pub button_primary_active: Color32,
    pub button_primary_border: Color32,
    pub button_danger_hover: Color32,
    pub button_danger_active: Color32,
    pub focus_outline: Color32,
    pub selection_bg: Color32,
    pub overlay_backdrop: Color32,
    pub shadow_color: Color32,
}

/// `@primer/primitives` light theme.
pub const LIGHT: Palette = Palette {
    fg_default: c6(0x1f2328),     // fgColor-default
    fg_muted: c6(0x59636e),       // fgColor-muted
    fg_disabled: c6(0x818b98),    // fgColor-disabled
    fg_on_emphasis: c6(0xffffff), // fgColor-onEmphasis
    fg_on_danger: c6(0xffffff),
    fg_accent: c6(0x0969da),           // fgColor-accent
    fg_success: c6(0x1a7f37),          // fgColor-success
    fg_attention: c6(0x9a6700),        // fgColor-attention
    fg_danger: c6(0xd1242f),           // fgColor-danger
    bg_default: c6(0xffffff),          // bgColor-default
    bg_muted: c6(0xf6f8fa),            // bgColor-muted
    bg_inset: c6(0xf6f8fa),            // bgColor-inset
    bg_disabled: c6(0xeff2f5),         // bgColor-disabled
    bg_neutral_muted: c8(0x818b981f),  // bgColor-neutral-muted
    bg_accent_muted: c6(0xddf4ff),     // bgColor-accent-muted
    bg_accent_emphasis: c6(0x0969da),  // bgColor-accent-emphasis
    bg_success_muted: c6(0xdafbe1),    // bgColor-success-muted
    bg_danger_muted: c6(0xffebe9),     // bgColor-danger-muted
    bg_attention_muted: c6(0xfff8c5),  // bgColor-attention-muted
    bg_success_emphasis: c6(0x1f883d), // bgColor-success-emphasis
    bg_danger_emphasis: c6(0xcf222e),  // bgColor-danger-emphasis
    border_default: c6(0xd1d9e0),      // borderColor-default
    border_muted: c8(0xd1d9e0b3),      // borderColor-muted
    border_emphasis: c6(0x818b98),     // borderColor-emphasis
    border_disabled: c8(0x818b981a),   // borderColor-disabled
    border_accent_muted: c8(0x54aeff66),
    border_danger_muted: c8(0xff818266),
    border_attention_muted: c8(0xd4a72c66),
    control_bg_rest: c6(0xf6f8fa),         // control-bgColor-rest
    control_bg_hover: c6(0xeff2f5),        // control-bgColor-hover
    control_bg_active: c6(0xe6eaef),       // control-bgColor-active
    control_checked: c6(0x0969da),         // control-checked-bgColor-rest
    control_checked_hover: c6(0x0860ca),   // control-checked-bgColor-hover
    control_checked_active: c6(0x0757ba),  // control-checked-bgColor-active
    button_primary_hover: c6(0x1c8139),    // button-primary-bgColor-hover
    button_primary_active: c6(0x197935),   // button-primary-bgColor-active
    button_primary_border: c8(0x1f232826), // button-primary-borderColor-rest
    button_danger_hover: c6(0xcf222e),     // button-danger-bgColor-hover
    button_danger_active: c6(0xa40e26),    // button-danger-bgColor-active
    focus_outline: c6(0x0969da),           // focus-outlineColor
    selection_bg: c8(0x0969da33),          // selection-bgColor
    overlay_backdrop: c8(0xc8d1da66),      // overlay-backdrop-bgColor
    shadow_color: c6(0x25292e),            // shadow-resting-*
};

/// `@primer/primitives` dark theme.
pub const DARK: Palette = Palette {
    fg_default: c6(0xf0f6fc),
    fg_muted: c6(0x9198a1),
    fg_disabled: c6(0x656c76),
    fg_on_emphasis: c6(0xffffff),
    fg_on_danger: c6(0xffffff),
    fg_accent: c6(0x4493f8),
    fg_success: c6(0x3fb950),
    fg_attention: c6(0xd29922),
    fg_danger: c6(0xf85149),
    bg_default: c6(0x0d1117),
    bg_muted: c6(0x151b23),
    bg_inset: c6(0x010409),
    bg_disabled: c6(0x212830),
    bg_neutral_muted: c8(0x656c7633),
    bg_accent_muted: c8(0x388bfd1a),
    bg_accent_emphasis: c6(0x1f6feb),
    bg_success_muted: c8(0x2ea04326),
    bg_danger_muted: c8(0xf851491a),
    bg_attention_muted: c8(0xbb800926),
    bg_success_emphasis: c6(0x238636),
    bg_danger_emphasis: c6(0xda3633),
    border_default: c6(0x3d444d),
    border_muted: c8(0x3d444db3),
    border_emphasis: c6(0x656c76),
    border_disabled: c8(0x656c761a),
    border_accent_muted: c8(0x388bfd66),
    border_danger_muted: c8(0xf8514966),
    border_attention_muted: c8(0xbb800966),
    control_bg_rest: c6(0x212830),
    control_bg_hover: c6(0x262c36),
    control_bg_active: c6(0x2a313c),
    control_checked: c6(0x1f6feb),
    control_checked_hover: c6(0x2a7aef),
    control_checked_active: c6(0x3685f3),
    button_primary_hover: c6(0x29903b),
    button_primary_active: c6(0x2e9a40),
    button_primary_border: c8(0xffffff26),
    button_danger_hover: c6(0xda3633),
    button_danger_active: c6(0xb62324),
    focus_outline: c6(0x1f6feb),
    selection_bg: c8(0x1f6febb3),
    overlay_backdrop: c8(0x21283066),
    shadow_color: c6(0x010409),
};

static DARK_ACTIVE: AtomicBool = AtomicBool::new(false);
/// Set by `apply`: Muslin screens read opencodepers-ui tokens from then on.
static USE_KIT: AtomicBool = AtomicBool::new(false);
static KIT_LIGHT: OnceLock<Palette> = OnceLock::new();
static KIT_DARK: OnceLock<Palette> = OnceLock::new();

fn kit_theme(mode: opencodepers_ui::Mode) -> opencodepers_ui::Theme {
    opencodepers_ui::Theme::new(
        opencodepers_ui::MUSLIN,
        mode,
        opencodepers_ui::Density::Compact,
    )
}

/// Map opencodepers-ui tokens onto Muslin's semantic palette. Every fill and text colour in
/// Muslin's screens comes from the kit after `apply`.
fn mix32(a: Color32, b: Color32, t: f32) -> Color32 {
    let f = |x: u8, y: u8| (x as f32 + (y as f32 - x as f32) * t).round() as u8;
    Color32::from_rgb(f(a.r(), b.r()), f(a.g(), b.g()), f(a.b(), b.b()))
}

fn from_kit(k: &opencodepers_ui::Palette) -> Palette {
    // Kit `danger_text()` reaches 4.5:1 on panel surfaces; Muslin also paints danger text on
    // the canvas and on the control fill. Darken on light, lighten on dark, to reach AA there.
    let dark = k.surface.r() < 128;
    let danger_text = if dark {
        mix32(k.danger_text(), Color32::WHITE, 0.45)
    } else {
        mix32(k.danger, Color32::BLACK, 0.14)
    };
    Palette {
        fg_default: k.text,
        fg_muted: k.text_muted,
        fg_disabled: k.text_faint,
        fg_on_emphasis: k.on_accent,
        fg_on_danger: k.on_danger,
        fg_accent: k.accent_text,
        fg_success: k.accent_text,
        fg_attention: k.accent_text,
        fg_danger: danger_text,
        bg_default: k.canvas,
        bg_muted: k.surface,
        bg_inset: k.well,
        bg_disabled: k.control,
        bg_neutral_muted: k.control,
        bg_accent_muted: k.accent_soft,
        bg_accent_emphasis: k.accent,
        bg_success_muted: k.accent_soft,
        bg_danger_muted: k.accent_soft,
        bg_attention_muted: k.accent_soft,
        bg_success_emphasis: k.accent,
        bg_danger_emphasis: k.danger,
        border_default: k.border,
        border_muted: k.border,
        border_emphasis: k.border_strong,
        border_disabled: k.border,
        border_accent_muted: k.accent,
        border_danger_muted: k.danger,
        border_attention_muted: k.border_strong,
        control_bg_rest: k.control,
        control_bg_hover: k.control_hover,
        control_bg_active: k.control_active,
        control_checked: k.accent,
        control_checked_hover: k.accent_hover,
        control_checked_active: k.accent_active,
        button_primary_hover: k.accent_hover,
        button_primary_active: k.accent_active,
        button_primary_border: k.border_strong,
        button_danger_hover: k.danger_hover,
        button_danger_active: k.danger_active,
        focus_outline: k.accent_text,
        selection_bg: k.accent_soft,
        overlay_backdrop: Color32::from_rgba_unmultiplied(
            k.canvas.r(),
            k.canvas.g(),
            k.canvas.b(),
            0x66,
        ),
        shadow_color: k.canvas,
    }
}

pub fn palette() -> &'static Palette {
    if USE_KIT.load(Ordering::Relaxed) {
        if DARK_ACTIVE.load(Ordering::Relaxed) {
            KIT_DARK.get_or_init(|| from_kit(&kit_theme(opencodepers_ui::Mode::Dark).palette))
        } else {
            KIT_LIGHT.get_or_init(|| from_kit(&kit_theme(opencodepers_ui::Mode::Light).palette))
        }
    } else if DARK_ACTIVE.load(Ordering::Relaxed) {
        &DARK
    } else {
        &LIGHT
    }
}

pub fn is_dark() -> bool {
    DARK_ACTIVE.load(Ordering::Relaxed)
}

// Semantic accessors used across the editor.
pub fn bg() -> Color32 {
    palette().bg_default
}
pub fn surface() -> Color32 {
    palette().bg_muted
}
pub fn surface_2() -> Color32 {
    palette().bg_default
}
pub fn surface_3() -> Color32 {
    palette().control_bg_active
}
pub fn line() -> Color32 {
    palette().border_default
}
pub fn line_strong() -> Color32 {
    palette().border_emphasis
}
pub fn text() -> Color32 {
    palette().fg_default
}
pub fn muted() -> Color32 {
    palette().fg_muted
}
pub fn faint() -> Color32 {
    palette().fg_muted
}
pub fn brand() -> Color32 {
    palette().bg_accent_emphasis
}
pub fn on_brand() -> Color32 {
    palette().fg_on_emphasis
}
pub fn success() -> Color32 {
    palette().fg_success
}
pub fn warning() -> Color32 {
    palette().fg_attention
}
pub fn danger() -> Color32 {
    palette().fg_danger
}
pub fn info() -> Color32 {
    palette().fg_accent
}
pub fn overlay_backdrop() -> Color32 {
    palette().overlay_backdrop
}

pub fn alpha(color: Color32, a: u8) -> Color32 {
    Color32::from_rgba_unmultiplied(color.r(), color.g(), color.b(), a)
}

// ---------------------------------------------------------------------------------------------
// Theme mode and preference.
// ---------------------------------------------------------------------------------------------

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum ThemeMode {
    #[default]
    System,
    Light,
    Dark,
}

impl ThemeMode {
    pub const ALL: [ThemeMode; 3] = [ThemeMode::System, ThemeMode::Light, ThemeMode::Dark];

    pub fn label(self) -> &'static str {
        match self {
            ThemeMode::System => "System",
            ThemeMode::Light => "Light",
            ThemeMode::Dark => "Dark",
        }
    }

    pub fn hint(self) -> &'static str {
        match self {
            ThemeMode::System => "Follow the operating system light or dark setting",
            ThemeMode::Light => "Always use the Primer light theme",
            ThemeMode::Dark => "Always use the Primer dark theme",
        }
    }

    pub fn parse(value: &str) -> Option<ThemeMode> {
        match value.trim().to_ascii_lowercase().as_str() {
            "system" | "auto" => Some(ThemeMode::System),
            "light" => Some(ThemeMode::Light),
            "dark" => Some(ThemeMode::Dark),
            _ => None,
        }
    }
}

/// Resolve a theme preference to `true` for dark. `System` follows the OS value and falls
/// back to light when the platform does not report a preference.
pub fn resolve_dark(mode: ThemeMode, system_dark: Option<bool>) -> bool {
    match mode {
        ThemeMode::Light => false,
        ThemeMode::Dark => true,
        ThemeMode::System => system_dark.unwrap_or(false),
    }
}

fn ui_pref_path() -> Option<PathBuf> {
    let home = std::env::var_os("HOME").or_else(|| std::env::var_os("USERPROFILE"))?;
    Some(PathBuf::from(home).join(".muslin").join("ui-theme"))
}

/// Load the saved theme preference. Defaults to `System`.
pub fn load_theme_preference() -> ThemeMode {
    ui_pref_path()
        .and_then(|path| std::fs::read_to_string(path).ok())
        .and_then(|text| ThemeMode::parse(&text))
        .unwrap_or(ThemeMode::System)
}

/// Save the theme preference for the next launch.
pub fn save_theme_preference(mode: ThemeMode) {
    let Some(path) = ui_pref_path() else {
        return;
    };
    if let Some(parent) = path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    let _ = std::fs::write(path, format!("{}\n", mode.label().to_lowercase()));
}

// ---------------------------------------------------------------------------------------------
// Style installation.
// ---------------------------------------------------------------------------------------------

fn shadow(offset: [i8; 2], blur: u8, color: Color32) -> Shadow {
    Shadow {
        offset,
        blur,
        spread: 0,
        color,
    }
}

/// Primer visuals for the chosen theme.
pub fn visuals(dark: bool) -> egui::Visuals {
    let p = if dark { &DARK } else { &LIGHT };
    let mut v = if dark {
        egui::Visuals::dark()
    } else {
        egui::Visuals::light()
    };
    v.dark_mode = dark;
    v.panel_fill = p.bg_default;
    v.window_fill = p.bg_default;
    v.faint_bg_color = p.bg_muted;
    v.extreme_bg_color = p.bg_default;
    v.override_text_color = Some(p.fg_default);
    v.hyperlink_color = p.fg_accent;
    v.warn_fg_color = p.fg_attention;
    v.error_fg_color = p.fg_danger;
    v.window_stroke = Stroke::new(BORDER_DEFAULT, p.border_default);
    v.window_corner_radius = CornerRadius::same(RADIUS_LARGE as u8);
    v.menu_corner_radius = CornerRadius::same(RADIUS_DEFAULT as u8);
    v.window_shadow = shadow([0, 8], 24, alpha(p.shadow_color, 60));
    v.popup_shadow = shadow([0, 4], 16, alpha(p.shadow_color, 50));
    v.selection.bg_fill = p.selection_bg;
    v.selection.stroke = Stroke::new(1.0_f32, p.focus_outline);

    v.widgets.noninteractive.bg_fill = p.bg_muted;
    v.widgets.noninteractive.weak_bg_fill = p.bg_muted;
    v.widgets.noninteractive.bg_stroke = Stroke::new(BORDER_DEFAULT, p.border_default);
    v.widgets.noninteractive.fg_stroke = Stroke::new(1.0_f32, p.fg_muted);
    v.widgets.noninteractive.corner_radius = CornerRadius::same(RADIUS_DEFAULT as u8);

    v.widgets.inactive.bg_fill = p.control_bg_rest;
    v.widgets.inactive.weak_bg_fill = p.control_bg_rest;
    v.widgets.inactive.bg_stroke = Stroke::new(BORDER_DEFAULT, p.border_default);
    v.widgets.inactive.fg_stroke = Stroke::new(1.0_f32, p.fg_default);
    v.widgets.inactive.corner_radius = CornerRadius::same(RADIUS_DEFAULT as u8);
    v.widgets.inactive.expansion = 0.0;

    v.widgets.hovered.bg_fill = p.control_bg_hover;
    v.widgets.hovered.weak_bg_fill = p.control_bg_hover;
    v.widgets.hovered.bg_stroke = Stroke::new(BORDER_DEFAULT, p.border_default);
    v.widgets.hovered.fg_stroke = Stroke::new(1.0_f32, p.fg_default);
    v.widgets.hovered.corner_radius = CornerRadius::same(RADIUS_DEFAULT as u8);
    v.widgets.hovered.expansion = 0.0;

    v.widgets.active.bg_fill = p.control_bg_active;
    v.widgets.active.weak_bg_fill = p.control_bg_active;
    v.widgets.active.bg_stroke = Stroke::new(BORDER_DEFAULT, p.border_emphasis);
    v.widgets.active.fg_stroke = Stroke::new(1.0_f32, p.fg_default);
    v.widgets.active.corner_radius = CornerRadius::same(RADIUS_DEFAULT as u8);
    v.widgets.active.expansion = 0.0;

    v.widgets.open.bg_fill = p.control_bg_hover;
    v.widgets.open.weak_bg_fill = p.control_bg_hover;
    v.widgets.open.bg_stroke = Stroke::new(BORDER_DEFAULT, p.border_default);
    v.widgets.open.fg_stroke = Stroke::new(1.0_f32, p.fg_default);
    v.widgets.open.corner_radius = CornerRadius::same(RADIUS_DEFAULT as u8);
    v.widgets.open.expansion = 0.0;
    v
}

fn install_fonts(ctx: &egui::Context) {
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
}

#[derive(Clone, Copy, PartialEq, Eq)]
struct StyleKey {
    mode: ThemeMode,
    system_dark: bool,
}

/// Per-context key of the last Primer style that was installed on this egui context. The key
/// lives in the context's own temp data, not in a process-global, so a second egui context in
/// the same process (for example a window snapshot test) also receives the Primer style.
fn last_style_id() -> egui::Id {
    egui::Id::unique("muslin-primer-style-key")
}

/// Resolve the active theme from `mode` and the operating system, then install Primer
/// visuals, spacing and the type scale on the context. Cheap to call every frame.
pub fn apply(ctx: &egui::Context, mode: ThemeMode) {
    let system_dark = ctx.system_theme() == Some(egui::Theme::Dark);
    let key = StyleKey { mode, system_dark };
    if ctx.data(|data| data.get_temp::<StyleKey>(last_style_id())) == Some(key) {
        return;
    }
    ctx.data_mut(|data| data.insert_temp(last_style_id(), key));
    let dark = resolve_dark(mode, Some(system_dark));
    DARK_ACTIVE.store(dark, Ordering::Relaxed);
    let theme = if dark {
        egui::Theme::Dark
    } else {
        egui::Theme::Light
    };
    // Adopt opencodepers-ui (v0.2.0, pinned): install the kit theme (tokens, density, fonts and
    // egui widget restyling), then map Muslin's semantic colours onto the kit palette.
    let kit = kit_theme(if dark {
        opencodepers_ui::Mode::Dark
    } else {
        opencodepers_ui::Mode::Light
    });
    opencodepers_ui::install(ctx, &kit);
    USE_KIT.store(true, Ordering::Relaxed);
    let metrics = kit.metrics;
    ctx.set_theme(theme);
    let mut style = (*ctx.style_of(theme)).clone();
    style.visuals = visuals(dark);
    style.spacing.item_spacing = Vec2::new(SPACE_SM, 6.0);
    style.spacing.button_padding = Vec2::new(metrics.pad, 6.0);
    style.spacing.window_margin = Margin::same(SPACE_LG as i8);
    style.spacing.menu_margin = Margin::same(SPACE_XS as i8);
    style.spacing.icon_width = metrics.icon;
    style.spacing.icon_width_inner = 12.0;
    style.spacing.icon_spacing = metrics.gap;
    style.spacing.interact_size = Vec2::new(40.0, metrics.control);
    style.spacing.combo_width = 140.0;
    style.spacing.slider_width = 120.0;
    style.spacing.text_edit_width = 200.0;
    style.spacing.scroll.bar_width = 8.0;
    style.spacing.scroll.floating = true;
    style.text_styles.insert(
        TextStyle::Heading,
        FontId::new(TEXT_TITLE_MEDIUM, FontFamily::Proportional),
    );
    style.text_styles.insert(
        TextStyle::Body,
        FontId::new(TEXT_BODY_MEDIUM, FontFamily::Proportional),
    );
    style.text_styles.insert(
        TextStyle::Button,
        FontId::new(TEXT_BODY_MEDIUM, FontFamily::Proportional),
    );
    style.text_styles.insert(
        TextStyle::Small,
        FontId::new(TEXT_CAPTION, FontFamily::Proportional),
    );
    style.text_styles.insert(
        TextStyle::Monospace,
        FontId::new(TEXT_CODE_BLOCK, FontFamily::Monospace),
    );
    ctx.set_style_of(theme, style);
}

/// Install bundled fonts and the initial Primer style.
pub fn setup(ctx: &egui::Context, mode: ThemeMode) {
    install_fonts(ctx);
    apply(ctx, mode);
}

// ---------------------------------------------------------------------------------------------
// Shared components.
// ---------------------------------------------------------------------------------------------

/// Primer brand mark for Muslin: accent circle split by a horizontal gap.
pub fn draw_mark(painter: &Painter, center: egui::Pos2, radius: f32) {
    painter.circle_filled(center, radius, brand());
    painter.rect_filled(
        Rect::from_center_size(center, Vec2::new(radius * 2.2, radius * 0.34)),
        0.0,
        bg(),
    );
}

/// Primer icon button (32 x 32, 16 px octicon, 6 px radius, tooltip).
pub fn icon_button(
    ui: &mut Ui,
    icon: &str,
    tooltip: &str,
    active: bool,
    enabled: bool,
) -> Response {
    let size = Vec2::splat(CONTROL_MEDIUM);
    let (rect, response) = ui.allocate_exact_size(size, Sense::click());
    let p = palette();
    let hovered = response.hovered() && enabled;
    let pressed = response.is_pointer_button_down_on() && enabled;
    let painter = ui.painter();
    let radius = CornerRadius::same(RADIUS_DEFAULT as u8);
    if active {
        painter.rect_filled(rect, radius, p.bg_accent_muted);
        painter.rect_stroke(
            rect,
            radius,
            Stroke::new(BORDER_DEFAULT, p.border_accent_muted),
            StrokeKind::Inside,
        );
    } else if pressed {
        painter.rect_filled(rect, radius, p.control_bg_active);
    } else if hovered {
        painter.rect_filled(rect, radius, p.bg_neutral_muted);
    }
    if response.has_focus() {
        painter.rect_stroke(
            rect.expand(1.0),
            CornerRadius::same(RADIUS_DEFAULT as u8 + 1),
            Stroke::new(2.0_f32, p.focus_outline),
            StrokeKind::Outside,
        );
    }
    let color = if !enabled {
        p.fg_disabled
    } else if active {
        p.fg_accent
    } else if hovered || pressed {
        p.fg_default
    } else {
        p.fg_muted
    };
    draw_icon(painter, rect.shrink(8.0), icon, color, 1.5);
    if response.hovered() && !tooltip.is_empty() {
        response.on_hover_text(tooltip)
    } else {
        response
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum ButtonKind {
    Default,
    Primary,
    Danger,
}

fn button_colors(
    kind: ButtonKind,
    enabled: bool,
    hovered: bool,
    pressed: bool,
) -> (Color32, Color32, Color32) {
    let p = palette();
    if !enabled {
        return (p.bg_disabled, p.fg_disabled, p.border_disabled);
    }
    match kind {
        ButtonKind::Primary => {
            let fill = if pressed {
                p.button_primary_active
            } else if hovered {
                p.button_primary_hover
            } else {
                p.bg_success_emphasis
            };
            (fill, p.fg_on_emphasis, p.button_primary_border)
        }
        ButtonKind::Danger => {
            if pressed || hovered {
                let fill = if pressed {
                    p.button_danger_active
                } else {
                    p.button_danger_hover
                };
                (fill, p.fg_on_danger, p.button_primary_border)
            } else {
                (p.control_bg_rest, p.fg_danger, p.border_default)
            }
        }
        ButtonKind::Default => {
            let fill = if pressed {
                p.control_bg_active
            } else if hovered {
                p.control_bg_hover
            } else {
                p.control_bg_rest
            };
            (fill, p.fg_default, p.border_default)
        }
    }
}

fn paint_button(ui: &mut Ui, icon: &str, label: &str, kind: ButtonKind, enabled: bool) -> Response {
    let font = FontId::new(TEXT_BODY_MEDIUM, FontFamily::Proportional);
    let galley = ui
        .painter()
        .layout_no_wrap(label.to_owned(), font.clone(), text());
    let pad = SPACE_MD;
    let icon_w = 16.0;
    let gap = SPACE_SM;
    let width = if icon.is_empty() {
        galley.size().x + pad * 2.0
    } else {
        pad + icon_w + gap + galley.size().x + pad
    };
    let (rect, response) = ui.allocate_exact_size(Vec2::new(width, CONTROL_MEDIUM), Sense::click());
    if !enabled {
        ui.ctx().set_cursor_icon(CursorIcon::Default);
    }
    let hovered = response.hovered() && enabled;
    let pressed = response.is_pointer_button_down_on() && enabled;
    let (fill, fg, border) = button_colors(kind, enabled, hovered, pressed);
    let painter = ui.painter();
    let radius = CornerRadius::same(RADIUS_DEFAULT as u8);
    painter.rect_filled(rect, radius, fill);
    painter.rect_stroke(
        rect,
        radius,
        Stroke::new(BORDER_DEFAULT, border),
        StrokeKind::Inside,
    );
    if response.has_focus() {
        painter.rect_stroke(
            rect.expand(1.0),
            CornerRadius::same(RADIUS_DEFAULT as u8 + 1),
            Stroke::new(2.0_f32, palette().focus_outline),
            StrokeKind::Outside,
        );
    }
    let mut text_left = rect.left() + pad;
    if !icon.is_empty() {
        let icon_rect = Rect::from_center_size(
            egui::pos2(rect.left() + pad + icon_w * 0.5, rect.center().y),
            Vec2::splat(icon_w),
        );
        draw_icon(painter, icon_rect, icon, fg, 1.5);
        text_left += icon_w + gap;
    }
    painter.text(
        egui::pos2(text_left, rect.center().y),
        Align2::LEFT_CENTER,
        label,
        font,
        fg,
    );
    response
}

/// Primer default or primary button with an octicon and label.
pub fn action_button(
    ui: &mut Ui,
    icon: &str,
    label: &str,
    primary: bool,
    enabled: bool,
) -> Response {
    paint_button(
        ui,
        icon,
        label,
        if primary {
            ButtonKind::Primary
        } else {
            ButtonKind::Default
        },
        enabled,
    )
}

/// Primer danger button (red text, red fill on hover) with an octicon and label.
pub fn danger_button(ui: &mut Ui, icon: &str, label: &str, enabled: bool) -> Response {
    paint_button(ui, icon, label, ButtonKind::Danger, enabled)
}

/// Primer `Label` / counter style pill.
pub fn pill(ui: &mut Ui, text: &str, color: Color32) -> Response {
    let font = FontId::new(TEXT_CAPTION, FontFamily::Proportional);
    let galley = ui
        .painter()
        .layout_no_wrap(text.to_owned(), font.clone(), color);
    let size = Vec2::new(galley.size().x + 14.0, 20.0);
    let (rect, response) = ui.allocate_exact_size(size, Sense::hover());
    let radius = CornerRadius::same(10);
    ui.painter().rect_filled(rect, radius, alpha(color, 26));
    ui.painter().rect_stroke(
        rect,
        radius,
        Stroke::new(BORDER_DEFAULT, alpha(color, 90)),
        StrokeKind::Inside,
    );
    ui.painter()
        .text(rect.center(), Align2::CENTER_CENTER, text, font, color);
    response
}

/// Primer section heading (caption scale, semibold, muted foreground).
pub fn section_label(ui: &mut Ui, text: &str) {
    ui.label(
        egui::RichText::new(text.to_uppercase())
            .size(TEXT_CAPTION)
            .color(muted())
            .strong(),
    );
}

/// Primer checkbox: 16 px box, 4 px radius, accent fill with a white octicon check.
pub fn checkbox(ui: &mut Ui, checked: &mut bool, label: &str) -> Response {
    let font = FontId::new(TEXT_CAPTION, FontFamily::Proportional);
    let galley = ui
        .painter()
        .layout_no_wrap(label.to_owned(), font.clone(), text());
    let width = ui
        .available_width()
        .min(16.0 + SPACE_SM + galley.size().x + 2.0);
    let height = 22.0;
    let (rect, mut response) =
        ui.allocate_exact_size(Vec2::new(width.max(16.0), height), Sense::click());
    if response.clicked() {
        *checked = !*checked;
        response.mark_changed();
    }
    let p = palette();
    let hovered = response.hovered();
    let box_rect = Rect::from_min_size(
        egui::pos2(rect.left(), rect.center().y - 8.0),
        Vec2::splat(16.0),
    );
    let radius = CornerRadius::same(4);
    let painter = ui.painter();
    if *checked {
        let fill = if response.is_pointer_button_down_on() {
            p.control_checked_active
        } else if hovered {
            p.control_checked_hover
        } else {
            p.control_checked
        };
        painter.rect_filled(box_rect, radius, fill);
        painter.rect_stroke(
            box_rect,
            radius,
            Stroke::new(BORDER_DEFAULT, p.control_checked),
            StrokeKind::Inside,
        );
        draw_icon(
            painter,
            box_rect.shrink(2.0),
            "check",
            p.fg_on_emphasis,
            1.5,
        );
    } else {
        painter.rect_filled(box_rect, radius, p.bg_default);
        painter.rect_stroke(
            box_rect,
            radius,
            Stroke::new(
                1.0_f32,
                if hovered {
                    p.fg_accent
                } else {
                    p.border_emphasis
                },
            ),
            StrokeKind::Inside,
        );
    }
    if response.has_focus() {
        painter.rect_stroke(
            box_rect.expand(1.5),
            CornerRadius::same(5),
            Stroke::new(2.0_f32, p.focus_outline),
            StrokeKind::Outside,
        );
    }
    painter.text(
        egui::pos2(rect.left() + 16.0 + SPACE_SM, rect.center().y),
        Align2::LEFT_CENTER,
        label,
        font,
        p.fg_default,
    );
    response
}

/// Primer slider: label, 4 px rail with accent fill, circular handle and monospace readout.
pub fn slider(
    ui: &mut Ui,
    value: &mut f64,
    range: std::ops::RangeInclusive<f64>,
    label: &str,
    decimals: usize,
) -> Response {
    let p = palette();
    let width = ui.available_width();
    let height = 26.0;
    let (rect, mut response) =
        ui.allocate_exact_size(Vec2::new(width, height), Sense::click_and_drag());
    let min = *range.start();
    let max = *range.end();
    let span = (max - min).max(1e-9);
    let before = *value;
    if response.dragged() || response.clicked() {
        if let Some(pos) = response.interact_pointer_pos() {
            let track = slider_track(rect, label);
            let frac = ((pos.x - track.left()) / track.width().max(1.0)).clamp(0.0, 1.0) as f64;
            *value = min + frac * span;
            if (*value - before).abs() > 1e-9 {
                response.mark_changed();
            }
        }
    }
    if response.changed() {
        ui.ctx().request_repaint();
    }
    let painter = ui.painter();
    painter.text(
        egui::pos2(rect.left(), rect.center().y),
        Align2::LEFT_CENTER,
        label,
        FontId::new(TEXT_CAPTION, FontFamily::Proportional),
        p.fg_muted,
    );
    let track = slider_track(rect, label);
    let rail_h = 4.0;
    let rail = Rect::from_min_max(
        egui::pos2(track.left(), track.center().y - rail_h * 0.5),
        egui::pos2(track.right(), track.center().y + rail_h * 0.5),
    );
    let radius = CornerRadius::same(2);
    painter.rect_filled(rail, radius, p.bg_neutral_muted);
    let frac = ((*value - min) / span).clamp(0.0, 1.0) as f32;
    let knob_x = rail.left() + frac * rail.width();
    painter.rect_filled(
        Rect::from_min_max(
            rail.min,
            egui::pos2(knob_x.max(rail.left() + 2.0), rail.max.y),
        ),
        radius,
        p.bg_accent_emphasis,
    );
    let knob_fill = if response.is_pointer_button_down_on() {
        p.control_checked_active
    } else if response.hovered() || response.dragged() {
        p.control_checked_hover
    } else {
        p.control_checked
    };
    painter.circle_filled(egui::pos2(knob_x, track.center().y), 6.5, p.bg_default);
    painter.circle_stroke(
        egui::pos2(knob_x, track.center().y),
        6.5,
        Stroke::new(2.0_f32, knob_fill),
    );
    if response.has_focus() {
        painter.circle_stroke(
            egui::pos2(knob_x, track.center().y),
            8.5,
            Stroke::new(2.0_f32, p.focus_outline),
        );
    }
    painter.text(
        egui::pos2(rect.right(), rect.center().y),
        Align2::RIGHT_CENTER,
        format!("{value:.decimals$}"),
        FontId::new(TEXT_CAPTION, FontFamily::Monospace),
        p.fg_default,
    );
    response
}

fn slider_track(rect: Rect, _label: &str) -> Rect {
    let left = rect.left() + 92.0;
    let right = rect.right() - 48.0;
    Rect::from_min_max(
        egui::pos2(left, rect.top()),
        egui::pos2(right.max(left + 20.0), rect.bottom()),
    )
}

/// Primer segmented control for a small exclusive choice (for example the theme mode).
/// Returns the newly picked option when the user clicks a different segment.
pub fn segmented<T: Copy + PartialEq>(
    ui: &mut Ui,
    options: &[(T, &str)],
    selected: T,
) -> Option<T> {
    let p = palette();
    let height = CONTROL_SMALL;
    let font = FontId::new(TEXT_CAPTION, FontFamily::Proportional);
    let widths: Vec<f32> = options
        .iter()
        .map(|(_, label)| {
            ui.painter()
                .layout_no_wrap((*label).to_owned(), font.clone(), p.fg_default)
                .size()
                .x
                + 20.0
        })
        .collect();
    let total: f32 = widths.iter().sum();
    let (rect, _) = ui.allocate_exact_size(Vec2::new(total, height), Sense::hover());
    let radius = CornerRadius::same(RADIUS_DEFAULT as u8);
    ui.painter().rect_filled(rect, radius, p.bg_neutral_muted);
    let mut x = rect.left();
    let mut picked = None;
    for ((value, label), width) in options.iter().zip(widths.iter()) {
        let seg = Rect::from_min_size(egui::pos2(x, rect.top()), Vec2::new(*width, height));
        let id = ui.scope_id().with(("segmented", label));
        let response = ui.interact(seg, id, Sense::click());
        let is_selected = *value == selected;
        if is_selected {
            ui.painter().rect_filled(seg, radius, p.bg_default);
            ui.painter().rect_stroke(
                seg,
                radius,
                Stroke::new(BORDER_DEFAULT, p.border_default),
                StrokeKind::Inside,
            );
        } else if response.hovered() {
            ui.painter().rect_filled(
                seg.shrink(1.0),
                CornerRadius::same(RADIUS_SMALL as u8),
                p.bg_neutral_muted,
            );
        }
        if response.has_focus() {
            ui.painter().rect_stroke(
                seg.expand(1.0),
                CornerRadius::same(RADIUS_DEFAULT as u8),
                Stroke::new(2.0_f32, p.focus_outline),
                StrokeKind::Outside,
            );
        }
        ui.painter().text(
            seg.center(),
            Align2::CENTER_CENTER,
            *label,
            font.clone(),
            if is_selected {
                p.fg_default
            } else {
                p.fg_muted
            },
        );
        if response.clicked() && !is_selected {
            picked = Some(*value);
        }
        x += *width;
    }
    picked
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn theme_mode_parses_and_resolves() {
        assert_eq!(ThemeMode::parse("system"), Some(ThemeMode::System));
        assert_eq!(ThemeMode::parse("LIGHT"), Some(ThemeMode::Light));
        assert_eq!(ThemeMode::parse("dark"), Some(ThemeMode::Dark));
        assert_eq!(ThemeMode::parse("blue"), None);
        assert!(resolve_dark(ThemeMode::System, Some(true)));
        assert!(!resolve_dark(ThemeMode::System, Some(false)));
        assert!(!resolve_dark(ThemeMode::System, None));
        assert!(!resolve_dark(ThemeMode::Light, Some(true)));
        assert!(resolve_dark(ThemeMode::Dark, Some(false)));
    }

    #[test]
    fn primer_roles_are_legible_and_theme_specific() {
        for p in [&LIGHT, &DARK] {
            let lum = |c: Color32| {
                let f = |v: u8| {
                    let s = v as f32 / 255.0;
                    if s <= 0.03928 {
                        s / 12.92
                    } else {
                        ((s + 0.055) / 1.055).powf(2.4)
                    }
                };
                0.2126 * f(c.r()) + 0.7152 * f(c.g()) + 0.0722 * f(c.b())
            };
            let contrast = |a: Color32, b: Color32| {
                let (la, lb) = (lum(a), lum(b));
                (la.max(lb) + 0.05) / (la.min(lb) + 0.05)
            };
            assert!(contrast(p.fg_default, p.bg_default) >= 7.0);
            assert!(contrast(p.fg_muted, p.bg_default) >= 4.5);
            assert!(contrast(p.fg_muted, p.bg_muted) >= 4.5);
            assert!(contrast(p.fg_danger, p.bg_default) >= 4.5);
            assert!(contrast(p.fg_accent, p.bg_default) >= 4.5);
            assert!(contrast(p.fg_on_emphasis, p.bg_success_emphasis) >= 3.0);
        }
        assert_ne!(LIGHT.bg_default, DARK.bg_default);
        assert_eq!(LIGHT.fg_default, c6(0x1f2328));
        assert_eq!(DARK.bg_default, c6(0x0d1117));
    }

    fn wcag_lum(c: Color32) -> f64 {
        let f = |v: u8| {
            let s = v as f64 / 255.0;
            if s <= 0.03928 {
                s / 12.92
            } else {
                ((s + 0.055) / 1.055).powf(2.4)
            }
        };
        0.2126 * f(c.r()) + 0.7152 * f(c.g()) + 0.0722 * f(c.b())
    }

    fn wcag_ratio(a: Color32, b: Color32) -> f64 {
        let (x, y) = (wcag_lum(a), wcag_lum(b));
        (x.max(y) + 0.05) / (x.min(y) + 0.05)
    }

    fn audit_pairs(p: &Palette) -> Vec<(&'static str, Color32, Color32, f64)> {
        vec![
            ("body text on canvas", p.fg_default, p.bg_default, 4.5),
            ("body text on surface", p.fg_default, p.bg_muted, 4.5),
            ("muted text on canvas", p.fg_muted, p.bg_default, 4.5),
            ("muted text on surface", p.fg_muted, p.bg_muted, 4.5),
            ("body text on control", p.fg_default, p.control_bg_rest, 4.5),
            ("muted text on control", p.fg_muted, p.control_bg_rest, 4.5),
            ("accent text on canvas", p.fg_accent, p.bg_default, 4.5),
            ("accent text on surface", p.fg_accent, p.bg_muted, 4.5),
            ("danger text on canvas", p.fg_danger, p.bg_default, 4.5),
            ("danger text on surface", p.fg_danger, p.bg_muted, 4.5),
            (
                "danger text on control",
                p.fg_danger,
                p.control_bg_rest,
                4.5,
            ),
            (
                "white on primary",
                p.fg_on_emphasis,
                p.bg_success_emphasis,
                4.5,
            ),
            (
                "white on primary hover",
                p.fg_on_emphasis,
                p.button_primary_hover,
                4.5,
            ),
            (
                "white on primary active",
                p.fg_on_emphasis,
                p.button_primary_active,
                4.5,
            ),
            ("white on danger", p.fg_on_danger, p.bg_danger_emphasis, 4.5),
            (
                "white on danger hover",
                p.fg_on_danger,
                p.button_danger_hover,
                4.5,
            ),
            (
                "white on danger active",
                p.fg_on_danger,
                p.button_danger_active,
                4.5,
            ),
            (
                "focus ring on canvas (UI)",
                p.focus_outline,
                p.bg_default,
                3.0,
            ),
            (
                "focus ring on surface (UI)",
                p.focus_outline,
                p.bg_muted,
                3.0,
            ),
            (
                "strong border on canvas (UI)",
                p.border_emphasis,
                p.bg_default,
                3.0,
            ),
            (
                "strong border on surface (UI)",
                p.border_emphasis,
                p.bg_muted,
                3.0,
            ),
        ]
    }

    #[test]
    fn ui_kit_wcag_audit_before_and_after() {
        let mut before_below = Vec::new();
        for (mode, p) in [("light", &LIGHT), ("dark", &DARK)] {
            for (label, fg, bg, min) in audit_pairs(p) {
                let r = wcag_ratio(fg, bg);
                println!("BEFORE {mode} {label}: {r:.2}:1 (min {min})");
                if r < min {
                    before_below.push(format!("{mode} {label} {r:.2}:1"));
                }
            }
        }
        println!("BEFORE below AA: {}", before_below.join("; "));
        let mut after_below = Vec::new();
        for (mode, m) in [
            ("light", opencodepers_ui::Mode::Light),
            ("dark", opencodepers_ui::Mode::Dark),
        ] {
            let kit = kit_theme(m);
            let p = from_kit(&kit.palette);
            println!(
                "AFTER {mode} tokens: canvas={:?} surface={:?} control={:?} accent={:?} text={:?} muted={:?} danger={:?} metrics.control={:.1} pad={:.1} gap={:.1}",
                p.bg_default, p.bg_muted, p.control_bg_rest, p.bg_accent_emphasis, p.fg_default, p.fg_muted, p.fg_danger, kit.metrics.control, kit.metrics.pad, kit.metrics.gap
            );
            for (label, fg, bg, min) in audit_pairs(&p) {
                let r = wcag_ratio(fg, bg);
                println!("AFTER {mode} {label}: {r:.2}:1 (min {min})");
                if r < min {
                    after_below.push(format!("{mode} {label} {r:.2}:1"));
                }
            }
        }
        println!("BEFORE controls: egui interact_size.y=32.0 (CONTROL_MEDIUM), small=28.0, custom buttons height=32.0");
        let ctx = egui::Context::default();
        apply(&ctx, ThemeMode::Dark);
        let dark = ctx.style_of(egui::Theme::Dark).spacing.clone();
        apply(&ctx, ThemeMode::Light);
        let light = ctx.style_of(egui::Theme::Light).spacing.clone();
        println!(
            "AFTER controls: egui interact_size=({:.0} x {:.0}) pad=({:.0}, {:.0}) small button height 32.0 (paint_button), kit Compact control=26.0",
            dark.interact_size.x, dark.interact_size.y, dark.button_padding.x, dark.button_padding.y
        );
        assert_eq!(
            dark.interact_size.y, 26.0,
            "egui control height follows kit Density::Compact metrics.control"
        );
        assert_eq!(light.interact_size.y, 26.0);
        assert!(
            dark.interact_size.y >= 24.0 && CONTROL_SMALL >= 24.0,
            "controls reach WCAG 2.5.8 AA target size 24 px"
        );
        assert_eq!(
            palette().bg_default,
            from_kit(&kit_theme(opencodepers_ui::Mode::Light).palette).bg_default,
            "screens read kit tokens after apply"
        );
        assert!(
            after_below.is_empty(),
            "after adoption, pairs below WCAG AA: {}",
            after_below.join("; ")
        );
    }
}
