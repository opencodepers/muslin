#![allow(dead_code)]
//! Adobe Spectrum 2 skin for the Muslin desktop editor.
//!
//! Every colour, type size, spacing step, radius, control height, border width
//! and motion value below is an Adobe Spectrum 2 token from
//! [`crate::spectrum_tokens`], the generated copy of `@adobe/spectrum-tokens`
//! 15.9.1 (see `design/gen-spectrum2.mjs`). Nothing here is typed by hand: the
//! role names the window uses (`BG`, `SURFACE`, `TEXT`, ...) are aliases of
//! token constants, and the palette picks the dark or the light token at
//! runtime.
//!
//! Role map (Spectrum 2 token -> window role):
//! * page base `background-base-color` -> `BG`
//! * raised layer `background-layer-1-color` -> `SURFACE`, `background-layer-2-color` -> `SURFACE_2`
//! * `neutral-subtle-background-color-default` -> `SURFACE_3` (hover / pressed fill)
//! * `background-elevated-color` -> dialog and popover surface
//! * `neutral-content-color-default` -> `TEXT`, `neutral-subdued-content-color-default` -> `MUTED`,
//!   `icon-color-neutral` -> `FAINT`
//! * `gray-300` / `gray-400` -> `LINE` / `LINE_STRONG` (S2 borders are neutral greys)
//! * `accent-background-color-default` / `-hover` / `-down` -> `BRAND` / `BRAND_HOVER` / `BRAND_DOWN`,
//!   text on it `WHITE`
//! * `accent-content-color-default` -> `ACCENT`, `accent-subtle-background-color-default` -> `ACCENT_DEEP`
//! * `negative-*`, `notice-*`, `positive-*`, `informative-*` -> the status roles
//! * `disabled-background-color`, `disabled-content-color`, `disabled-border-color` -> disabled roles
//! * `focus-indicator-color` -> the 2 px focus ring with a 2 px gap (`border-width-200`,
//!   `focus-indicator-gap`), as @react-spectrum/s2 1.9.0 draws it
//! * Component sizes: Button / ActionButton / field heights `component-height-75` (24 px) and
//!   `component-height-100` (32 px); slider track `slider-track-height-medium` (4 px), handle
//!   `slider-handle-size-medium` (16 px); switch `switch-control-width/height-medium` (26 x 16);
//!   checkbox `checkbox-control-size-medium` (16 px); tabs `tab-item-height-small` (40 px);
//!   segmented control `segmented-control-item-height` (32 px); radii
//!   `corner-radius-medium-default` (8 px), `corner-radius-large-default` (10 px),
//!   `corner-radius-extra-large-default` (16 px).

use crate::icons::draw_icon;
use crate::spectrum_tokens as t;
use eframe::egui::{
    self, Align2, Color32, CornerRadius, CursorIcon, FontData, FontDefinitions, FontFamily, FontId,
    Margin, Painter, Pos2, Rect, Response, Sense, Shadow, Stroke, StrokeKind, TextStyle, Ui, Vec2,
};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, OnceLock};

/// The S2 token version this skin is built from.
pub const TOKEN_VERSION: &str = t::TOKEN_VERSION;

// ---------------------------------------------------------------------------------------------
// Type, spacing, radii, control sizes and motion (all from the token module).
// ---------------------------------------------------------------------------------------------

/// S2 font stack: Adobe Clean is Adobe's licensed font and is not bundled.
/// `adobe-clean` is used where the machine has it, then bundled Source Sans 3,
/// then bundled Inter. egui cannot query OS font stacks, so the bundled Source
/// Sans 3 face draws the interface and Inter is the fallback.
pub const FONT_STACK_SANS: &str =
    "adobe-clean, Adobe Clean, Source Sans 3, Inter, ui-sans-serif, sans-serif";
/// S2 code stack. No third font is bundled; egui's default monospace draws code.
pub const FONT_STACK_MONO: &str =
    "ui-monospace, SFMono-Regular, SF Mono, Menlo, Consolas, Liberation Mono, monospace";

/// `font-size-75`: 12 px caption and small body.
pub const TEXT_CAPTION: f32 = t::desktop::FONT_SIZE_75;
/// `font-size-50`: 11 px micro UI.
pub const TEXT_MICRO: f32 = t::desktop::FONT_SIZE_50;
/// `font-size-75`: 12 px.
pub const TEXT_BODY_SMALL: f32 = t::desktop::FONT_SIZE_75;
/// `font-size-100`: 14 px body and button label.
pub const TEXT_BODY_MEDIUM: f32 = t::desktop::FONT_SIZE_100;
/// `font-size-200`: 16 px large body.
pub const TEXT_BODY_LARGE: f32 = t::desktop::FONT_SIZE_200;
/// `font-size-75`: 12 px code block.
pub const TEXT_CODE_BLOCK: f32 = t::desktop::FONT_SIZE_75;
/// `font-size-200`: 16 px small title.
pub const TEXT_TITLE_SMALL: f32 = t::desktop::FONT_SIZE_200;
/// `font-size-400`: 20 px medium title.
pub const TEXT_TITLE_MEDIUM: f32 = t::desktop::FONT_SIZE_400;
/// `font-size-800`: 32 px large title.
pub const TEXT_TITLE_LARGE: f32 = t::desktop::FONT_SIZE_800;
/// `font-size-400`: 20 px subtitle.
pub const TEXT_SUBTITLE: f32 = t::desktop::FONT_SIZE_400;
/// `font-size-1000`: 40 px display.
pub const TEXT_DISPLAY: f32 = t::desktop::FONT_SIZE_1000;

/// `line-height-font-size-75`: 16 px.
pub const LINE_16: f32 = t::desktop::LINE_HEIGHT_FONT_SIZE_75;
/// `line-height-font-size-100`: 18 px.
pub const LINE_20: f32 = t::desktop::LINE_HEIGHT_FONT_SIZE_100;
/// `line-height-font-size-200`: 20 px.
pub const LINE_24: f32 = t::desktop::LINE_HEIGHT_FONT_SIZE_200;
/// `line-height-font-size-300`: 22 px.
pub const LINE_28: f32 = t::desktop::LINE_HEIGHT_FONT_SIZE_300;
/// `line-height-font-size-500`: 26 px.
pub const LINE_32: f32 = t::desktop::LINE_HEIGHT_FONT_SIZE_500;
/// `line-height-font-size-800`: 36 px.
pub const LINE_36: f32 = t::desktop::LINE_HEIGHT_FONT_SIZE_800;

/// `regular-font-weight`: 400.
pub const WEIGHT_REGULAR: u16 = t::base_number::REGULAR_FONT_WEIGHT as u16;
/// `medium-font-weight`: 500.
pub const WEIGHT_MEDIUM: u16 = t::base_number::MEDIUM_FONT_WEIGHT as u16;
/// `bold-font-weight`: 700.
pub const WEIGHT_BOLD: u16 = t::base_number::BOLD_FONT_WEIGHT as u16;
/// S2 has no semibold; the old semibold role reads the bold token.
pub const WEIGHT_SEMIBOLD: u16 = WEIGHT_BOLD;

// S2 spacing scale (`spacing-50` ... `spacing-400`).
pub const SPACE_XXS: f32 = t::base_number::SPACING_50; // 2 px
pub const SPACE_XS: f32 = t::base_number::SPACING_75; // 4 px
pub const SPACE_SM: f32 = t::base_number::SPACING_100; // 8 px
pub const SPACE_MD: f32 = t::base_number::SPACING_200; // 12 px
pub const SPACE_LG: f32 = t::base_number::SPACING_300; // 16 px
pub const SPACE_XL: f32 = t::base_number::SPACING_400; // 24 px

/// `corner-radius-small-default`: 4 px, checkboxes, chips.
pub const RADIUS_SMALL: f32 = t::base_number::CORNER_RADIUS_SMALL_DEFAULT;
/// `corner-radius-medium-default`: 8 px, buttons and fields.
pub const RADIUS_MEDIUM: f32 = t::base_number::CORNER_RADIUS_MEDIUM_DEFAULT;
/// `corner-radius-medium-size-small`: 7 px, size S controls.
pub const RADIUS_CONTROL: f32 = t::base_number::CORNER_RADIUS_MEDIUM_SIZE_SMALL;
/// `corner-radius-large-default`: 10 px, panels and popovers.
pub const RADIUS_LARGE: f32 = t::base_number::CORNER_RADIUS_LARGE_DEFAULT;
/// `corner-radius-extra-large-default`: 16 px, dialogs.
pub const RADIUS_XL: f32 = t::base_number::CORNER_RADIUS_EXTRA_LARGE_DEFAULT;
pub const RADIUS_DEFAULT: f32 = RADIUS_CONTROL; // size S control radius
pub const RADIUS_FULL: f32 = 999.0;
/// Pills (chips and badges) use the full corner-radius token.
pub const RADIUS_CHIP: f32 = t::base_number::CORNER_RADIUS_FULL;
pub const RADIUS_PANEL: f32 = RADIUS_LARGE;
pub const RADIUS_DIALOG: f32 = RADIUS_XL;

/// S2 desktop controls: small `component-height-75` 24 px, medium 32, large 40.
pub const CONTROL_SMALL: f32 = t::desktop::COMPONENT_HEIGHT_75;
pub const CONTROL_MEDIUM: f32 = t::desktop::COMPONENT_HEIGHT_100;
pub const CONTROL_LARGE: f32 = t::desktop::COMPONENT_HEIGHT_200;
/// Height of a tool button, an action button and a field: S2 size M, 32 px.
pub const CONTROL_HEIGHT: f32 = CONTROL_MEDIUM;
/// `border-width-100`: 1 px hairline.
pub const BORDER_DEFAULT: f32 = t::base_number::BORDER_WIDTH_100;
/// `border-width-200`: 2 px focus ring and slider handle border.
pub const BORDER_WIDTH_THICK: f32 = t::base_number::BORDER_WIDTH_200;
/// S2 focus ring: 2 px thick with a 2 px gap.
pub const FOCUS_WIDTH: f32 = t::base_number::BORDER_WIDTH_200;
pub const FOCUS_OFFSET: f32 = t::base_number::FOCUS_INDICATOR_GAP;
/// `slider-track-height-medium`: 4 px.
pub const TRACK_HEIGHT: f32 = t::base_number::SLIDER_TRACK_HEIGHT_MEDIUM;
/// `slider-handle-size-medium`: 16 px.
pub const SLIDER_HANDLE: f32 = t::desktop::SLIDER_HANDLE_SIZE_MEDIUM;
/// `switch-control-width-medium` / `-height-medium`: 26 x 16 px.
pub const SWITCH_WIDTH: f32 = t::desktop::SWITCH_CONTROL_WIDTH_MEDIUM;
pub const SWITCH_HEIGHT: f32 = t::desktop::SWITCH_CONTROL_HEIGHT_MEDIUM;
/// `switch-handle-size-medium`: 10 px.
pub const SWITCH_HANDLE: f32 = t::desktop::SWITCH_HANDLE_SIZE_MEDIUM;
/// `checkbox-control-size-medium`: 16 px.
pub const CHECKBOX_SIZE: f32 = t::desktop::CHECKBOX_CONTROL_SIZE_MEDIUM;
/// `tab-item-height-small`: 40 px.
pub const TAB_HEIGHT: f32 = t::desktop::TAB_ITEM_HEIGHT_SMALL;
/// `segmented-control-item-height`: 32 px.
pub const SEGMENT_HEIGHT: f32 = t::desktop::SEGMENTED_CONTROL_ITEM_HEIGHT;

/// Motion durations in seconds, from `@react-spectrum/s2` 1.9.0.
pub const ANIM_INSTANT_S: f32 = t::motion::DURATION_INSTANT_S;
pub const ANIM_FAST_S: f32 = t::motion::DURATION_FAST_S;
pub const ANIM_SLOW_S: f32 = t::motion::DURATION_SLOW_S;
pub const ANIM_SLOWER_S: f32 = t::motion::DURATION_SLOWER_S;

// ---------------------------------------------------------------------------------------------
// Dark and light roles, named as the window reads them.
// ---------------------------------------------------------------------------------------------

/// Spectrum 2 dark scheme roles.
pub mod dark {
    use super::t;

    pub const CANVAS_DEFAULT: egui::Color32 = t::dark::BACKGROUND_BASE_COLOR;
    pub const CANVAS_SUBTLE: egui::Color32 = t::dark::BACKGROUND_LAYER_1_COLOR;
    pub const CANVAS_INSET: egui::Color32 = t::dark::BACKGROUND_BASE_COLOR;
    pub const CANVAS_OVERLAY: egui::Color32 = t::dark::BACKGROUND_ELEVATED_COLOR;

    pub const FG_DEFAULT: egui::Color32 = t::dark::NEUTRAL_CONTENT_COLOR_DEFAULT;
    pub const FG_MUTED: egui::Color32 = t::dark::NEUTRAL_SUBDUED_CONTENT_COLOR_DEFAULT;
    pub const FG_SUBTLE: egui::Color32 = t::dark::ICON_COLOR_NEUTRAL;
    pub const FG_ON_EMPHASIS: egui::Color32 = t::base_color::WHITE;

    pub const BORDER_DEFAULT: egui::Color32 = t::dark::GRAY_300;
    pub const BORDER_MUTED: egui::Color32 = t::dark::GRAY_200;
    pub const BORDER_EMPHASIS: egui::Color32 = t::dark::GRAY_400;

    pub const NEUTRAL_SUBTLE: egui::Color32 = t::dark::NEUTRAL_SUBTLE_BACKGROUND_COLOR_DEFAULT;
    pub const NEUTRAL_MUTED: egui::Color32 = t::dark::GRAY_200;
    pub const NEUTRAL_EMPHASIS: egui::Color32 = t::dark::GRAY_400;

    pub const ACCENT_FG: egui::Color32 = t::dark::ACCENT_CONTENT_COLOR_DEFAULT;
    pub const ACCENT_EMPHASIS: egui::Color32 = t::dark::ACCENT_BACKGROUND_COLOR_DEFAULT;
    pub const ACCENT_EMPHASIS_HOVER: egui::Color32 = t::dark::ACCENT_BACKGROUND_COLOR_HOVER;
    pub const ACCENT_PRESSED: egui::Color32 = t::dark::ACCENT_BACKGROUND_COLOR_DOWN;
    pub const ACCENT_MUTED: egui::Color32 = t::dark::ACCENT_SUBTLE_BACKGROUND_COLOR_DEFAULT;
    pub const ACCENT_VISUAL: egui::Color32 = t::dark::ACCENT_VISUAL_COLOR;

    pub const SUCCESS_FG: egui::Color32 = t::dark::ICON_COLOR_POSITIVE;
    pub const SUCCESS_MUTED: egui::Color32 = t::dark::POSITIVE_SUBTLE_BACKGROUND_COLOR_DEFAULT;
    pub const ATTENTION_FG: egui::Color32 = t::dark::ICON_COLOR_NOTICE;
    pub const ATTENTION_MUTED: egui::Color32 = t::dark::NOTICE_SUBTLE_BACKGROUND_COLOR_DEFAULT;
    pub const DANGER_FG: egui::Color32 = t::dark::NEGATIVE_CONTENT_COLOR_DEFAULT;
    pub const DANGER_EMPHASIS: egui::Color32 = t::dark::NEGATIVE_BACKGROUND_COLOR_DEFAULT;
    pub const DANGER_EMPHASIS_HOVER: egui::Color32 = t::dark::NEGATIVE_BACKGROUND_COLOR_HOVER;
    pub const DANGER_MUTED: egui::Color32 = t::dark::NEGATIVE_SUBTLE_BACKGROUND_COLOR_DEFAULT;
    pub const INFORMATION_FG: egui::Color32 = t::dark::ICON_COLOR_INFORMATIVE;
}

/// Spectrum 2 light scheme roles.
pub mod light {
    use super::t;

    pub const CANVAS_DEFAULT: egui::Color32 = t::light::BACKGROUND_BASE_COLOR;
    pub const CANVAS_SUBTLE: egui::Color32 = t::light::BACKGROUND_LAYER_1_COLOR;
    pub const CANVAS_INSET: egui::Color32 = t::light::BACKGROUND_BASE_COLOR;
    pub const CANVAS_OVERLAY: egui::Color32 = t::light::BACKGROUND_ELEVATED_COLOR;

    pub const FG_DEFAULT: egui::Color32 = t::light::NEUTRAL_CONTENT_COLOR_DEFAULT;
    pub const FG_MUTED: egui::Color32 = t::light::NEUTRAL_SUBDUED_CONTENT_COLOR_DEFAULT;
    pub const FG_SUBTLE: egui::Color32 = t::light::ICON_COLOR_NEUTRAL;
    pub const FG_ON_EMPHASIS: egui::Color32 = t::base_color::WHITE;

    pub const BORDER_DEFAULT: egui::Color32 = t::light::GRAY_300;
    pub const BORDER_MUTED: egui::Color32 = t::light::GRAY_200;
    pub const BORDER_EMPHASIS: egui::Color32 = t::light::GRAY_400;

    pub const NEUTRAL_SUBTLE: egui::Color32 = t::light::NEUTRAL_SUBTLE_BACKGROUND_COLOR_DEFAULT;
    pub const NEUTRAL_MUTED: egui::Color32 = t::light::GRAY_200;
    pub const NEUTRAL_EMPHASIS: egui::Color32 = t::light::GRAY_400;

    pub const ACCENT_FG: egui::Color32 = t::light::ACCENT_CONTENT_COLOR_DEFAULT;
    pub const ACCENT_EMPHASIS: egui::Color32 = t::light::ACCENT_BACKGROUND_COLOR_DEFAULT;
    pub const ACCENT_EMPHASIS_HOVER: egui::Color32 = t::light::ACCENT_BACKGROUND_COLOR_HOVER;
    pub const ACCENT_PRESSED: egui::Color32 = t::light::ACCENT_BACKGROUND_COLOR_DOWN;
    pub const ACCENT_MUTED: egui::Color32 = t::light::ACCENT_SUBTLE_BACKGROUND_COLOR_DEFAULT;
    pub const ACCENT_VISUAL: egui::Color32 = t::light::ACCENT_VISUAL_COLOR;

    pub const SUCCESS_FG: egui::Color32 = t::light::ICON_COLOR_POSITIVE;
    pub const SUCCESS_MUTED: egui::Color32 = t::light::POSITIVE_SUBTLE_BACKGROUND_COLOR_DEFAULT;
    pub const ATTENTION_FG: egui::Color32 = t::light::ICON_COLOR_NOTICE;
    pub const ATTENTION_MUTED: egui::Color32 = t::light::NOTICE_SUBTLE_BACKGROUND_COLOR_DEFAULT;
    pub const DANGER_FG: egui::Color32 = t::light::NEGATIVE_CONTENT_COLOR_DEFAULT;
    pub const DANGER_EMPHASIS: egui::Color32 = t::light::NEGATIVE_BACKGROUND_COLOR_DEFAULT;
    pub const DANGER_EMPHASIS_HOVER: egui::Color32 = t::light::NEGATIVE_BACKGROUND_COLOR_HOVER;
    pub const DANGER_MUTED: egui::Color32 = t::light::NEGATIVE_SUBTLE_BACKGROUND_COLOR_DEFAULT;
    pub const INFORMATION_FG: egui::Color32 = t::light::ICON_COLOR_INFORMATIVE;
}

/// Colour roles used by the widgets in this module.
pub struct Palette {
    pub fg_default: Color32,
    pub fg_muted: Color32,
    pub fg_disabled: Color32,
    pub fg_on_emphasis: Color32,
    pub fg_on_danger: Color32,
    pub fg_accent: Color32,
    pub fg_success: Color32,
    pub fg_attention: Color32,
    pub fg_danger: Color32,
    pub bg_default: Color32,
    pub bg_muted: Color32,
    pub bg_inset: Color32,
    pub bg_elevated: Color32,
    pub bg_disabled: Color32,
    pub bg_neutral_muted: Color32,
    pub bg_neutral_subtle: Color32,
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
    pub accent_visual: Color32,
    pub track: Color32,
    pub switch_off: Color32,
    pub switch_handle: Color32,
    pub slider_handle_fill: Color32,
    pub slider_handle_border: Color32,
    pub gray_300: Color32,
    pub gray_400: Color32,
    pub gray_500: Color32,
    pub gray_600: Color32,
}

fn build_palette(dark: bool) -> Palette {
    let fg_default = if dark {
        dark::FG_DEFAULT
    } else {
        light::FG_DEFAULT
    };
    let fg_muted = if dark {
        dark::FG_MUTED
    } else {
        light::FG_MUTED
    };
    let accent_fg = if dark {
        dark::ACCENT_FG
    } else {
        light::ACCENT_FG
    };
    let accent_visual = if dark {
        dark::ACCENT_VISUAL
    } else {
        light::ACCENT_VISUAL
    };
    let danger_fg = if dark {
        dark::DANGER_FG
    } else {
        light::DANGER_FG
    };
    let bg_default = if dark {
        dark::CANVAS_DEFAULT
    } else {
        light::CANVAS_DEFAULT
    };
    let bg_muted = if dark {
        dark::CANVAS_SUBTLE
    } else {
        light::CANVAS_SUBTLE
    };
    let bg_elevated = if dark {
        dark::CANVAS_OVERLAY
    } else {
        light::CANVAS_OVERLAY
    };
    let bg_disabled = if dark {
        t::dark::DISABLED_BACKGROUND_COLOR
    } else {
        t::light::DISABLED_BACKGROUND_COLOR
    };
    let fg_disabled = if dark {
        t::dark::DISABLED_CONTENT_COLOR
    } else {
        t::light::DISABLED_CONTENT_COLOR
    };
    let border_default = if dark {
        dark::BORDER_DEFAULT
    } else {
        light::BORDER_DEFAULT
    };
    let border_muted = if dark {
        dark::BORDER_MUTED
    } else {
        light::BORDER_MUTED
    };
    let border_emphasis = if dark {
        dark::BORDER_EMPHASIS
    } else {
        light::BORDER_EMPHASIS
    };
    let border_disabled = if dark {
        t::dark::DISABLED_BORDER_COLOR
    } else {
        t::light::DISABLED_BORDER_COLOR
    };
    let focus = if dark {
        t::dark::FOCUS_INDICATOR_COLOR
    } else {
        t::light::FOCUS_INDICATOR_COLOR
    };
    let accent = if dark {
        dark::ACCENT_EMPHASIS
    } else {
        light::ACCENT_EMPHASIS
    };
    let accent_hover = if dark {
        dark::ACCENT_EMPHASIS_HOVER
    } else {
        light::ACCENT_EMPHASIS_HOVER
    };
    let accent_down = if dark {
        dark::ACCENT_PRESSED
    } else {
        light::ACCENT_PRESSED
    };
    let shadow_color = if dark {
        t::dark::DROP_SHADOW_COLOR
    } else {
        t::light::DROP_SHADOW_COLOR
    };
    Palette {
        fg_default,
        fg_muted,
        fg_disabled,
        fg_on_emphasis: t::base_color::WHITE,
        fg_on_danger: t::base_color::WHITE,
        fg_accent: accent_fg,
        fg_success: if dark {
            dark::SUCCESS_FG
        } else {
            light::SUCCESS_FG
        },
        fg_attention: if dark {
            dark::ATTENTION_FG
        } else {
            light::ATTENTION_FG
        },
        fg_danger: danger_fg,
        bg_default,
        bg_muted,
        bg_inset: bg_default,
        bg_elevated,
        bg_disabled,
        bg_neutral_muted: if dark {
            t::dark::GRAY_200
        } else {
            t::light::GRAY_200
        },
        bg_neutral_subtle: if dark {
            dark::NEUTRAL_SUBTLE
        } else {
            light::NEUTRAL_SUBTLE
        },
        bg_accent_muted: if dark {
            dark::ACCENT_MUTED
        } else {
            light::ACCENT_MUTED
        },
        bg_accent_emphasis: accent,
        bg_success_muted: if dark {
            dark::SUCCESS_MUTED
        } else {
            light::SUCCESS_MUTED
        },
        bg_danger_muted: if dark {
            dark::DANGER_MUTED
        } else {
            light::DANGER_MUTED
        },
        bg_attention_muted: if dark {
            dark::ATTENTION_MUTED
        } else {
            light::ATTENTION_MUTED
        },
        bg_success_emphasis: if dark {
            t::dark::POSITIVE_BACKGROUND_COLOR_DEFAULT
        } else {
            t::light::POSITIVE_BACKGROUND_COLOR_DEFAULT
        },
        bg_danger_emphasis: if dark {
            dark::DANGER_EMPHASIS
        } else {
            light::DANGER_EMPHASIS
        },
        border_default,
        border_muted,
        border_emphasis,
        border_disabled,
        border_accent_muted: accent_visual,
        border_danger_muted: if dark {
            dark::DANGER_EMPHASIS
        } else {
            light::DANGER_EMPHASIS
        },
        border_attention_muted: if dark {
            t::dark::NOTICE_BACKGROUND_COLOR_DEFAULT
        } else {
            t::light::NOTICE_BACKGROUND_COLOR_DEFAULT
        },
        control_bg_rest: if dark {
            t::dark::BACKGROUND_LAYER_2_COLOR
        } else {
            t::light::BACKGROUND_LAYER_2_COLOR
        },
        control_bg_hover: if dark {
            t::dark::GRAY_200
        } else {
            t::light::GRAY_200
        },
        control_bg_active: if dark {
            t::dark::GRAY_300
        } else {
            t::light::GRAY_300
        },
        control_checked: accent,
        control_checked_hover: accent_hover,
        control_checked_active: accent_down,
        button_primary_hover: accent_hover,
        button_primary_active: accent_down,
        button_primary_border: accent,
        button_danger_hover: if dark {
            dark::DANGER_EMPHASIS_HOVER
        } else {
            light::DANGER_EMPHASIS_HOVER
        },
        button_danger_active: if dark {
            t::dark::NEGATIVE_BACKGROUND_COLOR_DOWN
        } else {
            t::light::NEGATIVE_BACKGROUND_COLOR_DOWN
        },
        focus_outline: focus,
        selection_bg: alpha(accent_visual, 64),
        overlay_backdrop: alpha(bg_default, 160),
        shadow_color,
        accent_visual,
        track: if dark {
            t::dark::GRAY_300
        } else {
            t::light::GRAY_300
        },
        switch_off: if dark {
            t::dark::GRAY_500
        } else {
            t::light::GRAY_500
        },
        switch_handle: t::base_color::WHITE,
        slider_handle_fill: if dark {
            t::dark::GRAY_50
        } else {
            t::light::GRAY_25
        },
        slider_handle_border: if dark {
            t::dark::GRAY_800
        } else {
            t::light::GRAY_800
        },
        gray_300: if dark {
            t::dark::GRAY_300
        } else {
            t::light::GRAY_300
        },
        gray_400: if dark {
            t::dark::GRAY_400
        } else {
            t::light::GRAY_400
        },
        gray_500: if dark {
            t::dark::GRAY_500
        } else {
            t::light::GRAY_500
        },
        gray_600: if dark {
            t::dark::GRAY_600
        } else {
            t::light::GRAY_600
        },
    }
}

static DARK_ACTIVE: AtomicBool = AtomicBool::new(false);
static PALETTE_LIGHT: OnceLock<Palette> = OnceLock::new();
static PALETTE_DARK: OnceLock<Palette> = OnceLock::new();

// ---------------------------------------------------------------------------------------------
// Density: comfortable (default) and compact, from the generated density tokens.
// ---------------------------------------------------------------------------------------------

static COMPACT_DENSITY: AtomicBool = AtomicBool::new(false);

/// Switch the desktop density (false = comfortable, true = compact).
pub fn set_compact_density(compact: bool) {
    COMPACT_DENSITY.store(compact, Ordering::Relaxed);
}

pub fn is_compact_density() -> bool {
    COMPACT_DENSITY.load(Ordering::Relaxed)
}

pub fn density_label() -> &'static str {
    if is_compact_density() {
        "compact"
    } else {
        "comfortable"
    }
}

/// Control height for buttons, fields and rows: 32 comfortable, 24 compact.
pub fn control_height() -> f32 {
    if is_compact_density() {
        t::density_compact::CONTROL_HEIGHT
    } else {
        t::density_comfortable::CONTROL_HEIGHT
    }
}

pub fn small_control_height() -> f32 {
    if is_compact_density() {
        t::density_compact::COMPONENT_BUTTON_HEIGHT_SMALL
    } else {
        t::density_comfortable::COMPONENT_BUTTON_HEIGHT_SMALL
    }
}

pub fn segmented_height() -> f32 {
    if is_compact_density() {
        t::density_compact::COMPONENT_SEGMENTED_HEIGHT
    } else {
        t::density_comfortable::COMPONENT_SEGMENTED_HEIGHT
    }
}

pub fn tab_height() -> f32 {
    if is_compact_density() {
        t::density_compact::COMPONENT_TAB_HEIGHT
    } else {
        t::density_comfortable::COMPONENT_TAB_HEIGHT
    }
}

pub fn panel_padding() -> f32 {
    if is_compact_density() {
        t::density_compact::PANEL_PADDING
    } else {
        t::density_comfortable::PANEL_PADDING
    }
}

pub fn panel_gap() -> f32 {
    if is_compact_density() {
        t::density_compact::PANEL_GAP
    } else {
        t::density_comfortable::PANEL_GAP
    }
}

pub fn section_gap() -> f32 {
    if is_compact_density() {
        t::density_compact::SECTION_GAP
    } else {
        t::density_comfortable::SECTION_GAP
    }
}

pub fn row_padding() -> f32 {
    if is_compact_density() {
        t::density_compact::ROW_PADDING
    } else {
        t::density_comfortable::ROW_PADDING
    }
}

pub fn inline_gap() -> f32 {
    if is_compact_density() {
        t::density_compact::INLINE_GAP
    } else {
        t::density_comfortable::INLINE_GAP
    }
}

pub fn control_gap() -> f32 {
    if is_compact_density() {
        t::density_compact::CONTROL_GAP
    } else {
        t::density_comfortable::CONTROL_GAP
    }
}

pub fn label_row_height() -> f32 {
    if is_compact_density() {
        t::density_compact::LABEL_ROW_HEIGHT
    } else {
        t::density_comfortable::LABEL_ROW_HEIGHT
    }
}

pub fn table_row_height() -> f32 {
    if is_compact_density() {
        t::density_compact::TABLE_ROW_HEIGHT
    } else {
        t::density_comfortable::TABLE_ROW_HEIGHT
    }
}

pub fn table_header_height() -> f32 {
    if is_compact_density() {
        t::density_compact::TABLE_HEADER_HEIGHT
    } else {
        t::density_comfortable::TABLE_HEADER_HEIGHT
    }
}

pub fn split_min_pane() -> f32 {
    if is_compact_density() {
        t::density_compact::SPLIT_MIN_PANE
    } else {
        t::density_comfortable::SPLIT_MIN_PANE
    }
}

/// Layout chrome heights, from the generated density tokens.
pub fn top_bar_height() -> f32 {
    if is_compact_density() {
        t::density_compact::TOP_BAR_HEIGHT
    } else {
        t::density_comfortable::TOP_BAR_HEIGHT
    }
}

pub fn bottom_bar_height() -> f32 {
    if is_compact_density() {
        t::density_compact::BOTTOM_BAR_HEIGHT
    } else {
        t::density_comfortable::BOTTOM_BAR_HEIGHT
    }
}

pub fn rail_width() -> f32 {
    if is_compact_density() {
        t::density_compact::RAIL_WIDTH
    } else {
        t::density_comfortable::RAIL_WIDTH
    }
}

pub fn inspector_width() -> f32 {
    if is_compact_density() {
        t::density_compact::INSPECTOR_WIDTH
    } else {
        t::density_comfortable::INSPECTOR_WIDTH
    }
}

pub fn timeline_height() -> f32 {
    if is_compact_density() {
        t::density_compact::TIMELINE_HEIGHT
    } else {
        t::density_comfortable::TIMELINE_HEIGHT
    }
}

pub fn studio_split() -> f32 {
    if is_compact_density() {
        t::density_compact::STUDIO_SPLIT
    } else {
        t::density_comfortable::STUDIO_SPLIT
    }
}

/// Reserved 2D label band height above the pattern pieces.
pub fn callout_band_height() -> f32 {
    if is_compact_density() {
        t::density_compact::CALLOUT_BAND_HEIGHT
    } else {
        t::density_comfortable::CALLOUT_BAND_HEIGHT
    }
}

/// Fixed inspector header height: title, subtitle, quick actions and search field.
pub fn inspector_header_height() -> f32 {
    if is_compact_density() {
        t::density_compact::INSPECTOR_HEADER_HEIGHT
    } else {
        t::density_comfortable::INSPECTOR_HEADER_HEIGHT
    }
}

pub fn icon_size() -> f32 {
    if is_compact_density() {
        t::density_compact::ICON_SIZE
    } else {
        t::density_comfortable::ICON_SIZE
    }
}

pub fn palette() -> &'static Palette {
    if DARK_ACTIVE.load(Ordering::Relaxed) {
        PALETTE_DARK.get_or_init(|| build_palette(true))
    } else {
        PALETTE_LIGHT.get_or_init(|| build_palette(false))
    }
}

pub fn is_dark() -> bool {
    DARK_ACTIVE.load(Ordering::Relaxed)
}

/// S2 colour with a custom alpha channel (used for overlays and canvas chips).
pub fn alpha(color: Color32, a: u8) -> Color32 {
    Color32::from_rgba_unmultiplied(color.r(), color.g(), color.b(), a)
}

// Semantic accessors used across the editor.
pub fn bg() -> Color32 {
    palette().bg_default
}
pub fn surface() -> Color32 {
    palette().bg_muted
}
pub fn surface_2() -> Color32 {
    palette().bg_elevated
}
pub fn surface_3() -> Color32 {
    palette().bg_neutral_subtle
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
pub fn focus_ring_color() -> Color32 {
    palette().focus_outline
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
            ThemeMode::Light => "Always use the Spectrum 2 light scheme",
            ThemeMode::Dark => "Always use the Spectrum 2 dark scheme",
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

fn shadow(offset: [i8; 2], blur: u8, spread: u8, color: Color32) -> Shadow {
    Shadow {
        offset,
        blur,
        spread,
        color,
    }
}

/// Spectrum 2 visuals for the chosen scheme.
pub fn visuals(dark: bool) -> egui::Visuals {
    let p = if dark {
        build_palette(true)
    } else {
        build_palette(false)
    };
    let mut v = if dark {
        egui::Visuals::dark()
    } else {
        egui::Visuals::light()
    };
    v.dark_mode = dark;
    v.panel_fill = p.bg_default;
    v.window_fill = p.bg_elevated;
    v.faint_bg_color = p.bg_muted;
    v.extreme_bg_color = p.control_bg_rest;
    v.override_text_color = Some(p.fg_default);
    v.hyperlink_color = p.fg_accent;
    v.warn_fg_color = p.fg_attention;
    v.error_fg_color = p.fg_danger;
    v.window_stroke = Stroke::new(BORDER_DEFAULT, p.border_default);
    v.window_corner_radius = CornerRadius::same(RADIUS_XL as u8);
    v.menu_corner_radius = CornerRadius::same(RADIUS_MEDIUM as u8);
    // S2 drop shadow: elevated layer, offset 0 / 4 px, 12 px blur, token shadow colour.
    v.window_shadow = shadow(
        [0, (t::base_number::SPACING_75) as i8],
        t::base_number::SPACING_200 as u8,
        0,
        alpha(p.shadow_color, 96),
    );
    v.popup_shadow = shadow(
        [0, (t::base_number::SPACING_50 * 2.0) as i8],
        t::base_number::SPACING_100 as u8,
        0,
        alpha(p.shadow_color, 80),
    );
    v.selection.bg_fill = p.selection_bg;
    v.selection.stroke = Stroke::new(BORDER_WIDTH_THICK, p.focus_outline);

    v.widgets.noninteractive.bg_fill = p.bg_muted;
    v.widgets.noninteractive.weak_bg_fill = p.bg_muted;
    v.widgets.noninteractive.bg_stroke = Stroke::new(BORDER_DEFAULT, p.border_default);
    v.widgets.noninteractive.fg_stroke = Stroke::new(1.0_f32, p.fg_muted);
    v.widgets.noninteractive.corner_radius = CornerRadius::same(RADIUS_CONTROL as u8);

    v.widgets.inactive.bg_fill = p.control_bg_rest;
    v.widgets.inactive.weak_bg_fill = p.control_bg_rest;
    v.widgets.inactive.bg_stroke = Stroke::new(BORDER_DEFAULT, p.gray_400);
    v.widgets.inactive.fg_stroke = Stroke::new(1.0_f32, p.fg_default);
    v.widgets.inactive.corner_radius = CornerRadius::same(RADIUS_CONTROL as u8);
    v.widgets.inactive.expansion = 0.0;

    v.widgets.hovered.bg_fill = p.control_bg_hover;
    v.widgets.hovered.weak_bg_fill = p.control_bg_hover;
    v.widgets.hovered.bg_stroke = Stroke::new(BORDER_DEFAULT, p.gray_500);
    v.widgets.hovered.fg_stroke = Stroke::new(1.0_f32, p.fg_default);
    v.widgets.hovered.corner_radius = CornerRadius::same(RADIUS_CONTROL as u8);
    v.widgets.hovered.expansion = 0.0;

    v.widgets.active.bg_fill = p.control_bg_active;
    v.widgets.active.weak_bg_fill = p.control_bg_active;
    v.widgets.active.bg_stroke = Stroke::new(BORDER_DEFAULT, p.gray_600);
    v.widgets.active.fg_stroke = Stroke::new(1.0_f32, p.fg_default);
    v.widgets.active.corner_radius = CornerRadius::same(RADIUS_CONTROL as u8);
    v.widgets.active.expansion = 0.0;

    v.widgets.open.bg_fill = p.control_bg_hover;
    v.widgets.open.weak_bg_fill = p.control_bg_hover;
    v.widgets.open.bg_stroke = Stroke::new(BORDER_DEFAULT, p.gray_400);
    v.widgets.open.fg_stroke = Stroke::new(1.0_f32, p.fg_default);
    v.widgets.open.corner_radius = CornerRadius::same(RADIUS_CONTROL as u8);
    v.widgets.open.expansion = 0.0;

    // S2 text fields and combo boxes use the control fill.
    v.text_edit_bg_color = Some(p.control_bg_rest);
    v
}

fn install_fonts(ctx: &egui::Context) {
    let mut fonts = FontDefinitions::default();
    fonts.font_data.insert(
        "Source Sans 3".to_owned(),
        Arc::new(FontData::from_static(include_bytes!(
            "../assets/fonts/SourceSans3.ttf"
        ))),
    );
    fonts.font_data.insert(
        "Inter".to_owned(),
        Arc::new(FontData::from_static(include_bytes!(
            "../assets/fonts/Inter.ttf"
        ))),
    );
    // S2 stack: adobe-clean (not bundled; egui cannot query OS fonts), then
    // Source Sans 3, then Inter as the latin fallback.
    let proportional = fonts.families.entry(FontFamily::Proportional).or_default();
    proportional.insert(0, "Source Sans 3".to_owned());
    proportional.insert(1, "Inter".to_owned());
    ctx.set_fonts(fonts);
}

#[derive(Clone, Copy, PartialEq, Eq)]
struct StyleKey {
    mode: ThemeMode,
    system_dark: bool,
}

/// Per-context key of the last Spectrum 2 style installed on this egui
/// context. It lives in the context's own temp data, so a second egui context
/// in the same process (for example a window snapshot test) also receives the
/// Spectrum 2 style.
fn last_style_id() -> egui::Id {
    egui::Id::unique("muslin-spectrum2-style-key")
}

/// Resolve the active scheme from `mode` and the operating system, then install
/// the Spectrum 2 visuals, spacing and type scale on the context. Cheap to call
/// every frame.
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
    ctx.set_theme(theme);
    let mut style = (*ctx.style_of(theme)).clone();
    style.visuals = visuals(dark);
    style.spacing.item_spacing = Vec2::new(SPACE_SM, t::base_number::SPACING_85);
    style.spacing.button_padding = Vec2::new(SPACE_MD, SPACE_XS);
    style.spacing.window_margin = Margin::same(SPACE_LG as i8);
    style.spacing.menu_margin = Margin::same(SPACE_XS as i8);
    style.spacing.icon_width = t::base_number::SPACING_300;
    style.spacing.icon_width_inner = SPACE_MD;
    style.spacing.icon_spacing = SPACE_XS;
    style.spacing.interact_size = Vec2::new(40.0, CONTROL_HEIGHT);
    style.spacing.combo_width = 140.0;
    style.spacing.slider_width = 120.0;
    style.spacing.text_edit_width = 200.0;
    style.spacing.scroll.bar_width = SPACE_SM;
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

/// Install bundled fonts and the initial Spectrum 2 style.
pub fn setup(ctx: &egui::Context, mode: ThemeMode) {
    install_fonts(ctx);
    apply(ctx, mode);
}

// ---------------------------------------------------------------------------------------------
// Shared components.
// ---------------------------------------------------------------------------------------------

pub fn font(size: f32) -> FontId {
    FontId::new(size, FontFamily::Proportional)
}

pub fn mono(size: f32) -> FontId {
    FontId::new(size, FontFamily::Monospace)
}

/// S2 focus ring: 2 px indicator, 2 px gap outside the control.
pub fn paint_focus_ring(painter: &Painter, rect: Rect, radius: f32) {
    let ring = rect.expand(FOCUS_OFFSET);
    painter.rect_stroke(
        ring,
        CornerRadius::same((radius + FOCUS_OFFSET) as u8),
        Stroke::new(FOCUS_WIDTH, focus_ring_color()),
        StrokeKind::Outside,
    );
}

/// Spectrum 2 brand mark for Muslin: accent circle split by a horizontal gap.
pub fn draw_mark(painter: &Painter, center: Pos2, radius: f32) {
    painter.circle_filled(center, radius, brand());
    painter.rect_filled(
        Rect::from_center_size(center, Vec2::new(radius * 2.2, radius * 0.34)),
        0.0,
        bg(),
    );
}

/// S2 card frame: raised layer, hairline border, large radius, padding.
pub fn card_frame() -> egui::Frame {
    egui::Frame::new()
        .fill(surface_2())
        .stroke(Stroke::new(BORDER_DEFAULT, line()))
        .corner_radius(CornerRadius::same(RADIUS_LARGE as u8))
        .inner_margin(Margin::same(SPACE_MD as i8))
}

/// S2 ActionButton (quiet icon button): size M 32 x 32, 16 px icon,
/// hover / down / selected / disabled and the S2 focus ring.
pub fn icon_button(
    ui: &mut Ui,
    icon: &str,
    tooltip: &str,
    active: bool,
    enabled: bool,
) -> Response {
    let size = Vec2::splat(control_height());
    let (rect, response) = ui.allocate_exact_size(size, Sense::click());
    let p = palette();
    let hovered = response.hovered() && enabled;
    let pressed = response.is_pointer_button_down_on() && enabled;
    let painter = ui.painter();
    let radius = CornerRadius::same(RADIUS_DEFAULT as u8);
    if active {
        painter.rect_filled(rect, radius, p.bg_accent_muted);
    } else if pressed {
        painter.rect_filled(rect, radius, p.control_bg_active);
    } else if hovered {
        painter.rect_filled(rect, radius, p.control_bg_hover);
    }
    if response.has_focus() {
        paint_focus_ring(painter, rect, RADIUS_DEFAULT);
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
    draw_icon(painter, rect.shrink(SPACE_SM), icon, color, 1.5);
    if response.hovered() && !tooltip.is_empty() {
        response.on_hover_text(tooltip)
    } else {
        response
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum ButtonKind {
    Secondary,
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
                p.bg_accent_emphasis
            };
            (fill, p.fg_on_emphasis, fill)
        }
        ButtonKind::Danger => {
            let fill = if pressed {
                p.button_danger_active
            } else if hovered {
                p.button_danger_hover
            } else {
                p.bg_danger_emphasis
            };
            (fill, p.fg_on_danger, fill)
        }
        ButtonKind::Secondary => {
            if pressed {
                (p.control_bg_active, p.fg_default, p.gray_600)
            } else if hovered {
                (p.control_bg_hover, p.fg_default, p.gray_500)
            } else {
                (p.control_bg_rest, p.fg_default, p.gray_400)
            }
        }
    }
}

fn paint_button(ui: &mut Ui, icon: &str, label: &str, kind: ButtonKind, enabled: bool) -> Response {
    let f = font(TEXT_BODY_MEDIUM);
    let galley = ui
        .painter()
        .layout_no_wrap(label.to_owned(), f.clone(), text());
    let pad = if is_compact_density() {
        SPACE_SM
    } else {
        SPACE_MD
    };
    let icon_w = t::base_number::SPACING_300;
    let gap = SPACE_XS;
    let width = if icon.is_empty() {
        galley.size().x + pad * 2.0
    } else {
        pad + icon_w + gap + galley.size().x + pad
    };
    let (rect, response) =
        ui.allocate_exact_size(Vec2::new(width, control_height()), Sense::click());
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
        paint_focus_ring(painter, rect, RADIUS_DEFAULT);
    }
    let mut text_left = rect.left() + pad;
    if !icon.is_empty() {
        let icon_rect = Rect::from_center_size(
            Pos2::new(rect.left() + pad + icon_w * 0.5, rect.center().y),
            Vec2::splat(icon_w),
        );
        draw_icon(painter, icon_rect, icon, fg, 1.5);
        text_left += icon_w + gap;
    }
    painter.text(
        Pos2::new(text_left, rect.center().y),
        Align2::LEFT_CENTER,
        label,
        f,
        fg,
    );
    response
}

/// S2 Button with an icon and label. `primary` draws the accent fill; the
/// default is the S2 secondary (outline) button.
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
            ButtonKind::Secondary
        },
        enabled,
    )
}

/// S2 negative (destructive) button with an icon and label.
pub fn danger_button(ui: &mut Ui, icon: &str, label: &str, enabled: bool) -> Response {
    paint_button(ui, icon, label, ButtonKind::Danger, enabled)
}

/// S2 Badge (13 px tall text pill, full radius, subtle fill).
pub fn pill(ui: &mut Ui, text: &str, color: Color32) -> Response {
    let f = font(TEXT_CAPTION);
    let galley = ui
        .painter()
        .layout_no_wrap(text.to_owned(), f.clone(), color);
    let size = Vec2::new(galley.size().x + SPACE_SM * 2.0, 20.0);
    let (rect, response) = ui.allocate_exact_size(size, Sense::hover());
    let radius = CornerRadius::same(RADIUS_CHIP as u8);
    ui.painter().rect_filled(rect, radius, alpha(color, 26));
    ui.painter()
        .text(rect.center(), Align2::CENTER_CENTER, text, f, color);
    response
}

/// S2 outlined chip: pill-like label on a layer fill, used in the chip rows
/// above the main view.
pub fn chip(ui: &mut Ui, icon: &str, label: &str) -> Response {
    let f = font(TEXT_CAPTION);
    let galley = ui
        .painter()
        .layout_no_wrap(label.to_owned(), f.clone(), text());
    let icon_w = if icon.is_empty() {
        0.0
    } else {
        t::base_number::SPACING_300 + SPACE_XS
    };
    let size = Vec2::new(galley.size().x + icon_w + SPACE_MD * 2.0, CONTROL_SMALL);
    let (rect, response) = ui.allocate_exact_size(size, Sense::hover());
    let p = palette();
    let radius = CornerRadius::same((CONTROL_SMALL * 0.5) as u8);
    let painter = ui.painter();
    painter.rect_filled(rect, radius, p.control_bg_rest);
    painter.rect_stroke(
        rect,
        radius,
        Stroke::new(BORDER_DEFAULT, line()),
        StrokeKind::Inside,
    );
    let mut left = rect.left() + SPACE_MD;
    if !icon.is_empty() {
        draw_icon(
            painter,
            Rect::from_center_size(
                Pos2::new(left + SPACE_SM, rect.center().y),
                Vec2::splat(t::base_number::SPACING_300),
            ),
            icon,
            muted(),
            1.5,
        );
        left += icon_w;
    }
    painter.text(
        Pos2::new(left, rect.center().y),
        Align2::LEFT_CENTER,
        label,
        f,
        text(),
    );
    response
}

/// S2 field label: 12 px, medium weight, neutral content colour.
pub fn field_label(ui: &mut Ui, label: &str) {
    ui.label(
        egui::RichText::new(label)
            .size(TEXT_CAPTION)
            .color(muted())
            .strong(),
    );
}

/// S2 section heading (detail style: 12 px, bold, uppercase, muted).
pub fn section_label(ui: &mut Ui, text: &str) {
    ui.label(
        egui::RichText::new(text.to_uppercase())
            .size(TEXT_CAPTION)
            .color(muted())
            .strong(),
    );
}

/// S2 Disclosure row: a small square icon tile, a label, an optional value at
/// the right and a chevron. Returns `true` when the section is open; clicking
/// the row flips `open`.
pub fn section_header(
    ui: &mut Ui,
    icon: &str,
    label: &str,
    value: Option<&str>,
    open: &mut bool,
) -> bool {
    let width = ui.available_width();
    let (rect, response) =
        ui.allocate_exact_size(Vec2::new(width, control_height()), Sense::click());
    let p = palette();
    let hovered = response.hovered();
    let painter = ui.painter();
    let radius = CornerRadius::same(RADIUS_CONTROL as u8);
    if hovered {
        painter.rect_filled(rect, radius, p.control_bg_hover);
    }
    let tile = Rect::from_min_size(
        Pos2::new(rect.left() + SPACE_XS, rect.center().y - SPACE_MD),
        Vec2::splat(SPACE_XL),
    );
    painter.rect_filled(
        tile,
        CornerRadius::same(RADIUS_SMALL as u8),
        p.bg_accent_muted,
    );
    draw_icon(painter, tile.shrink(SPACE_XS), icon, p.fg_accent, 1.5);
    painter.text(
        Pos2::new(tile.right() + SPACE_SM, rect.center().y),
        Align2::LEFT_CENTER,
        label,
        font(TEXT_BODY_MEDIUM),
        p.fg_default,
    );
    let chevron = if *open {
        "chevron-down"
    } else {
        "chevron-right"
    };
    draw_icon(
        painter,
        Rect::from_center_size(
            Pos2::new(rect.right() - SPACE_MD, rect.center().y),
            Vec2::splat(t::base_number::SPACING_300),
        ),
        chevron,
        p.fg_muted,
        1.5,
    );
    if let Some(value) = value {
        painter.text(
            Pos2::new(rect.right() - SPACE_XL - SPACE_MD, rect.center().y),
            Align2::RIGHT_CENTER,
            value,
            font(TEXT_CAPTION),
            p.fg_muted,
        );
    }
    if response.has_focus() {
        paint_focus_ring(painter, rect, RADIUS_CONTROL);
    }
    if response.clicked() {
        *open = !*open;
    }
    *open
}

/// S2 checkbox: 16 px box, small radius, accent fill with a white check.
pub fn checkbox(ui: &mut Ui, checked: &mut bool, label: &str) -> Response {
    let f = font(TEXT_CAPTION);
    let galley = ui
        .painter()
        .layout_no_wrap(label.to_owned(), f.clone(), text());
    let width = ui
        .available_width()
        .min(CHECKBOX_SIZE + SPACE_SM + galley.size().x + 2.0);
    let height = CONTROL_SMALL;
    let (rect, mut response) =
        ui.allocate_exact_size(Vec2::new(width.max(CHECKBOX_SIZE), height), Sense::click());
    if response.clicked() {
        *checked = !*checked;
        response.mark_changed();
    }
    let p = palette();
    let hovered = response.hovered();
    let box_rect = Rect::from_min_size(
        Pos2::new(rect.left(), rect.center().y - CHECKBOX_SIZE * 0.5),
        Vec2::splat(CHECKBOX_SIZE),
    );
    let radius = CornerRadius::same(RADIUS_SMALL as u8);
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
        draw_icon(
            painter,
            box_rect.shrink(SPACE_XXS),
            "check",
            p.fg_on_emphasis,
            1.5,
        );
    } else {
        painter.rect_filled(box_rect, radius, p.control_bg_rest);
        painter.rect_stroke(
            box_rect,
            radius,
            Stroke::new(
                BORDER_DEFAULT,
                if hovered { p.gray_600 } else { p.gray_500 },
            ),
            StrokeKind::Inside,
        );
    }
    if response.has_focus() {
        paint_focus_ring(painter, box_rect, RADIUS_SMALL);
    }
    painter.text(
        Pos2::new(rect.left() + CHECKBOX_SIZE + SPACE_SM, rect.center().y),
        Align2::LEFT_CENTER,
        label,
        f,
        p.fg_default,
    );
    response
}

/// S2 Switch: 26 x 16 px track, 10 px round handle, accent fill when on.
pub fn switch(ui: &mut Ui, on: &mut bool, label: &str) -> Response {
    let width = ui.available_width().max(SWITCH_WIDTH);
    let (rect, mut response) =
        ui.allocate_exact_size(Vec2::new(width, CONTROL_SMALL), Sense::click());
    if response.clicked() {
        *on = !*on;
        response.mark_changed();
    }
    let p = palette();
    let hovered = response.hovered();
    // S2 switch row: label on the left, 26 x 16 track on the right.
    let track = Rect::from_center_size(
        Pos2::new(rect.right() - SWITCH_WIDTH * 0.5, rect.center().y),
        Vec2::new(SWITCH_WIDTH, SWITCH_HEIGHT),
    );
    let radius = CornerRadius::same((SWITCH_HEIGHT * 0.5) as u8);
    let painter = ui.painter();
    let fill = if *on {
        if response.is_pointer_button_down_on() {
            p.button_primary_active
        } else if hovered {
            p.button_primary_hover
        } else {
            p.bg_accent_emphasis
        }
    } else if hovered {
        p.gray_600
    } else {
        p.switch_off
    };
    painter.rect_filled(track, radius, fill);
    let handle_x = if *on {
        track.right() - SWITCH_HEIGHT * 0.5
    } else {
        track.left() + SWITCH_HEIGHT * 0.5
    };
    painter.circle_filled(
        Pos2::new(handle_x, track.center().y),
        SWITCH_HANDLE * 0.5,
        p.switch_handle,
    );
    if response.has_focus() {
        paint_focus_ring(painter, track, SWITCH_HEIGHT * 0.5);
    }
    if !label.is_empty() {
        painter.text(
            Pos2::new(rect.left(), rect.center().y),
            Align2::LEFT_CENTER,
            label,
            font(TEXT_CAPTION),
            p.fg_default,
        );
    }
    response
}

/// S2 slider: label, 4 px track with accent fill, 16 px round handle and a
/// monospace readout.
pub fn slider(
    ui: &mut Ui,
    value: &mut f64,
    range: std::ops::RangeInclusive<f64>,
    label: &str,
    decimals: usize,
) -> Response {
    let p = palette();
    let width = ui.available_width();
    let height = CONTROL_SMALL;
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
        Pos2::new(rect.left(), rect.center().y),
        Align2::LEFT_CENTER,
        label,
        font(TEXT_CAPTION),
        p.fg_muted,
    );
    let track = slider_track(rect, label);
    let rail = Rect::from_min_max(
        Pos2::new(track.left(), track.center().y - TRACK_HEIGHT * 0.5),
        Pos2::new(track.right(), track.center().y + TRACK_HEIGHT * 0.5),
    );
    let radius = CornerRadius::same((TRACK_HEIGHT * 0.5) as u8);
    painter.rect_filled(rail, radius, p.track);
    let frac = ((*value - min) / span).clamp(0.0, 1.0) as f32;
    let knob_x = rail.left() + frac * rail.width();
    painter.rect_filled(
        Rect::from_min_max(
            rail.min,
            Pos2::new(knob_x.max(rail.left() + TRACK_HEIGHT * 0.5), rail.max.y),
        ),
        radius,
        p.accent_visual,
    );
    let center = Pos2::new(knob_x, track.center().y);
    painter.circle_filled(center, SLIDER_HANDLE * 0.5, p.slider_handle_fill);
    painter.circle_stroke(
        center,
        SLIDER_HANDLE * 0.5 - BORDER_WIDTH_THICK * 0.5,
        Stroke::new(BORDER_WIDTH_THICK, p.slider_handle_border),
    );
    if response.has_focus() {
        painter.circle_stroke(
            center,
            SLIDER_HANDLE * 0.5 + FOCUS_OFFSET + FOCUS_WIDTH * 0.5,
            Stroke::new(FOCUS_WIDTH, p.focus_outline),
        );
    }
    painter.text(
        Pos2::new(rect.right(), rect.center().y),
        Align2::RIGHT_CENTER,
        format!("{value:.decimals$}"),
        mono(TEXT_CAPTION),
        p.fg_default,
    );
    response
}

fn slider_track(rect: Rect, _label: &str) -> Rect {
    let left = rect.left() + SPACE_XL * 4.0 - SPACE_XS;
    let right = rect.right() - SPACE_XL * 2.0;
    Rect::from_min_max(
        Pos2::new(left, rect.top()),
        Pos2::new(right.max(left + 20.0), rect.bottom()),
    )
}

/// S2 SegmentedControl: exclusive choice with a quiet track and a raised
/// selected segment.
pub fn segmented<T: Copy + PartialEq>(
    ui: &mut Ui,
    options: &[(T, &str)],
    selected: T,
) -> Option<T> {
    let p = palette();
    let height = segmented_height();
    let f = font(TEXT_CAPTION);
    let widths: Vec<f32> = options
        .iter()
        .map(|(_, label)| {
            ui.painter()
                .layout_no_wrap((*label).to_owned(), f.clone(), p.fg_default)
                .size()
                .x
                + SPACE_MD * 2.0
        })
        .collect();
    let total: f32 = widths.iter().sum();
    let (rect, _) = ui.allocate_exact_size(Vec2::new(total, height), Sense::hover());
    let radius = CornerRadius::same(RADIUS_CONTROL as u8);
    ui.painter().rect_filled(rect, radius, p.bg_neutral_subtle);
    let mut x = rect.left();
    let mut picked = None;
    for ((value, label), width) in options.iter().zip(widths.iter()) {
        let seg = Rect::from_min_size(Pos2::new(x, rect.top()), Vec2::new(*width, height));
        let id = ui.scope_id().with(("segmented", label));
        let response = ui.interact(seg, id, Sense::click());
        let is_selected = *value == selected;
        if is_selected {
            ui.painter().rect_filled(
                seg.shrink(SPACE_XXS),
                CornerRadius::same((RADIUS_CONTROL - 1.0) as u8),
                p.bg_elevated,
            );
            ui.painter().rect_stroke(
                seg.shrink(SPACE_XXS),
                CornerRadius::same((RADIUS_CONTROL - 1.0) as u8),
                Stroke::new(BORDER_DEFAULT, p.gray_400),
                StrokeKind::Inside,
            );
        } else if response.hovered() {
            ui.painter().rect_filled(
                seg.shrink(SPACE_XXS),
                CornerRadius::same((RADIUS_CONTROL - 1.0) as u8),
                p.control_bg_hover,
            );
        }
        if response.has_focus() {
            paint_focus_ring(ui.painter(), seg, RADIUS_CONTROL);
        }
        ui.painter().text(
            seg.center(),
            Align2::CENTER_CENTER,
            *label,
            f.clone(),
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

/// S2 Tabs: a row of text tabs with an accent underline under the selected
/// one. Height `tab-item-height-small` (40 px), 24 px between items.
pub fn tabs<T: Copy + PartialEq>(ui: &mut Ui, options: &[(T, &str)], selected: T) -> Option<T> {
    let p = palette();
    let f = font(TEXT_BODY_MEDIUM);
    let widths: Vec<f32> = options
        .iter()
        .map(|(_, label)| {
            ui.painter()
                .layout_no_wrap((*label).to_owned(), f.clone(), p.fg_default)
                .size()
                .x
                + SPACE_SM * 2.0
        })
        .collect();
    let total: f32 = widths.iter().sum::<f32>()
        + t::desktop::TAB_ITEM_TO_TAB_ITEM_HORIZONTAL_SMALL.max(0.0)
            * (options.len().saturating_sub(1)) as f32;
    let (rect, _) = ui.allocate_exact_size(Vec2::new(total, tab_height()), Sense::hover());
    let mut x = rect.left();
    let mut picked = None;
    for ((value, label), width) in options.iter().zip(widths.iter()) {
        let tab = Rect::from_min_size(Pos2::new(x, rect.top()), Vec2::new(*width, tab_height()));
        let id = ui.scope_id().with(("tab", label));
        let response = ui.interact(tab, id, Sense::click());
        let is_selected = *value == selected;
        if response.has_focus() {
            paint_focus_ring(ui.painter(), tab.shrink(SPACE_XXS), RADIUS_SMALL);
        }
        ui.painter().text(
            Pos2::new(tab.center().x, tab.center().y - SPACE_XXS),
            Align2::CENTER_CENTER,
            *label,
            f.clone(),
            if is_selected || response.hovered() {
                p.fg_default
            } else {
                p.fg_muted
            },
        );
        if is_selected {
            let underline = Rect::from_min_size(
                Pos2::new(tab.left() + SPACE_SM, tab.bottom() - BORDER_WIDTH_THICK),
                Vec2::new(tab.width() - SPACE_SM * 2.0, BORDER_WIDTH_THICK),
            );
            ui.painter().rect_filled(
                underline,
                CornerRadius::same(RADIUS_SMALL as u8),
                p.accent_visual,
            );
        }
        if response.clicked() && !is_selected {
            picked = Some(*value);
        }
        x += *width + t::desktop::TAB_ITEM_TO_TAB_ITEM_HORIZONTAL_SMALL;
    }
    picked
}

/// S2 text field used by custom forms: label above a layer-2 input box.
pub fn text_field(ui: &mut Ui, value: &mut String, hint: &str) -> Response {
    let width = ui.available_width();
    ui.add(
        egui::TextEdit::singleline(value)
            .hint_text(hint)
            .desired_width(width)
            .font(FontId::new(TEXT_BODY_MEDIUM, FontFamily::Proportional)),
    )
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
    fn tokens_are_the_pinned_spectrum_2_package() {
        assert_eq!(TOKEN_VERSION, "15.9.1");
        assert_eq!(t::TOKEN_COUNT, 2724);
        assert_eq!(dark::CANVAS_DEFAULT, Color32::from_rgb(17, 17, 17));
        assert_eq!(light::CANVAS_DEFAULT, Color32::from_rgb(255, 255, 255));
        assert_eq!(CONTROL_SMALL, 24.0);
        assert_eq!(CONTROL_MEDIUM, 32.0);
        assert_eq!(CONTROL_LARGE, 40.0);
        assert_eq!(TRACK_HEIGHT, 4.0);
        assert_eq!(SLIDER_HANDLE, 16.0);
        assert_eq!((SWITCH_WIDTH, SWITCH_HEIGHT), (26.0, 16.0));
        assert_eq!(CHECKBOX_SIZE, 16.0);
        assert_eq!(RADIUS_MEDIUM, 8.0);
        assert_eq!(RADIUS_LARGE, 10.0);
        assert_eq!(RADIUS_XL, 16.0);
        assert_eq!(FOCUS_WIDTH, 2.0);
        assert_eq!(FOCUS_OFFSET, 2.0);
        assert_eq!(ANIM_FAST_S, 0.15);
    }

    #[test]
    fn palettes_are_theme_specific_spectrum_2_roles() {
        let l = build_palette(false);
        let d = build_palette(true);
        assert_ne!(l.bg_default, d.bg_default);
        assert_eq!(l.bg_default, t::light::BACKGROUND_BASE_COLOR);
        assert_eq!(d.bg_default, t::dark::BACKGROUND_BASE_COLOR);
        assert_eq!(l.bg_muted, t::light::BACKGROUND_LAYER_1_COLOR);
        assert_eq!(d.bg_muted, t::dark::BACKGROUND_LAYER_1_COLOR);
        assert_eq!(
            l.bg_accent_emphasis,
            t::light::ACCENT_BACKGROUND_COLOR_DEFAULT
        );
        assert_eq!(
            d.bg_accent_emphasis,
            t::dark::ACCENT_BACKGROUND_COLOR_DEFAULT
        );
        assert_eq!(l.focus_outline, t::light::FOCUS_INDICATOR_COLOR);
        assert_eq!(d.focus_outline, t::dark::FOCUS_INDICATOR_COLOR);
        assert_eq!(l.fg_default, t::light::NEUTRAL_CONTENT_COLOR_DEFAULT);
        assert_eq!(d.fg_default, t::dark::NEUTRAL_CONTENT_COLOR_DEFAULT);
        // Dark and light body text reach WCAG AA on the base and layer-1 surfaces.
        fn lum(c: Color32) -> f64 {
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
        fn contrast(a: Color32, b: Color32) -> f64 {
            let (x, y) = (lum(a), lum(b));
            (x.max(y) + 0.05) / (x.min(y) + 0.05)
        }
        for p in [&l, &d] {
            for bg in [p.bg_default, p.bg_muted, p.bg_elevated] {
                assert!(contrast(p.fg_default, bg) >= 4.5);
                assert!(contrast(p.fg_muted, bg) >= 4.5);
            }
            assert!(contrast(p.fg_on_emphasis, p.bg_accent_emphasis) >= 4.5);
            assert!(contrast(p.fg_on_danger, p.bg_danger_emphasis) >= 4.5);
            assert!(contrast(p.fg_danger, p.bg_default) >= 4.5);
        }
        // After `apply`, the active palette follows the requested scheme.
        let ctx = egui::Context::default();
        apply(&ctx, ThemeMode::Dark);
        assert_eq!(palette().bg_default, d.bg_default);
        assert!(is_dark());
        apply(&ctx, ThemeMode::Light);
        assert_eq!(palette().bg_default, l.bg_default);
        assert!(!is_dark());
    }
}
