#![allow(dead_code)]
//! Muslin desktop component workbench (Spectrum 2).
//!
//! Specimen screen reachable through `muslin-editor --ui-demo
//! spectrum-workbench` (or `spectrum-gallery`). It shows all 23 shared
//! primitives in every state, in dark/light (`--theme`) and comfortable/compact
//! (`--density`). The web mirror is `web/workbench.html`.
//!
//! The workbench is the visual gate before feature work: every new UI change
//! adds a case here and a screenshot in `docs/measurements/`.

use crate::primitives::{self as prim, State, *};
use crate::spectrum::*;
use eframe::egui::{
    self, Align, CornerRadius, Layout, Margin, RichText, Sense, Stroke, StrokeKind, Ui, Vec2,
};

fn card(ui: &mut Ui, title: &str, note: &str, body: impl FnOnce(&mut Ui)) {
    let p = palette();
    egui::Frame::new()
        .fill(surface_2())
        .stroke(Stroke::new(BORDER_DEFAULT, p.border_default))
        .corner_radius(CornerRadius::same(RADIUS_PANEL as u8))
        .inner_margin(Margin::same(panel_padding() as i8))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal_wrapped(|ui| {
                ui.label(
                    RichText::new(title)
                        .size(TEXT_BODY_MEDIUM)
                        .strong()
                        .color(p.fg_default),
                );
                ui.label(RichText::new(note).size(TEXT_MICRO).color(p.fg_muted));
            });
            ui.add_space(control_gap());
            body(ui);
        });
    ui.add_space(section_gap());
}

fn state_row(ui: &mut Ui, label: &str, body: impl FnOnce(&mut Ui)) {
    let p = palette();
    let w = ui.available_width();
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 0.0;
        ui.allocate_ui_with_layout(
            Vec2::new(SPACE_XL * 4.5, control_height()),
            Layout::left_to_right(Align::Center),
            |ui| {
                ui.label(
                    RichText::new(label.to_uppercase())
                        .size(TEXT_MICRO)
                        .color(p.fg_muted),
                );
            },
        );
        ui.allocate_ui_with_layout(
            Vec2::new((w - SPACE_XL * 4.5).max(0.0), 0.0),
            Layout::left_to_right(Align::Center),
            |ui| {
                ui.spacing_mut().item_spacing.x = control_gap();
                body(ui);
            },
        );
    });
    ui.add_space(row_padding() + SPACE_XXS);
}

fn two(ui: &mut Ui, a: impl FnOnce(&mut Ui), b: impl FnOnce(&mut Ui)) {
    let gap = inline_gap();
    let col = ((ui.available_width() - gap) * 0.5).max(0.0);
    ui.horizontal_top(|ui| {
        ui.spacing_mut().item_spacing.x = gap;
        ui.allocate_ui_with_layout(Vec2::new(col, 0.0), Layout::top_down(Align::Min), |ui| {
            ui.set_width(col);
            a(ui);
        });
        ui.allocate_ui_with_layout(Vec2::new(col, 0.0), Layout::top_down(Align::Min), |ui| {
            ui.set_width(col);
            b(ui);
        });
    });
}

fn one(ui: &mut Ui, a: impl FnOnce(&mut Ui)) {
    let w = ui.available_width().min(SPACE_XL * 14.0);
    ui.allocate_ui_with_layout(Vec2::new(w, 0.0), Layout::top_down(Align::Min), |ui| {
        ui.set_width(w);
        a(ui);
    });
}

fn note(ui: &mut Ui, text: &str) {
    ui.label(
        RichText::new(text)
            .size(TEXT_MICRO)
            .color(palette().fg_muted),
    );
}

/// Draw the complete workbench. Fills the whole window with its own toolbar
/// and status bar.
pub fn draw(ui: &mut Ui, scroll_offset: f32) {
    let p = palette();
    egui::CentralPanel::default()
        .frame(egui::Frame::new().fill(p.bg_default))
        .show(ui, |ui| {
            egui::ScrollArea::vertical()
                .auto_shrink([false, false])
                .vertical_scroll_offset(scroll_offset)
                .show(ui, |ui| {
                    let max_w = SPACE_XL * 60.0;
                    let outer = ui.available_width();
                    let side = ((outer - max_w) * 0.5).max(0.0);
                    ui.horizontal(|ui| {
                        ui.add_space(side);
                        ui.vertical(|ui| {
                            ui.set_width((outer - side * 2.0).min(max_w));
                            toolbar(
                                ui,
                                "Muslin  Workbench",
                                "Design workbench",
                                "Muslin - Spectrum 2 primitives - desktop and web",
                                &format!("@adobe/spectrum-tokens {TOKEN_VERSION}"),
                            );
                            // Subbar: title, density/theme summary, controls note.
                            ui.add_space(SPACE_MD);
                            ui.horizontal_wrapped(|ui| {
                                ui.label(
                                    RichText::new("Every primitive, every state")
                                        .size(TEXT_TITLE_SMALL)
                                        .strong()
                                        .color(p.fg_default),
                                );
                                badge(ui, if is_dark() { "dark" } else { "light" }, "neutral");
                                badge(ui, density_label(), "neutral");
                                badge(
                                    ui,
                                    if crate::spectrum::is_compact_density() {
                                        "compact density"
                                    } else {
                                        "comfortable density"
                                    },
                                    "neutral",
                                );
                                badge(ui, "reduced motion honoured", "neutral");
                            });
                            ui.label(
                                RichText::new("Default, hover, active, focus, disabled, error, empty and loading. Dark and light. Comfortable and compact density. 23 primitives shared with the web build.")
                                    .size(TEXT_MICRO)
                                    .color(p.fg_muted),
                            );
                            ui.add_space(section_gap());

                            ui.columns(2, |cols| {
                                // ---------------- Left column
                                card(
                                    &mut cols[0],
                                    "Button and IconButton",
                                    "Spectrum 2 Button / ActionButton",
                                    |ui| {
                                        state_row(ui, "default", |ui| {
                                            button(ui, "Run simulation", "accent", "play", State::Default);
                                            button(ui, "Export", "secondary", "download", State::Default);
                                            button(ui, "Quiet", "quiet", "pin", State::Default);
                                        });
                                        state_row(ui, "hover", |ui| {
                                            button(ui, "Run simulation", "accent", "play", State::Hover);
                                            button(ui, "Export", "secondary", "download", State::Hover);
                                        });
                                        state_row(ui, "active", |ui| {
                                            button(ui, "Run simulation", "accent", "play", State::Active);
                                            button(ui, "Export", "secondary", "download", State::Active);
                                        });
                                        state_row(ui, "focus", |ui| {
                                            button(ui, "Run simulation", "accent", "play", State::Focus);
                                            button(ui, "Export", "secondary", "download", State::Focus);
                                        });
                                        state_row(ui, "disabled", |ui| {
                                            button(ui, "Run simulation", "accent", "play", State::Disabled);
                                            button(ui, "Export", "secondary", "download", State::Disabled);
                                            button(ui, "Delete", "danger", "trash-2", State::Disabled);
                                        });
                                        state_row(ui, "loading", |ui| {
                                            button(ui, "Running 60 steps...", "accent", "play", State::Loading);
                                        });
                                        state_row(ui, "icon default", |ui| {
                                            prim::icon_button(ui, "media", true, State::Default);
                                            prim::icon_button(ui, "magnet", false, State::Default);
                                            prim::icon_button(ui, "plus", false, State::Default);
                                        });
                                        state_row(ui, "icon hover", |ui| {
                                            prim::icon_button(ui, "settings", false, State::Hover);
                                            prim::icon_button(ui, "rotate-ccw", false, State::Hover);
                                        });
                                        state_row(ui, "icon active", |ui| {
                                            prim::icon_button(ui, "settings", false, State::Active);
                                        });
                                        state_row(ui, "icon focus", |ui| {
                                            prim::icon_button(ui, "pin", true, State::Focus);
                                        });
                                        state_row(ui, "icon disabled", |ui| {
                                            prim::icon_button(ui, "undo-2", false, State::Disabled);
                                            prim::icon_button(ui, "redo-2", false, State::Disabled);
                                        });
                                    },
                                );

                                card(
                                    &mut cols[0],
                                    "ComboBox",
                                    "Type to filter, arrow keys, Enter, Escape",
                                    |ui| {
                                        state_row(ui, "default", |ui| {
                                            one(ui, |ui| {
                                                combobox(ui, "Template", "", "Type to filter", &["Two-panel drape", "Single panel", "T-shirt on avatar", "Pleated skirt"], false, None, State::Default);
                                            });
                                        });
                                        state_row(ui, "open", |ui| {
                                            one(ui, |ui| {
                                                combobox(ui, "Template", "", "Filtered list", &["Two-panel drape", "Single panel", "T-shirt on avatar"], true, None, State::Default);
                                            });
                                        });
                                        state_row(ui, "error", |ui| {
                                            one(ui, |ui| {
                                                combobox(ui, "Template", "unknown", "Type to filter", &["Two-panel drape"], false, Some("No template matches this name"), State::Error);
                                            });
                                        });
                                        state_row(ui, "disabled", |ui| {
                                            one(ui, |ui| {
                                                combobox(ui, "Template", "Two-panel drape", "Type to filter", &["Two-panel drape"], false, None, State::Disabled);
                                            });
                                        });
                                    },
                                );

                                card(
                                    &mut cols[0],
                                    "Tabs and SegmentedControl",
                                    "Tabs / SegmentedControl",
                                    |ui| {
                                        state_row(ui, "default", |ui| {
                                            one(ui, |ui| {
                                                prim::tabs(ui, &["3D Drape", "2D Pattern", "UV atlas", "Texture"], 0, State::Default);
                                            });
                                        });
                                        state_row(ui, "focus", |ui| {
                                            one(ui, |ui| {
                                                prim::tabs(ui, &["3D Drape", "2D Pattern", "UV atlas"], 1, State::Focus);
                                            });
                                        });
                                        state_row(ui, "disabled", |ui| {
                                            one(ui, |ui| {
                                                prim::tabs(ui, &["3D Drape", "2D Pattern"], 0, State::Disabled);
                                            });
                                        });
                                        state_row(ui, "segmented", |ui| {
                                            segmented_control(ui, &["Auto", "Light", "Dark"], 2, State::Default);
                                        });
                                        state_row(ui, "seg. focus", |ui| {
                                            segmented_control(ui, &["System", "Light", "Dark"], 1, State::Focus);
                                        });
                                        state_row(ui, "seg. disabled", |ui| {
                                            segmented_control(ui, &["System", "Light", "Dark"], 0, State::Disabled);
                                        });
                                    },
                                );

                                card(
                                    &mut cols[0],
                                    "Badge, Tooltip, Toast",
                                    "Badge / Tooltip / Toast",
                                    |ui| {
                                        state_row(ui, "badges", |ui| {
                                            badge(ui, "SIMULATED", "positive");
                                            badge(ui, "UNSAVED", "notice");
                                            badge(ui, "ERROR", "negative");
                                            badge(ui, "INFO", "info");
                                            badge(ui, "muslin-core", "accent");
                                            badge(ui, "neutral", "neutral");
                                        });
                                        state_row(ui, "tooltip", |ui| {
                                            tooltip(ui, "Pattern and run");
                                            note(ui, "Hover or focus a control for its tooltip.");
                                        });
                                        state_row(ui, "toast ok", |ui| {
                                            one(ui, |ui| {
                                                toast(ui, "Copied the pattern link (128 characters).", "positive", "");
                                            });
                                        });
                                        state_row(ui, "toast error", |ui| {
                                            one(ui, |ui| {
                                                toast(ui, "Could not copy: clipboard is not available.", "negative", "Retry");
                                            });
                                        });
                                    },
                                );

                                card(
                                    &mut cols[0],
                                    "Table and Scrollable list",
                                    "Table / ScrollList",
                                    |ui| {
                                        note(ui, "Grading table (cm)");
                                        table(
                                            ui,
                                            &["Size", "Bust", "Waist", "Hip"],
                                            &[
                                                vec!["XS", "82", "64", "88"],
                                                vec!["S", "88", "70", "94"],
                                                vec!["M", "94", "76", "100"],
                                                vec!["L", "102", "84", "108"],
                                            ],
                                            Some(2),
                                            State::Default,
                                        );
                                        ui.add_space(control_gap());
                                        note(ui, "Empty table");
                                        table(ui, &["Size", "Bust", "Waist"], &[], None, State::Empty);
                                        ui.add_space(control_gap());
                                        note(ui, "Loading table");
                                        table(ui, &["Size", "Bust", "Waist"], &[], None, State::Loading);
                                        ui.add_space(control_gap());
                                        note(ui, "Scrollable list");
                                        scroll_list(ui, &["Front panel   2D", "Back panel   1D", "Sleeve left   Dart", "Sleeve right   Notch"], Some(0), false, State::Default);
                                        ui.add_space(control_gap());
                                        note(ui, "Empty list");
                                        scroll_list(ui, &[], None, true, State::Empty);
                                    },
                                );

                                // ---------------- Right column
                                card(
                                    &mut cols[1],
                                    "Text, number, picker",
                                    "TextField / NumberField / Picker",
                                    |ui| {
                                        state_row(ui, "default", |ui| {
                                            two(
                                                ui,
                                                |ui| { prim::text_field(ui, "Piece name", "Front panel", "", State::Default, "Shown in the pattern outliner", false); },
                                                |ui| { number_field(ui, "Nest gap", "40", "mm", State::Default, "Between graded pieces", false); },
                                            );
                                        });
                                        state_row(ui, "focus", |ui| {
                                            two(
                                                ui,
                                                |ui| { prim::text_field(ui, "Piece name", "Front panel", "", State::Focus, "", false); },
                                                |ui| { number_field(ui, "Nest gap", "40", "mm", State::Focus, "", false); },
                                            );
                                        });
                                        state_row(ui, "error", |ui| {
                                            two(
                                                ui,
                                                |ui| { prim::text_field(ui, "Piece name", "", "Name is required", State::Error, "Enter a piece name", true); },
                                                |ui| { number_field(ui, "Nest gap", "-5", "mm", State::Error, "Must be 0 mm or more", true); },
                                            );
                                        });
                                        state_row(ui, "disabled", |ui| {
                                            two(
                                                ui,
                                                |ui| { prim::text_field(ui, "Piece name", "Front panel", "", State::Disabled, "Read-only while running", false); },
                                                |ui| { number_field(ui, "Nest gap", "40", "mm", State::Disabled, "", false); },
                                            );
                                        });
                                        state_row(ui, "picker", |ui| {
                                            one(ui, |ui| { picker(ui, "Fabric", "Cotton poplin", State::Default, "Core preset"); });
                                        });
                                        state_row(ui, "picker error", |ui| {
                                            one(ui, |ui| { picker(ui, "Fabric", "Denim", State::Error, "Choose a fabric with at least one constraint row"); });
                                        });
                                        state_row(ui, "picker disabled", |ui| {
                                            one(ui, |ui| { picker(ui, "Template", "Two-panel drape", State::Disabled, ""); });
                                        });
                                    },
                                );

                                card(
                                    &mut cols[1],
                                    "Slider with number field",
                                    "SliderField: 4 px track, 16 px handle, value follows thumb",
                                    |ui| {
                                        one(ui, |ui| {
                                            slider_field(ui, "Simulation steps", 40.0, 10.0, 120.0, "", State::Default, "10 to 120", false);
                                            ui.add_space(control_gap());
                                            slider_field(ui, "Wind speed", 65.0, 0.0, 100.0, "m/s", State::Focus, "", false);
                                            ui.add_space(control_gap());
                                            slider_field(ui, "Iterations", 4.0, 1.0, 20.0, "", State::Disabled, "", false);
                                            ui.add_space(control_gap());
                                            slider_field(ui, "Self-collision distance", 0.0, 0.0, 20.0, "mm", State::Error, "Must be above 0 mm", true);
                                        });
                                    },
                                );

                                card(
                                    &mut cols[1],
                                    "Switch and Checkbox",
                                    "Switch / Checkbox",
                                    |ui| {
                                        state_row(ui, "off", |ui| {
                                            one(ui, |ui| { prim::switch(ui, "Avatar placement and body collision", false, State::Default); });
                                        });
                                        state_row(ui, "on", |ui| {
                                            one(ui, |ui| { prim::switch(ui, "Wireframe overlay in 3D", true, State::Default); });
                                        });
                                        state_row(ui, "focus", |ui| {
                                            two(
                                                ui,
                                                |ui| { prim::checkbox(ui, "Show seam allowance", true, State::Focus); },
                                                |ui| { prim::checkbox(ui, "Symmetry", false, State::Focus); },
                                            );
                                        });
                                        state_row(ui, "disabled", |ui| {
                                            two(
                                                ui,
                                                |ui| { prim::checkbox(ui, "Self collision", true, State::Disabled); },
                                                |ui| { prim::checkbox(ui, "Symmetry", false, State::Disabled); },
                                            );
                                        });
                                        state_row(ui, "error", |ui| {
                                            one(ui, |ui| { prim::checkbox(ui, "Tick this box to run the new simulation", false, State::Error); });
                                        });
                                    },
                                );

                                card(
                                    &mut cols[1],
                                    "Section and Disclosure",
                                    "Section / Disclosure",
                                    |ui| {
                                        section(ui, "PATTERN", "2 pieces", true, |ui| {
                                            picker(ui, "Template", "Two-panel drape", State::Default, "");
                                            ui.add_space(control_gap());
                                            note(ui, "Long section titles truncate with a tooltip and keep the value at the right.");
                                        });
                                        ui.add_space(control_gap());
                                        disclosure(ui, "MULTI-SELECT AND ROTATION   off", false, State::Default);
                                        ui.add_space(control_gap());
                                        disclosure(ui, "SOLVER DIAGNOSTICS", true, State::Disabled);
                                        ui.add_space(control_gap());
                                        egui::Frame::new()
                                            .stroke(Stroke::new(BORDER_DEFAULT, p.border_default))
                                            .corner_radius(CornerRadius::same(RADIUS_CONTROL as u8))
                                            .inner_margin(Margin::same(panel_padding() as i8))
                                            .show(ui, |ui| {
                                                ui.label(RichText::new("No diagnostics yet: run a simulation to list contact and stretch data.").size(TEXT_MICRO).color(p.fg_muted));
                                            });
                                    },
                                );

                                card(
                                    &mut cols[1],
                                    "Split pane, Dialog, Toolbar, Status bar, Panel header",
                                    "Layout primitives",
                                    |ui| {
                                        note(ui, "Split pane");
                                        split_pane(
                                            ui,
                                            |ui| {
                                                panel_header(ui, "Pattern and run", "Two-panel drape - cotton poplin", "muslin-core");
                                                ui.add_space(control_gap());
                                                note(ui, "The divider is a separator; each pane shrinks to its minimum before scrolling.");
                                            },
                                            |ui| {
                                                ui.label(RichText::new("Inspector").size(TEXT_BODY_MEDIUM).strong().color(p.fg_default));
                                                note(ui, "Drag the divider or use the keyboard.");
                                                ui.add_space(control_gap());
                                                slider_field(ui, "Steps", 60.0, 10.0, 120.0, "", State::Default, "", false);
                                            },
                                        );
                                        ui.add_space(control_gap());
                                        note(ui, "Dialog");
                                        dialog(ui, "Export pattern", "Escape closes the dialog, Tab stays inside it and focus returns to the button that opened it.", "Cancel                         Export OBJ", SPACE_XL * 13.0);
                                        ui.add_space(control_gap());
                                        note(ui, "Toolbar");
                                        toolbar(ui, "Muslin   Workbench", "Design workbench", "Muslin - Spectrum 2 primitives", "muslin-core");
                                        ui.add_space(control_gap());
                                        note(ui, "Panel header");
                                        panel_header(ui, "Pattern and run", "Two-panel drape - cotton poplin", "muslin-core");
                                        ui.add_space(control_gap());
                                        note(ui, "Status bar");
                                        status_bar(ui, &format!("Muslin core {TOKEN_VERSION} (primitives)"), "compact density when --density compact");
                                    },
                                );

                                card(
                                    &mut cols[1],
                                    "Shell layout chrome",
                                    "Density tokens: top bar, rail, inspector, header, timeline, bottom bar, callout band",
                                    |ui| {
                                        state_row(ui, "tokens", |ui| {
                                            note(
                                                ui,
                                                &format!(
                                                    "top bar {:.0} · rail {:.0} · inspector {:.0} · header {:.0} · timeline {:.0} · bottom bar {:.0} · callout band {:.0} · studio split {:.2}",
                                                    top_bar_height(),
                                                    rail_width(),
                                                    inspector_width(),
                                                    inspector_header_height(),
                                                    timeline_height(),
                                                    bottom_bar_height(),
                                                    callout_band_height(),
                                                    studio_split()
                                                ),
                                            );
                                        });
                                        state_row(ui, "shell", |ui| {
                                            ui.allocate_ui_with_layout(
                                                Vec2::new((ui.available_width()).max(120.0), top_bar_height() + timeline_height() + bottom_bar_height()),
                                                Layout::left_to_right(Align::Center),
                                                |ui| {
                                                    let (rail, _) = ui.allocate_exact_size(Vec2::new(rail_width(), top_bar_height() + timeline_height() + bottom_bar_height()), Sense::hover());
                                                    ui.painter().rect_filled(rail, CornerRadius::same(RADIUS_SMALL as u8), surface_3());
                                                    ui.painter().rect_stroke(rail, CornerRadius::same(RADIUS_SMALL as u8), Stroke::new(BORDER_DEFAULT, p.border_default), StrokeKind::Inside);
                                                    ui.allocate_ui_with_layout(Vec2::new((ui.available_width()).max(40.0), top_bar_height() + timeline_height() + bottom_bar_height()), Layout::top_down(Align::Min), |ui| {
                                                        let (top, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), top_bar_height()), Sense::hover());
                                                        ui.painter().rect_filled(top, CornerRadius::same(RADIUS_SMALL as u8), surface_2());
                                                        let (timeline, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), timeline_height()), Sense::hover());
                                                        ui.painter().rect_filled(timeline, CornerRadius::same(RADIUS_SMALL as u8), surface_2());
                                                        let (bottom, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), bottom_bar_height()), Sense::hover());
                                                        ui.painter().rect_filled(bottom, CornerRadius::same(RADIUS_SMALL as u8), surface_3());
                                                    });
                                                },
                                            );
                                        });
                                        state_row(ui, "validation", |ui| {
                                            badge(ui, "1 validation error", "negative");
                                            badge(ui, "no errors", "positive");
                                        });
                                        state_row(ui, "collision", |ui| {
                                            badge(ui, "Collision overlay off", "neutral");
                                            badge(ui, "3 contact pairs · 0.4 mm", "notice");
                                        });
                                    },
                                );
                            });

                            ui.add_space(section_gap());
                            ui.label(
                                RichText::new(format!(
                                    "Muslin design workbench - generated tokens from @adobe/spectrum-tokens {TOKEN_VERSION} (Tier 1 2737, Tier 2 84, Tier 3 66). The web mirror is workbench.html. Every future UI change adds a workbench case and a screenshot before merge."
                                ))
                                .size(TEXT_MICRO)
                                .color(p.fg_muted),
                            );
                            ui.add_space(SPACE_MD);
                        });
                    });
                });
        });
}
