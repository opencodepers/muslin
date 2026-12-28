#![allow(dead_code)]
//! Muslin desktop primitive library (Spectrum 2).
//!
//! Names mirror `web/src/primitives.js` in snake_case so the shared
//! opencodepers components keep the same shape on every surface:
//! `button`, `icon_button`, `tabs`, `segmented_control`, `slider_field`,
//! `number_field`, `text_field`, `picker`, `combobox`, `switch`, `checkbox`,
//! `tooltip`, `section`, `disclosure`, `split_pane`, `table`, `badge`, `toast`,
//! `dialog`, `scroll_list`, `status_bar`, `toolbar`, `panel_header`.
//!
//! Each primitive takes a forced [`State`] so the workbench can show default,
//! hover, active, focus, disabled, error, empty and loading. Every colour, font
//! size, spacing step and radius comes from the generated token module through
//! [`crate::spectrum`]; nothing is typed by hand.

use crate::icons::draw_icon;
use crate::spectrum::*;
use crate::spectrum_tokens as t;
use eframe::egui::{
    self, Align2, Color32, CornerRadius, Layout, Pos2, Rect, Response, RichText, Sense, Stroke,
    StrokeKind, Ui, Vec2,
};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum State {
    Default,
    Hover,
    Active,
    Focus,
    Disabled,
    Loading,
    Error,
    Empty,
}

impl State {
    pub fn label(self) -> &'static str {
        match self {
            State::Default => "default",
            State::Hover => "hover",
            State::Active => "active",
            State::Focus => "focus",
            State::Disabled => "disabled",
            State::Loading => "loading",
            State::Error => "error",
            State::Empty => "empty",
        }
    }
}

fn clear() -> Color32 {
    alpha(palette().fg_default, 0)
}

fn pick(state: State, rest: Color32, hover: Color32, active: Color32) -> Color32 {
    match state {
        State::Hover | State::Focus => hover,
        State::Active => active,
        State::Disabled => palette().bg_disabled,
        _ => rest,
    }
}

fn border_for(state: State, error_border: Color32) -> Color32 {
    let p = palette();
    match state {
        State::Error => error_border,
        State::Disabled => p.border_disabled,
        State::Hover | State::Focus | State::Active => p.border_emphasis,
        _ => p.border_default,
    }
}

fn draw_clipped(ui: &Ui, rect: Rect, text: &str, size: f32, color: Color32, align: Align2) {
    let painter = ui.painter().with_clip_rect(rect);
    let x = match align.x() {
        egui::Align::Min => rect.left(),
        egui::Align::Center => rect.center().x,
        egui::Align::Max => rect.right(),
    };
    let y = match align.y() {
        egui::Align::Min => rect.top(),
        egui::Align::Center => rect.center().y,
        egui::Align::Max => rect.bottom(),
    };
    painter.text(Pos2::new(x, y), align, text, font(size), color);
}

// ---------------------------------------------------------------- Button / IconButton
pub fn button(ui: &mut Ui, label: &str, kind: &str, icon: &str, state: State) -> Response {
    let p = palette();
    let f = font(TEXT_BODY_MEDIUM);
    let galley = ui
        .painter()
        .layout_no_wrap(label.to_owned(), f.clone(), p.fg_default);
    let pad = if is_compact_density() {
        SPACE_SM
    } else {
        SPACE_MD
    };
    let icon_w = if icon.is_empty() {
        0.0
    } else {
        SPACE_LG + SPACE_XS
    };
    let width = galley.size().x + pad * 2.0 + icon_w;
    let (rect, response) =
        ui.allocate_exact_size(Vec2::new(width, control_height()), Sense::click());
    let radius = CornerRadius::same(RADIUS_CONTROL as u8);
    let disabled = state == State::Disabled;
    let (fill, fg, border) = if disabled {
        (p.bg_disabled, p.fg_disabled, p.border_disabled)
    } else {
        match kind {
            "accent" => {
                let fill = pick(
                    state,
                    p.bg_accent_emphasis,
                    p.button_primary_hover,
                    p.button_primary_active,
                );
                (fill, p.fg_on_emphasis, fill)
            }
            "danger" => {
                let fill = pick(
                    state,
                    p.bg_danger_emphasis,
                    p.button_danger_hover,
                    p.button_danger_active,
                );
                (fill, p.fg_on_danger, fill)
            }
            "quiet" => {
                let fill = pick(state, clear(), p.control_bg_hover, p.control_bg_active);
                (fill, p.fg_default, clear())
            }
            _ => (
                pick(
                    state,
                    p.control_bg_rest,
                    p.control_bg_hover,
                    p.control_bg_active,
                ),
                p.fg_default,
                border_for(state, p.border_danger_muted),
            ),
        }
    };
    let painter = ui.painter();
    if fill != clear() {
        painter.rect_filled(rect, radius, fill);
    }
    if border != clear() {
        painter.rect_stroke(
            rect,
            radius,
            Stroke::new(BORDER_DEFAULT, border),
            StrokeKind::Inside,
        );
    }
    if state == State::Focus {
        paint_focus_ring(painter, rect, RADIUS_CONTROL);
    }
    let mut left = rect.left() + pad;
    if state == State::Loading {
        let c = Pos2::new(left + SPACE_SM, rect.center().y);
        painter.circle_stroke(c, SPACE_XS, Stroke::new(BORDER_WIDTH_THICK, fg));
        left += icon_w;
    } else if !icon.is_empty() {
        let ir = Rect::from_center_size(
            Pos2::new(left + SPACE_SM, rect.center().y),
            Vec2::splat(SPACE_LG),
        );
        draw_icon(painter, ir, icon, fg, 1.5);
        left += icon_w;
    }
    painter.text(
        Pos2::new(left, rect.center().y),
        Align2::LEFT_CENTER,
        label,
        f,
        fg,
    );
    response
}

pub fn icon_button(ui: &mut Ui, icon: &str, selected: bool, state: State) -> Response {
    let p = palette();
    let (rect, response) = ui.allocate_exact_size(Vec2::splat(control_height()), Sense::click());
    let radius = CornerRadius::same(RADIUS_CONTROL as u8);
    let disabled = state == State::Disabled;
    let fill = if disabled {
        p.bg_disabled
    } else if selected {
        p.bg_accent_muted
    } else {
        pick(state, clear(), p.control_bg_hover, p.control_bg_active)
    };
    let fg = if disabled {
        p.fg_disabled
    } else if selected {
        p.fg_accent
    } else {
        p.fg_muted
    };
    let painter = ui.painter();
    if fill != clear() {
        painter.rect_filled(rect, radius, fill);
    }
    if state == State::Focus {
        paint_focus_ring(painter, rect, RADIUS_CONTROL);
    }
    draw_icon(painter, rect.shrink(SPACE_SM), icon, fg, 1.5);
    response
}

// ---------------------------------------------------------------- Badge / Tooltip
pub fn badge(ui: &mut Ui, label: &str, variant: &str) -> Response {
    let p = palette();
    let (fg, bg) = match variant {
        "accent" => (p.fg_on_emphasis, p.bg_accent_emphasis),
        "positive" => (p.fg_success, p.bg_success_muted),
        "notice" => (p.fg_attention, p.bg_attention_muted),
        "negative" => (p.fg_danger, p.bg_danger_muted),
        "info" => (p.fg_accent, p.bg_accent_muted),
        _ => (p.fg_muted, p.bg_neutral_subtle),
    };
    let f = font(TEXT_MICRO);
    let galley = ui.painter().layout_no_wrap(label.to_owned(), f.clone(), fg);
    let width = galley.size().x + SPACE_SM * 2.0;
    let height = SPACE_XL - SPACE_XXS;
    let (rect, response) = ui.allocate_exact_size(Vec2::new(width, height), Sense::hover());
    let radius = CornerRadius::same(RADIUS_CHIP as u8);
    ui.painter().rect_filled(rect, radius, bg);
    ui.painter()
        .text(rect.center(), Align2::CENTER_CENTER, label, f, fg);
    response
}

pub fn tooltip(ui: &mut Ui, text: &str) -> Response {
    let p = palette();
    let f = font(TEXT_CAPTION);
    let galley = ui
        .painter()
        .layout_no_wrap(text.to_owned(), f.clone(), p.fg_default);
    let width = galley.size().x + SPACE_MD * 2.0;
    let height = SPACE_XL + SPACE_XS;
    let (rect, response) = ui.allocate_exact_size(Vec2::new(width, height), Sense::hover());
    let radius = CornerRadius::same(RADIUS_SMALL as u8);
    ui.painter().rect_filled(rect, radius, p.bg_elevated);
    ui.painter().rect_stroke(
        rect,
        radius,
        Stroke::new(BORDER_DEFAULT, p.border_emphasis),
        StrokeKind::Inside,
    );
    ui.painter()
        .text(rect.center(), Align2::CENTER_CENTER, text, f, p.fg_default);
    response
}

// ---------------------------------------------------------------- Fields
fn field_shell(
    ui: &mut Ui,
    label: &str,
    state: State,
    hint: &str,
    error: bool,
) -> (f32, Rect, Rect, Rect) {
    let p = palette();
    let width = ui.available_width();
    let lh = label_row_height();
    let ch = control_height();
    let hh = SPACE_MD + SPACE_XXS;
    let gap = SPACE_XXS;
    let total = lh + gap + ch + gap + hh;
    let (whole, _) = ui.allocate_exact_size(Vec2::new(width, total), Sense::hover());
    let label_rect = Rect::from_min_size(whole.min, Vec2::new(width, lh));
    let input_rect = Rect::from_min_size(
        Pos2::new(whole.left(), label_rect.bottom() + gap),
        Vec2::new(width, ch),
    );
    let hint_rect = Rect::from_min_size(
        Pos2::new(whole.left(), input_rect.bottom() + gap),
        Vec2::new(width, hh),
    );
    let painter = ui.painter();
    painter.text(
        Pos2::new(label_rect.left(), label_rect.center().y),
        Align2::LEFT_CENTER,
        label,
        font(TEXT_CAPTION),
        if state == State::Disabled {
            p.fg_disabled
        } else {
            p.fg_default
        },
    );
    let radius = CornerRadius::same(RADIUS_CONTROL as u8);
    painter.rect_filled(
        input_rect,
        radius,
        if state == State::Disabled {
            p.bg_disabled
        } else {
            surface()
        },
    );
    painter.rect_stroke(
        input_rect,
        radius,
        Stroke::new(
            BORDER_DEFAULT,
            if error {
                p.border_danger_muted
            } else {
                border_for(state, p.border_danger_muted)
            },
        ),
        StrokeKind::Inside,
    );
    if state == State::Focus {
        paint_focus_ring(painter, input_rect, RADIUS_CONTROL);
    }
    if !hint.is_empty() {
        let c = if error { p.fg_danger } else { p.fg_muted };
        painter.text(
            Pos2::new(hint_rect.left(), hint_rect.center().y),
            Align2::LEFT_CENTER,
            if error {
                format!("! {hint}")
            } else {
                hint.to_owned()
            },
            font(TEXT_MICRO),
            if state == State::Disabled {
                p.fg_disabled
            } else {
                c
            },
        );
    }
    (ch, whole, input_rect, hint_rect)
}

fn input_text(ui: &Ui, rect: Rect, text: &str, placeholder: bool, state: State, right_pad: f32) {
    let p = palette();
    let color = if state == State::Disabled {
        p.fg_disabled
    } else if placeholder {
        p.fg_muted
    } else {
        p.fg_default
    };
    let inner = Rect::from_min_max(
        Pos2::new(rect.left() + SPACE_SM, rect.top()),
        Pos2::new(rect.right() - right_pad, rect.bottom()),
    );
    draw_clipped(ui, inner, text, TEXT_CAPTION, color, Align2::LEFT_CENTER);
}

pub fn text_field(
    ui: &mut Ui,
    label: &str,
    value: &str,
    placeholder: &str,
    state: State,
    hint: &str,
    error: bool,
) -> Rect {
    let (_, whole, input, _) = field_shell(ui, label, state, hint, error);
    let text = if value.is_empty() { placeholder } else { value };
    input_text(
        ui,
        input,
        text,
        value.is_empty() || state == State::Error && value.is_empty(),
        state,
        SPACE_SM,
    );
    whole
}

pub fn number_field(
    ui: &mut Ui,
    label: &str,
    value: &str,
    unit: &str,
    state: State,
    hint: &str,
    error: bool,
) -> Rect {
    let (_, whole, input, _) = field_shell(ui, label, state, hint, error);
    let p = palette();
    input_text(ui, input, value, value.is_empty(), state, SPACE_XL);
    if !unit.is_empty() {
        let painter = ui.painter().with_clip_rect(input);
        painter.text(
            Pos2::new(input.right() - SPACE_SM, input.center().y),
            Align2::RIGHT_CENTER,
            unit,
            font(TEXT_MICRO),
            p.fg_muted,
        );
    }
    whole
}

pub fn picker(ui: &mut Ui, label: &str, value: &str, state: State, hint: &str) -> Rect {
    let (_, whole, input, _) = field_shell(ui, label, state, hint, false);
    let p = palette();
    input_text(ui, input, value, false, state, SPACE_XL + SPACE_XS);
    let icon_rect = Rect::from_center_size(
        Pos2::new(input.right() - SPACE_MD, input.center().y),
        Vec2::splat(SPACE_MD),
    );
    draw_icon(
        ui.painter(),
        icon_rect,
        "chevron-down",
        if state == State::Disabled {
            p.fg_disabled
        } else {
            p.fg_muted
        },
        1.5,
    );
    whole
}

#[allow(clippy::too_many_arguments)]
pub fn combobox(
    ui: &mut Ui,
    label: &str,
    value: &str,
    placeholder: &str,
    options: &[&str],
    open: bool,
    error: Option<&str>,
    state: State,
) -> Rect {
    let shown = options.get(..3).unwrap_or(options);
    let (_, whole, input, _) = field_shell(
        ui,
        label,
        if error.is_some() { State::Error } else { state },
        error.unwrap_or(""),
        error.is_some(),
    );
    let p = palette();
    let text = if value.is_empty() { placeholder } else { value };
    input_text(
        ui,
        input,
        text,
        value.is_empty(),
        state,
        SPACE_XL + SPACE_XS,
    );
    draw_icon(
        ui.painter(),
        Rect::from_center_size(
            Pos2::new(input.right() - SPACE_MD, input.center().y),
            Vec2::splat(SPACE_MD),
        ),
        "chevron-down",
        p.fg_muted,
        1.5,
    );
    let mut bottom = whole.bottom();
    if open && !shown.is_empty() {
        let list_h = SPACE_XS + shown.len() as f32 * table_row_height();
        let (list, _) = ui.allocate_exact_size(Vec2::new(whole.width(), list_h), Sense::hover());
        let radius = CornerRadius::same(RADIUS_CONTROL as u8);
        ui.painter().rect_filled(list, radius, surface_2());
        ui.painter().rect_stroke(
            list,
            radius,
            Stroke::new(BORDER_DEFAULT, p.border_default),
            StrokeKind::Inside,
        );
        let mut y = list.top() + SPACE_XS;
        for opt in shown {
            let row = Rect::from_min_size(
                Pos2::new(list.left() + SPACE_XS, y),
                Vec2::new(list.width() - SPACE_XS * 2.0, table_row_height()),
            );
            let selected = *opt == value;
            if selected {
                ui.painter().rect_filled(
                    row,
                    CornerRadius::same(RADIUS_SMALL as u8),
                    p.bg_neutral_subtle,
                );
            }
            draw_clipped(
                ui,
                row.shrink2(Vec2::new(SPACE_SM, 0.0)),
                opt,
                TEXT_CAPTION,
                p.fg_default,
                Align2::LEFT_CENTER,
            );
            y += table_row_height();
        }
        bottom = list.bottom();
    }
    Rect::from_min_max(whole.min, Pos2::new(whole.right(), bottom))
}

// ---------------------------------------------------------------- Toggles
pub fn switch(ui: &mut Ui, label: &str, on: bool, state: State) -> Response {
    let p = palette();
    let width = ui.available_width();
    let (rect, response) =
        ui.allocate_exact_size(Vec2::new(width, control_height()), Sense::click());
    let disabled = state == State::Disabled;
    let track = Rect::from_center_size(
        Pos2::new(rect.right() - SWITCH_WIDTH * 0.5, rect.center().y),
        Vec2::new(SWITCH_WIDTH, SWITCH_HEIGHT),
    );
    let radius = CornerRadius::same((SWITCH_HEIGHT * 0.5) as u8);
    let fill = if disabled {
        p.bg_disabled
    } else if on {
        pick(
            state,
            p.bg_accent_emphasis,
            p.button_primary_hover,
            p.button_primary_active,
        )
    } else {
        pick(state, p.gray_500, p.gray_600, p.gray_600)
    };
    let painter = ui.painter();
    painter.text(
        Pos2::new(rect.left(), rect.center().y),
        Align2::LEFT_CENTER,
        label,
        font(TEXT_CAPTION),
        if disabled {
            p.fg_disabled
        } else {
            p.fg_default
        },
    );
    painter.rect_filled(track, radius, fill);
    let handle_x = if on {
        track.right() - SWITCH_HEIGHT * 0.5
    } else {
        track.left() + SWITCH_HEIGHT * 0.5
    };
    painter.circle_filled(
        Pos2::new(handle_x, track.center().y),
        SWITCH_HANDLE * 0.5,
        if disabled {
            p.fg_muted
        } else {
            p.switch_handle
        },
    );
    if state == State::Focus {
        paint_focus_ring(painter, track, SWITCH_HEIGHT * 0.5);
    }
    response
}

pub fn checkbox(ui: &mut Ui, label: &str, checked: bool, state: State) -> Response {
    let p = palette();
    let width = ui.available_width();
    let (rect, response) =
        ui.allocate_exact_size(Vec2::new(width, control_height()), Sense::click());
    let disabled = state == State::Disabled;
    let b = Rect::from_center_size(
        Pos2::new(rect.left() + CHECKBOX_SIZE * 0.5, rect.center().y),
        Vec2::splat(CHECKBOX_SIZE),
    );
    let radius = CornerRadius::same(RADIUS_SMALL as u8);
    let painter = ui.painter();
    if checked {
        let fill = if disabled {
            p.bg_disabled
        } else {
            pick(
                state,
                p.control_checked,
                p.control_checked_hover,
                p.control_checked_active,
            )
        };
        painter.rect_filled(b, radius, fill);
        draw_icon(
            painter,
            b.shrink(SPACE_XXS),
            "check",
            if disabled {
                p.fg_disabled
            } else {
                p.fg_on_emphasis
            },
            1.5,
        );
    } else {
        painter.rect_filled(
            b,
            radius,
            if disabled {
                p.bg_disabled
            } else {
                p.control_bg_rest
            },
        );
        painter.rect_stroke(
            b,
            radius,
            Stroke::new(
                BORDER_DEFAULT,
                if state == State::Error {
                    p.border_danger_muted
                } else {
                    border_for(state, p.border_danger_muted)
                },
            ),
            StrokeKind::Inside,
        );
    }
    if state == State::Focus {
        paint_focus_ring(painter, b, RADIUS_SMALL);
    }
    painter.text(
        Pos2::new(b.right() + SPACE_SM, rect.center().y),
        Align2::LEFT_CENTER,
        label,
        font(TEXT_CAPTION),
        if state == State::Error {
            p.fg_danger
        } else if disabled {
            p.fg_disabled
        } else {
            p.fg_default
        },
    );
    response
}

// ---------------------------------------------------------------- Slider with number field
#[allow(clippy::too_many_arguments)]
pub fn slider_field(
    ui: &mut Ui,
    label: &str,
    value: f64,
    min: f64,
    max: f64,
    unit: &str,
    state: State,
    hint: &str,
    error: bool,
) -> Rect {
    let p = palette();
    let width = ui.available_width();
    let lh = label_row_height();
    let ch = control_height();
    let hh = SPACE_MD + SPACE_XXS;
    let gap = SPACE_XXS;
    let total = lh + gap + ch + gap + hh;
    let (whole, _) = ui.allocate_exact_size(Vec2::new(width, total), Sense::hover());
    let disabled = state == State::Disabled;
    let painter = ui.painter();
    painter.text(
        Pos2::new(whole.left(), whole.top() + lh * 0.5),
        Align2::LEFT_CENTER,
        label,
        font(TEXT_CAPTION),
        if disabled {
            p.fg_disabled
        } else {
            p.fg_default
        },
    );
    if !hint.is_empty() {
        painter.text(
            Pos2::new(whole.right(), whole.top() + lh * 0.5),
            Align2::RIGHT_CENTER,
            hint,
            font(TEXT_MICRO),
            if error { p.fg_danger } else { p.fg_muted },
        );
    }
    let row_top = whole.top() + lh + gap;
    let num_w = SPACE_XL * 3.0;
    let num_rect = Rect::from_min_size(
        Pos2::new(whole.right() - num_w, row_top),
        Vec2::new(num_w, ch),
    );
    let track_area = Rect::from_min_max(
        Pos2::new(whole.left(), row_top + SPACE_XS),
        Pos2::new(num_rect.left() - SPACE_MD, row_top + ch - SPACE_XS),
    );
    let frac = if max > min {
        ((value - min) / (max - min)).clamp(0.0, 1.0) as f32
    } else {
        0.0
    };
    let center_y = track_area.center().y;
    let rail = Rect::from_min_max(
        Pos2::new(track_area.left(), center_y - TRACK_HEIGHT * 0.5),
        Pos2::new(track_area.right(), center_y + TRACK_HEIGHT * 0.5),
    );
    let radius = CornerRadius::same((TRACK_HEIGHT * 0.5) as u8);
    painter.rect_filled(rail, radius, if disabled { p.bg_disabled } else { p.track });
    let knob_x = rail.left() + frac * rail.width();
    let fill = if disabled {
        p.fg_disabled
    } else {
        p.accent_visual
    };
    painter.rect_filled(
        Rect::from_min_max(
            rail.min,
            Pos2::new(knob_x.max(rail.left() + TRACK_HEIGHT * 0.5), rail.max.y),
        ),
        radius,
        fill,
    );
    let center = Pos2::new(knob_x, center_y);
    painter.circle_filled(
        center,
        SLIDER_HANDLE * 0.5,
        if disabled {
            p.bg_disabled
        } else {
            p.slider_handle_fill
        },
    );
    painter.circle_stroke(
        center,
        SLIDER_HANDLE * 0.5 - BORDER_WIDTH_THICK * 0.5,
        Stroke::new(
            BORDER_WIDTH_THICK,
            if disabled {
                p.border_disabled
            } else {
                p.slider_handle_border
            },
        ),
    );
    if state == State::Focus {
        painter.circle_stroke(
            center,
            SLIDER_HANDLE * 0.5 + FOCUS_OFFSET + FOCUS_WIDTH * 0.5,
            Stroke::new(FOCUS_WIDTH, p.focus_outline),
        );
    }
    // Number field next to the slider.
    let nr = CornerRadius::same(RADIUS_CONTROL as u8);
    painter.rect_filled(
        num_rect,
        nr,
        if disabled { p.bg_disabled } else { surface() },
    );
    painter.rect_stroke(
        num_rect,
        nr,
        Stroke::new(
            BORDER_DEFAULT,
            if error {
                p.border_danger_muted
            } else {
                border_for(state, p.border_danger_muted)
            },
        ),
        StrokeKind::Inside,
    );
    if state == State::Focus {
        paint_focus_ring(painter, num_rect, RADIUS_CONTROL);
    }
    let value_text = if unit.is_empty() {
        format!("{value:.0}")
    } else {
        format!("{value:.0} {unit}")
    };
    draw_clipped(
        ui,
        num_rect.shrink2(Vec2::new(SPACE_SM, 0.0)),
        &value_text,
        TEXT_CAPTION,
        if disabled {
            p.fg_disabled
        } else {
            p.fg_default
        },
        Align2::RIGHT_CENTER,
    );
    if error && !hint.is_empty() {
        painter.text(
            Pos2::new(whole.left(), whole.bottom() - hh * 0.5),
            Align2::LEFT_CENTER,
            format!("! {hint}"),
            font(TEXT_MICRO),
            p.fg_danger,
        );
    }
    if state == State::Focus {
        paint_focus_ring(
            painter,
            Rect::from_min_max(
                Pos2::new(whole.left(), row_top),
                Pos2::new(whole.right(), row_top + ch),
            ),
            RADIUS_SMALL,
        );
    }
    whole
}

// ---------------------------------------------------------------- Tabs / SegmentedControl
pub fn tabs(ui: &mut Ui, items: &[&str], selected: usize, state: State) -> Rect {
    let p = palette();
    let width = ui.available_width();
    let h = tab_height();
    let (rect, _) = ui.allocate_exact_size(Vec2::new(width, h), Sense::hover());
    let f = font(TEXT_CAPTION);
    let mut x = rect.left();
    let painter = ui.painter();
    painter.line_segment(
        [
            Pos2::new(rect.left(), rect.bottom() - BORDER_DEFAULT),
            Pos2::new(rect.right(), rect.bottom() - BORDER_DEFAULT),
        ],
        Stroke::new(BORDER_DEFAULT, p.border_default),
    );
    for (i, item) in items.iter().enumerate() {
        let galley = painter.layout_no_wrap((*item).to_owned(), f.clone(), p.fg_default);
        let w = galley.size().x + SPACE_LG;
        let tab = Rect::from_min_size(Pos2::new(x, rect.top()), Vec2::new(w, h));
        let is_sel = i == selected;
        let disabled = state == State::Disabled && i == 1;
        let color = if disabled {
            p.fg_disabled
        } else if is_sel {
            p.fg_default
        } else {
            p.fg_muted
        };
        draw_clipped(
            ui,
            tab.shrink2(Vec2::new(SPACE_SM, 0.0)),
            item,
            TEXT_CAPTION,
            color,
            Align2::CENTER_CENTER,
        );
        if is_sel {
            let u = Rect::from_min_size(
                Pos2::new(tab.left() + SPACE_SM, tab.bottom() - BORDER_WIDTH_THICK),
                Vec2::new(w - SPACE_SM * 2.0, BORDER_WIDTH_THICK),
            );
            painter.rect_filled(
                u,
                CornerRadius::same(RADIUS_SMALL as u8),
                if disabled {
                    p.fg_disabled
                } else {
                    p.accent_visual
                },
            );
        }
        if state == State::Focus && is_sel {
            paint_focus_ring(painter, tab.shrink(SPACE_XXS), RADIUS_SMALL);
        }
        x += w;
    }
    rect
}

pub fn segmented_control(ui: &mut Ui, items: &[&str], selected: usize, state: State) -> Rect {
    let p = palette();
    let f = font(TEXT_CAPTION);
    let h = segmented_height();
    let pad = SPACE_XXS;
    let widths: Vec<f32> = items
        .iter()
        .map(|label| {
            ui.painter()
                .layout_no_wrap((*label).to_owned(), f.clone(), p.fg_default)
                .size()
                .x
                + SPACE_MD * 2.0
        })
        .collect();
    let total: f32 = widths.iter().sum::<f32>() + pad * 2.0;
    let (rect, _) = ui.allocate_exact_size(Vec2::new(total, h), Sense::hover());
    let radius = CornerRadius::same(RADIUS_CONTROL as u8);
    let painter = ui.painter();
    let disabled = state == State::Disabled;
    painter.rect_filled(rect, radius, p.bg_neutral_subtle);
    painter.rect_stroke(
        rect,
        radius,
        Stroke::new(BORDER_DEFAULT, p.border_default),
        StrokeKind::Inside,
    );
    let mut x = rect.left() + pad;
    for (i, (item, w)) in items.iter().zip(widths.iter()).enumerate() {
        let seg = Rect::from_min_size(Pos2::new(x, rect.top() + pad), Vec2::new(*w, h - pad * 2.0));
        let is_sel = i == selected;
        if is_sel {
            let fill = if disabled {
                p.bg_disabled
            } else {
                pick(state, surface(), p.control_bg_hover, p.control_bg_active)
            };
            painter.rect_filled(seg, CornerRadius::same(RADIUS_SMALL as u8), fill);
            if state == State::Focus {
                paint_focus_ring(painter, seg, RADIUS_SMALL);
            }
        }
        let color = if disabled {
            p.fg_disabled
        } else if is_sel {
            p.fg_default
        } else {
            p.fg_muted
        };
        draw_clipped(ui, seg, item, TEXT_CAPTION, color, Align2::CENTER_CENTER);
        x += w;
    }
    rect
}

// ---------------------------------------------------------------- Disclosure / Section
pub fn disclosure(ui: &mut Ui, label: &str, open: bool, state: State) -> Response {
    let p = palette();
    let width = ui.available_width();
    let (rect, response) =
        ui.allocate_exact_size(Vec2::new(width, control_height()), Sense::click());
    let disabled = state == State::Disabled;
    let fill = pick(state, surface(), p.control_bg_hover, p.control_bg_active);
    let painter = ui.painter();
    painter.rect_filled(rect, CornerRadius::same(RADIUS_CONTROL as u8), fill);
    let tile = Rect::from_center_size(
        Pos2::new(rect.left() + SPACE_LG, rect.center().y),
        Vec2::splat(SPACE_LG + SPACE_XS),
    );
    painter.rect_filled(
        tile,
        CornerRadius::same(RADIUS_SMALL as u8),
        if disabled {
            p.bg_disabled
        } else {
            p.bg_accent_muted
        },
    );
    draw_icon(
        painter,
        tile.shrink(SPACE_XXS),
        "folder-open",
        if disabled { p.fg_disabled } else { p.fg_accent },
        1.5,
    );
    let text_rect = Rect::from_min_max(
        Pos2::new(tile.right() + SPACE_SM, rect.top()),
        Pos2::new(rect.right() - SPACE_XL, rect.bottom()),
    );
    draw_clipped(
        ui,
        text_rect,
        label,
        TEXT_CAPTION,
        if disabled {
            p.fg_disabled
        } else {
            p.fg_default
        },
        Align2::LEFT_CENTER,
    );
    draw_icon(
        painter,
        Rect::from_center_size(
            Pos2::new(rect.right() - SPACE_MD, rect.center().y),
            Vec2::splat(SPACE_MD),
        ),
        if open {
            "chevron-down"
        } else {
            "chevron-right"
        },
        if disabled { p.fg_disabled } else { p.fg_muted },
        1.5,
    );
    if state == State::Focus {
        paint_focus_ring(painter, rect, RADIUS_CONTROL);
    }
    response
}

/// A titled section: disclosure row plus an optional body block.
pub fn section(ui: &mut Ui, title: &str, value: &str, open: bool, body: impl FnOnce(&mut Ui)) {
    let p = palette();
    let title_text = if value.is_empty() {
        title.to_owned()
    } else {
        format!("{title}   {value}")
    };
    disclosure(ui, &title_text, open, State::Default);
    if open {
        let frame = egui::Frame::new()
            .fill(surface_2())
            .stroke(Stroke::new(BORDER_DEFAULT, p.border_default))
            .corner_radius(CornerRadius::same(RADIUS_CONTROL as u8))
            .inner_margin(egui::Margin::same(panel_padding() as i8));
        frame.show(ui, |ui| body(ui));
    }
}

// ---------------------------------------------------------------- Layout primitives
pub fn panel_header(ui: &mut Ui, title: &str, subtitle: &str, badge_text: &str) {
    let p = palette();
    let width = ui.available_width();
    let h = SPACE_XL * 2.0 + SPACE_SM;
    let (rect, _) = ui.allocate_exact_size(Vec2::new(width, h), Sense::hover());
    ui.painter()
        .rect_filled(rect, CornerRadius::same(RADIUS_CONTROL as u8), surface_2());
    ui.painter().rect_stroke(
        rect,
        CornerRadius::same(RADIUS_CONTROL as u8),
        Stroke::new(BORDER_DEFAULT, p.border_default),
        StrokeKind::Inside,
    );
    draw_icon(
        ui.painter(),
        Rect::from_center_size(
            Pos2::new(rect.left() + SPACE_LG, rect.center().y),
            Vec2::splat(SPACE_LG),
        ),
        "layers",
        p.fg_accent,
        1.5,
    );
    let text_rect = Rect::from_min_max(
        Pos2::new(rect.left() + SPACE_XL + SPACE_SM, rect.top()),
        Pos2::new(rect.right() - SPACE_XL * 4.0, rect.bottom()),
    );
    ui.painter().text(
        Pos2::new(text_rect.left(), rect.top() + h * 0.36),
        Align2::LEFT_CENTER,
        title,
        font(TEXT_BODY_MEDIUM),
        p.fg_default,
    );
    ui.painter().text(
        Pos2::new(text_rect.left(), rect.top() + h * 0.7),
        Align2::LEFT_CENTER,
        subtitle,
        font(TEXT_MICRO),
        p.fg_muted,
    );
    if !badge_text.is_empty() {
        let f = font(TEXT_MICRO);
        let w = ui
            .painter()
            .layout_no_wrap(badge_text.to_owned(), f.clone(), p.fg_on_emphasis)
            .size()
            .x
            + SPACE_SM * 2.0;
        let br = Rect::from_min_size(
            Pos2::new(
                rect.right() - w - SPACE_SM,
                rect.center().y - SPACE_MD * 0.5,
            ),
            Vec2::new(w, SPACE_MD),
        );
        ui.painter().rect_filled(
            br,
            CornerRadius::same(RADIUS_CHIP as u8),
            p.bg_accent_emphasis,
        );
        ui.painter().text(
            br.center(),
            Align2::CENTER_CENTER,
            badge_text,
            f,
            p.fg_on_emphasis,
        );
    }
}

pub fn toolbar(ui: &mut Ui, left: &str, title: &str, subtitle: &str, badge_text: &str) -> Rect {
    let p = palette();
    let width = ui.available_width();
    let pad_y = if is_compact_density() {
        SPACE_XS
    } else {
        SPACE_SM
    };
    let h = control_height() + pad_y * 2.0;
    let (rect, _) = ui.allocate_exact_size(Vec2::new(width, h), Sense::hover());
    ui.painter()
        .rect_filled(rect, CornerRadius::ZERO, surface());
    ui.painter().line_segment(
        [rect.left_bottom(), rect.right_bottom()],
        Stroke::new(BORDER_DEFAULT, p.border_default),
    );
    let f_title = font(TEXT_BODY_MEDIUM);
    let f_sub = font(TEXT_MICRO);
    let title_w = ui
        .painter()
        .layout_no_wrap(title.to_owned(), f_title.clone(), p.fg_default)
        .size()
        .x;
    let sub_w = ui
        .painter()
        .layout_no_wrap(subtitle.to_owned(), f_sub.clone(), p.fg_muted)
        .size()
        .x;
    let block_w = title_w.max(sub_w);
    let block_x = (rect.center().x - block_w * 0.5).max(rect.left() + SPACE_XL * 4.0);
    ui.painter().text(
        Pos2::new(block_x, rect.center().y - SPACE_XS),
        Align2::LEFT_CENTER,
        title,
        f_title,
        p.fg_default,
    );
    ui.painter().text(
        Pos2::new(block_x, rect.center().y + SPACE_SM),
        Align2::LEFT_CENTER,
        subtitle,
        f_sub,
        p.fg_muted,
    );
    ui.painter().text(
        Pos2::new(rect.left() + SPACE_MD, rect.center().y),
        Align2::LEFT_CENTER,
        left,
        font(TEXT_CAPTION),
        p.fg_default,
    );
    if !badge_text.is_empty() {
        let f = font(TEXT_MICRO);
        let w = ui
            .painter()
            .layout_no_wrap(badge_text.to_owned(), f.clone(), p.fg_muted)
            .size()
            .x
            + SPACE_SM * 2.0;
        let br = Rect::from_min_size(
            Pos2::new(
                rect.right() - w - SPACE_MD,
                rect.center().y - SPACE_MD * 0.5,
            ),
            Vec2::new(w, SPACE_MD),
        );
        ui.painter().rect_filled(
            br,
            CornerRadius::same(RADIUS_CHIP as u8),
            p.bg_neutral_subtle,
        );
        ui.painter().text(
            br.center(),
            Align2::CENTER_CENTER,
            badge_text,
            f,
            p.fg_muted,
        );
    }
    rect
}

pub fn status_bar(ui: &mut Ui, left: &str, right: &str) {
    let p = palette();
    let width = ui.available_width();
    let h = t::density_comfortable::STATUSBAR_MIN_HEIGHT + SPACE_XS;
    let (rect, _) = ui.allocate_exact_size(Vec2::new(width, h), Sense::hover());
    ui.painter()
        .rect_filled(rect, CornerRadius::ZERO, surface());
    ui.painter().line_segment(
        [rect.left_top(), rect.right_top()],
        Stroke::new(BORDER_DEFAULT, p.border_default),
    );
    let left_rect = Rect::from_min_max(
        Pos2::new(rect.left() + SPACE_MD, rect.top()),
        Pos2::new(rect.center().x, rect.bottom()),
    );
    let right_rect = Rect::from_min_max(
        Pos2::new(rect.center().x, rect.top()),
        Pos2::new(rect.right() - SPACE_MD, rect.bottom()),
    );
    draw_clipped(
        ui,
        left_rect,
        left,
        TEXT_MICRO,
        p.fg_muted,
        Align2::LEFT_CENTER,
    );
    draw_clipped(
        ui,
        right_rect,
        right,
        TEXT_MICRO,
        p.fg_muted,
        Align2::RIGHT_CENTER,
    );
}

pub fn table(
    ui: &mut Ui,
    columns: &[&str],
    rows: &[Vec<&str>],
    selected: Option<usize>,
    state: State,
) {
    let p = palette();
    let width = ui.available_width();
    let header_h = table_header_height();
    let row_h = table_row_height();
    let body_rows = if state == State::Empty || state == State::Loading {
        1
    } else {
        rows.len()
    };
    let total = header_h + body_rows as f32 * row_h + SPACE_XS;
    let (rect, _) = ui.allocate_exact_size(Vec2::new(width, total), Sense::hover());
    let radius = CornerRadius::same(RADIUS_CONTROL as u8);
    ui.painter().rect_filled(rect, radius, surface());
    ui.painter().rect_stroke(
        rect,
        radius,
        Stroke::new(BORDER_DEFAULT, p.border_default),
        StrokeKind::Inside,
    );
    let cols = columns.len().max(1);
    let col_w = rect.width() / cols as f32;
    for (c, col) in columns.iter().enumerate() {
        let cell = Rect::from_min_size(
            Pos2::new(rect.left() + col_w * c as f32, rect.top()),
            Vec2::new(col_w, header_h),
        );
        let align = if c == 0 {
            Align2::LEFT_CENTER
        } else {
            Align2::RIGHT_CENTER
        };
        let inner = cell.shrink2(Vec2::new(SPACE_SM, 0.0));
        draw_clipped(ui, inner, col, TEXT_MICRO, p.fg_muted, align);
    }
    ui.painter().line_segment(
        [
            Pos2::new(rect.left(), rect.top() + header_h),
            Pos2::new(rect.right(), rect.top() + header_h),
        ],
        Stroke::new(BORDER_DEFAULT, p.border_default),
    );
    if state == State::Empty {
        let inner = Rect::from_min_size(
            Pos2::new(rect.left(), rect.top() + header_h),
            Vec2::new(rect.width(), row_h),
        );
        draw_clipped(
            ui,
            inner,
            "No graded sizes yet",
            TEXT_CAPTION,
            p.fg_muted,
            Align2::CENTER_CENTER,
        );
    } else if state == State::Loading {
        let inner = Rect::from_min_size(
            Pos2::new(rect.left(), rect.top() + header_h),
            Vec2::new(rect.width(), row_h),
        );
        draw_clipped(
            ui,
            inner,
            "Loading rows...",
            TEXT_CAPTION,
            p.fg_muted,
            Align2::CENTER_CENTER,
        );
    } else {
        for (r, row) in rows.iter().enumerate() {
            let y = rect.top() + header_h + row_h * r as f32;
            let row_rect =
                Rect::from_min_size(Pos2::new(rect.left(), y), Vec2::new(rect.width(), row_h));
            if selected == Some(r) {
                ui.painter().rect_filled(
                    row_rect.shrink2(Vec2::new(SPACE_XXS, SPACE_XXS)),
                    CornerRadius::same(RADIUS_SMALL as u8),
                    p.bg_accent_emphasis,
                );
            }
            for (c, cell_text) in row.iter().take(cols).enumerate() {
                let cell = Rect::from_min_size(
                    Pos2::new(rect.left() + col_w * c as f32, y),
                    Vec2::new(col_w, row_h),
                );
                let inner = cell.shrink2(Vec2::new(SPACE_SM, 0.0));
                let (align, color) = if selected == Some(r) {
                    if c == 0 {
                        (Align2::LEFT_CENTER, p.fg_on_emphasis)
                    } else {
                        (Align2::RIGHT_CENTER, p.fg_on_emphasis)
                    }
                } else if c == 0 {
                    (Align2::LEFT_CENTER, p.fg_default)
                } else {
                    (Align2::RIGHT_CENTER, p.fg_default)
                };
                draw_clipped(ui, inner, cell_text, TEXT_CAPTION, color, align);
            }
        }
    }
}

pub fn toast(ui: &mut Ui, message: &str, variant: &str, action: &str) {
    let p = palette();
    let width = ui.available_width();
    let h = control_height() + SPACE_SM;
    let (rect, _) = ui.allocate_exact_size(Vec2::new(width, h), Sense::hover());
    let radius = CornerRadius::same(RADIUS_CONTROL as u8);
    ui.painter().rect_filled(rect, radius, surface_2());
    ui.painter().rect_stroke(
        rect,
        radius,
        Stroke::new(BORDER_DEFAULT, p.border_default),
        StrokeKind::Inside,
    );
    let (icon, color) = match variant {
        "negative" => ("triangle-alert", p.fg_danger),
        "notice" => ("triangle-alert", p.fg_attention),
        _ => ("check", p.fg_success),
    };
    draw_icon(
        ui.painter(),
        Rect::from_center_size(
            Pos2::new(rect.left() + SPACE_LG, rect.center().y),
            Vec2::splat(SPACE_LG),
        ),
        icon,
        color,
        1.5,
    );
    let right_pad = if action.is_empty() {
        SPACE_MD
    } else {
        SPACE_XL * 3.0
    };
    let text_rect = Rect::from_min_max(
        Pos2::new(rect.left() + SPACE_XL + SPACE_XS, rect.top()),
        Pos2::new(rect.right() - right_pad, rect.bottom()),
    );
    draw_clipped(
        ui,
        text_rect,
        message,
        TEXT_CAPTION,
        p.fg_default,
        Align2::LEFT_CENTER,
    );
    if !action.is_empty() {
        let f = font(TEXT_CAPTION);
        let w = ui
            .painter()
            .layout_no_wrap(action.to_owned(), f.clone(), p.fg_accent)
            .size()
            .x
            + SPACE_SM * 2.0;
        let ar = Rect::from_center_size(
            Pos2::new(rect.right() - w * 0.5 - SPACE_MD, rect.center().y),
            Vec2::new(w, control_height() - SPACE_XS),
        );
        ui.painter().rect_filled(
            ar,
            CornerRadius::same(RADIUS_SMALL as u8),
            p.bg_neutral_subtle,
        );
        ui.painter()
            .text(ar.center(), Align2::CENTER_CENTER, action, f, p.fg_accent);
    }
}

pub fn dialog(ui: &mut Ui, title: &str, body: &str, footer: &str, width_hint: f32) {
    let p = palette();
    let width = ui
        .available_width()
        .min(width_hint)
        .max(SPLIT_MIN_WIDTH_FALLBACK);
    let pad = panel_padding() * 2.0;
    let h = SPACE_XL * 2.0 + SPACE_LG + SPACE_XL + control_height() + pad;
    let (rect, _) = ui.allocate_exact_size(Vec2::new(width, h), Sense::hover());
    let radius = CornerRadius::same(RADIUS_DIALOG as u8);
    ui.painter().rect_filled(rect, radius, p.bg_elevated);
    ui.painter().rect_stroke(
        rect,
        radius,
        Stroke::new(BORDER_DEFAULT, p.border_emphasis),
        StrokeKind::Inside,
    );
    let inner = rect.shrink(pad * 0.5);
    ui.painter().text(
        Pos2::new(inner.left(), inner.top() + SPACE_MD),
        Align2::LEFT_CENTER,
        title,
        font(TEXT_BODY_LARGE),
        p.fg_default,
    );
    draw_icon(
        ui.painter(),
        Rect::from_center_size(
            Pos2::new(inner.right() - SPACE_SM, inner.top() + SPACE_MD),
            Vec2::splat(SPACE_MD),
        ),
        "x",
        p.fg_muted,
        1.5,
    );
    let body_rect = Rect::from_min_max(
        Pos2::new(inner.left(), inner.top() + SPACE_XL * 1.5),
        Pos2::new(inner.right(), inner.bottom() - control_height() - SPACE_SM),
    );
    let galley = ui.painter().layout(
        body.to_owned(),
        font(TEXT_CAPTION),
        p.fg_muted,
        body_rect.width(),
    );
    ui.painter().with_clip_rect(body_rect).galley(
        Pos2::new(body_rect.left(), body_rect.top()),
        galley,
        p.fg_muted,
    );
    draw_clipped(
        ui,
        Rect::from_min_size(
            Pos2::new(inner.left(), inner.bottom() - control_height()),
            Vec2::new(inner.width(), control_height()),
        ),
        footer,
        TEXT_MICRO,
        p.fg_muted,
        Align2::LEFT_CENTER,
    );
}

const SPLIT_MIN_WIDTH_FALLBACK: f32 = 240.0;

pub fn scroll_list(ui: &mut Ui, items: &[&str], active: Option<usize>, empty: bool, state: State) {
    let p = palette();
    let width = ui.available_width();
    let row_h = control_height();
    let rows = if empty { 1 } else { items.len() };
    let h = rows as f32 * row_h + SPACE_XS * 2.0;
    let (rect, _) = ui.allocate_exact_size(Vec2::new(width, h), Sense::hover());
    let radius = CornerRadius::same(RADIUS_CONTROL as u8);
    ui.painter().rect_filled(rect, radius, surface());
    ui.painter().rect_stroke(
        rect,
        radius,
        Stroke::new(BORDER_DEFAULT, border_for(state, p.border_danger_muted)),
        StrokeKind::Inside,
    );
    if empty {
        draw_clipped(
            ui,
            rect,
            "No pieces match the filter",
            TEXT_CAPTION,
            p.fg_muted,
            Align2::CENTER_CENTER,
        );
        return;
    }
    let mut y = rect.top() + SPACE_XS;
    for (i, item) in items.iter().enumerate() {
        let row = Rect::from_min_size(
            Pos2::new(rect.left() + SPACE_XXS, y),
            Vec2::new(rect.width() - SPACE_XXS * 2.0, row_h),
        );
        if active == Some(i) {
            ui.painter().rect_filled(
                row,
                CornerRadius::same(RADIUS_SMALL as u8),
                p.bg_accent_muted,
            );
        }
        let color = if active == Some(i) {
            p.fg_accent
        } else {
            p.fg_default
        };
        draw_clipped(
            ui,
            row.shrink2(Vec2::new(SPACE_SM, 0.0)),
            item,
            TEXT_CAPTION,
            color,
            Align2::LEFT_CENTER,
        );
        y += row_h;
    }
}

pub fn split_pane(ui: &mut Ui, left: impl FnOnce(&mut Ui), right: impl FnOnce(&mut Ui)) {
    let p = palette();
    let width = ui.available_width();
    let h = split_min_pane() * 0.72 + SPACE_XL;
    let (rect, _) = ui.allocate_exact_size(Vec2::new(width, h), Sense::hover());
    let radius = CornerRadius::same(RADIUS_CONTROL as u8);
    ui.painter().rect_filled(rect, radius, surface_2());
    ui.painter().rect_stroke(
        rect,
        radius,
        Stroke::new(BORDER_DEFAULT, p.border_default),
        StrokeKind::Inside,
    );
    let ratio = 0.46;
    let handle_w = SPACE_XS + SPACE_XXS;
    let left_w = ((rect.width() - handle_w) * ratio).max(split_min_pane() * 0.5);
    let left_rect = Rect::from_min_size(rect.min, Vec2::new(left_w, rect.height()));
    let handle_rect = Rect::from_min_size(
        Pos2::new(left_rect.right(), rect.top()),
        Vec2::new(handle_w, rect.height()),
    );
    let right_rect = Rect::from_min_size(
        Pos2::new(handle_rect.right(), rect.top()),
        Vec2::new(rect.right() - handle_rect.right(), rect.height()),
    );
    ui.painter()
        .rect_filled(handle_rect, CornerRadius::ZERO, p.border_default);
    ui.painter().rect_filled(
        Rect::from_center_size(
            handle_rect.center(),
            Vec2::new(BORDER_WIDTH_THICK, SPACE_XL),
        ),
        CornerRadius::same(RADIUS_SMALL as u8),
        p.border_emphasis,
    );
    let pad = panel_padding();
    ui.scope_builder(
        egui::UiBuilder::new()
            .max_rect(left_rect.shrink(pad))
            .layout(Layout::top_down(egui::Align::Min)),
        |ui| left(ui),
    );
    ui.scope_builder(
        egui::UiBuilder::new()
            .max_rect(right_rect.shrink(pad))
            .layout(Layout::top_down(egui::Align::Min)),
        |ui| right(ui),
    );
}

/// Small helper for the workbench: a heading label with a muted note.
pub fn heading(ui: &mut Ui, title: &str, note: &str) {
    let p = palette();
    ui.horizontal_wrapped(|ui| {
        ui.label(
            RichText::new(title)
                .size(TEXT_BODY_MEDIUM)
                .strong()
                .color(p.fg_default),
        );
        ui.label(RichText::new(note).size(TEXT_MICRO).color(p.fg_muted));
    });
}

// ---------------------------------------------------------------- Callout layout
// Measured label layout for the 2D canvas (seam length hints, validation labels).
// Labels are stacked in a reserved band above the pieces, with one leader line per
// label. When the band is full the rest collapse into a single count badge so labels
// can never overprint each other at any zoom.

#[derive(Clone, Debug, PartialEq)]
pub struct CalloutItem {
    pub anchor: Pos2,
    pub text: String,
    pub color: Color32,
    pub width: f32,
    pub height: f32,
}

#[derive(Clone, Debug, PartialEq)]
pub struct PlacedCallout {
    pub rect: Rect,
    pub anchor: Pos2,
    pub text: String,
    pub color: Color32,
}

#[derive(Clone, Debug, PartialEq, Default)]
pub struct CalloutLayout {
    pub labels: Vec<PlacedCallout>,
    pub more: Option<PlacedCallout>,
    pub hidden_count: usize,
}

/// Pack measured callouts into a band of `max_rows` rows, left to right. The returned
/// rects never intersect and never leave `rect`. `more_width` is the measured width of
/// the count badge (for example "3 more").
pub struct CalloutBand {
    pub band_top: f32,
    pub row_height: f32,
    pub row_gap: f32,
    pub gap: f32,
    pub max_rows: usize,
    pub more_width: f32,
}

pub fn layout_callout_band(rect: Rect, band: &CalloutBand, items: &[CalloutItem]) -> CalloutLayout {
    let CalloutBand {
        band_top,
        row_height,
        row_gap,
        gap,
        max_rows,
        more_width,
    } = *band;
    let left = rect.left() + SPACE_SM;
    let right = rect.right() - SPACE_SM;
    let usable = (right - left).max(0.0);
    let mut layout = CalloutLayout::default();
    if items.is_empty() || max_rows == 0 || usable <= 0.0 {
        layout.hidden_count = items.len();
        return layout;
    }
    // row cursor: (next free x, row end x)
    let mut rows: Vec<(f32, f32)> = Vec::new();
    let row_y = |row: usize| band_top + row as f32 * (row_height + row_gap);
    let place = |width: f32, rows: &mut Vec<(f32, f32)>| -> Option<Rect> {
        let w = width.min(usable);
        for (row, slot) in rows.iter_mut().enumerate() {
            let x = slot.0;
            if x + w <= slot.1 + 0.01 {
                slot.0 = x + w + gap;
                return Some(Rect::from_min_size(
                    Pos2::new(x, row_y(row)),
                    Vec2::new(w, row_height),
                ));
            }
        }
        if rows.len() < max_rows {
            let row = rows.len();
            rows.push((left + w + gap, right));
            return Some(Rect::from_min_size(
                Pos2::new(left, row_y(row)),
                Vec2::new(w, row_height),
            ));
        }
        None
    };
    let mut hidden = 0usize;
    for item in items {
        match place(item.width, &mut rows) {
            Some(rect) => layout.labels.push(PlacedCallout {
                rect,
                anchor: item.anchor,
                text: item.text.clone(),
                color: item.color,
            }),
            None => hidden += 1,
        }
    }
    if hidden > 0 {
        // The badge takes the next free slot, or replaces the last label in the band
        // when no slot is left; its count then includes the replaced label.
        let mut badge_text = format!("{hidden} more");
        let mut badge = place(more_width, &mut rows);
        if badge.is_none() {
            if let Some(last) = layout.labels.pop() {
                hidden += 1;
                badge_text = format!("{hidden} more");
                let row = layout.labels.len().min(max_rows.saturating_sub(1));
                let _ = row;
                // Reuse the popped label's row slot exactly where it was.
                badge = Some(last.rect);
            }
        }
        if let Some(rect) = badge {
            layout.more = Some(PlacedCallout {
                rect,
                anchor: Pos2::ZERO,
                text: badge_text,
                color: palette().fg_muted,
            });
        }
        layout.hidden_count = hidden;
    }
    layout
}

#[cfg(test)]
mod callout_tests {
    use super::*;

    fn item(index: usize, width: f32, x: f32) -> CalloutItem {
        CalloutItem {
            anchor: Pos2::new(x, 400.0),
            text: format!("seam-{index}: 239.1 / 240.0 mm -0.9 mm (-0.4%)"),
            color: palette().fg_default,
            width,
            height: 18.0,
        }
    }

    fn assert_no_overlap(layout: &CalloutLayout, rect: Rect) {
        let all: Vec<&PlacedCallout> = layout.labels.iter().chain(layout.more.iter()).collect();
        for (i, a) in all.iter().enumerate() {
            assert!(
                rect.contains_rect(a.rect),
                "callout leaves band: {:?}",
                a.rect
            );
            for b in all.iter().skip(i + 1) {
                assert!(
                    !a.rect.intersects(b.rect),
                    "callouts overlap: {:?} and {:?}",
                    a.rect,
                    b.rect
                );
            }
        }
    }

    fn test_band(rect: Rect) -> CalloutBand {
        CalloutBand {
            band_top: rect.top() + 48.0,
            row_height: 18.0,
            row_gap: 2.0,
            gap: 4.0,
            max_rows: 3,
            more_width: 64.0,
        }
    }

    #[test]
    fn callouts_stack_without_overlap_and_collapse_to_more_badge() {
        let rect = Rect::from_min_size(Pos2::new(40.0, 120.0), Vec2::new(620.0, 500.0));
        let items: Vec<CalloutItem> = (0..10)
            .map(|i| item(i, 210.0, 80.0 + i as f32 * 40.0))
            .collect();
        let layout = layout_callout_band(rect, &test_band(rect), &items);
        assert_eq!(layout.labels.len() + layout.hidden_count, items.len());
        assert_eq!(layout.hidden_count, items.len() - layout.labels.len());
        let more = layout.more.as_ref().expect("overflow badge");
        assert!(more.text.ends_with(" more"));
        assert_no_overlap(&layout, rect);
    }

    #[test]
    fn callout_layout_does_not_depend_on_anchor_zoom() {
        let rect = Rect::from_min_size(Pos2::new(0.0, 0.0), Vec2::new(700.0, 520.0));
        let base: Vec<CalloutItem> = (0..6)
            .map(|i| item(i, 180.0, 100.0 + i as f32 * 25.0))
            .collect();
        let zoomed: Vec<CalloutItem> = base
            .iter()
            .map(|it| CalloutItem {
                anchor: Pos2::new(it.anchor.x * 2.7, it.anchor.y * 2.7),
                ..it.clone()
            })
            .collect();
        let a = layout_callout_band(rect, &test_band(rect), &base);
        let b = layout_callout_band(rect, &test_band(rect), &zoomed);
        assert_eq!(
            a.labels.iter().map(|l| l.rect).collect::<Vec<_>>(),
            b.labels.iter().map(|l| l.rect).collect::<Vec<_>>()
        );
        assert_eq!(
            a.more.as_ref().map(|m| m.rect),
            b.more.as_ref().map(|m| m.rect)
        );
        assert_no_overlap(&a, rect);
        assert_no_overlap(&b, rect);
    }
}
