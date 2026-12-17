# Muslin brand guide (Meridian)

Muslin is a plain-woven cotton cloth used for toiles and pattern tests. The name fits a tool that lets designers test ideas in cloth before cutting the final fabric. The brand follows Meridian v1.1: a calm, precise, dark studio with charcoal and white carrying the interface and colour reserved for meaning.

**Source note.** v0.2.0 reconciles the v0.1.0 fallback with the canonical Meridian v1.1 `DESIGN.md` supplied for this release. The tokens below are the ones implemented in `crates/muslin-app/src/theme.rs` and used by the editor. The v0.1.0 cloth-on-rail assets in `assets/brand/` predate this reconciliation and are kept as legacy files; new UI uses the Meridian mark drawn in code. Context is in [DECISIONS.md](DECISIONS.md#d-17-meridian-v11-reconciliation).

## Name and voice

- **Name:** Muslin (capital M in prose; `muslin` in commands and code).
- **Tagline:** "Open-source 3D clothing design and cloth simulation."
- **Short description:** "Free, open-source (MIT) 3D clothing design and cloth simulation studio: pattern drafting, sewing, draping, and export. Built in Rust with wgpu. CLI and MCP server included."
- **Voice:** calm, precise, capable. Direct, technical, restrained. Short sentences. Active voice. Say what exists and say what does not. No hype, no banned filler words, no emoji.
- **No emoji and no glyph icons** in the product, docs, README, or assets. The app uses Lucide icons only, parsed from inline SVG path data in `crates/muslin-app/assets/icons/` and stroked with the egui painter. No icon fonts and no Unicode glyph icons.
- Performance and physics claims must name the machine and the measurement. "Feels fast" is not a claim; "6376 ms on this VM" is.

## Logo mark

The Meridian mark is a solid circle divided by one horizontal gap: a meridian, reading as a sunrise or threshold.

- **In the app:** drawn by `theme::draw_mark` as a filled circle with a horizontal gap in the surface colour. One colour only (white on dark).
- **Rules:** gap is 4/56 of the diameter, centred on the horizontal axis; clear space is half the mark's diameter on every side; minimum symbol size 16 px; wordmark is Inter SemiBold, tight negative tracking, capital M.
- **Do not:** tint, outline, gradient, rotate, stretch, add shadows, or place on busy imagery without a solid overlay.
- **Legacy assets:** `assets/brand/muslin-mark.svg`, `muslin-wordmark.svg`, `social-preview.svg`, and `social-preview.jpg` are the v0.1.0 fallback cloth-on-rail mark. They are not used by the v0.2.0 app or README hero. Replace them with Meridian-mark exports in a later housekeeping pass if the old files are still linked anywhere.

## Palette (Meridian v1.1 dark studio)

Implemented in `crates/muslin-app/src/theme.rs`:

| Token | Hex | Use |
| --- | --- | --- |
| `BG` | `#0B0B0C` | App background, canvas surround, dark tiles |
| `SURFACE` | `#141415` | Panels, cards, top bar |
| `SURFACE_2` | `#1C1C1E` | Inputs, inset cards, hover rows |
| `SURFACE_3` | `#232326` | Active and hover fills for controls |
| `LINE` | `#26262A` | Hairline borders, dividers, grid hints |
| `LINE_STRONG` | `#3A3A40` | Strong borders, selected outlines |
| `TEXT` | `#F4F4F5` | Primary text on dark surfaces |
| `MUTED` | `#A1A1A9` | Secondary text, metadata, captions |
| `FAINT` | `#76767E` | Hint text, resting borders, disabled |
| `BRAND` | `#F4F4F5` | Primary button fill, brand mark, active selection |
| `ON_BRAND` | `#0B0B0C` | Text and icons on primary buttons |
| `SUCCESS` | `#1E9E6A` | Successful runs, saved state |
| `WARNING` | `#C98A1B` | Stale simulation, mismatch warnings |
| `DANGER` | `#D64545` | Errors, destructive actions |
| `INFO` | `#4F7CFF` | In progress, informational, Bezier handles |

Rules:

- Dark studio only in v0.2.0. Future light mode, if requested, is a separate reviewed palette using the Meridian light roles.
- Charcoal and white carry the brand. Functional colours appear only on badges, alerts, validation, and data visualisation; never on primary buttons, logos, or decoration.
- Never rely on colour alone for status: pair it with a word or icon. The app shows `READY`, `RUNNING`, `SIMULATED`, and `STALE` labels next to status colours.
- Do not use pure black `#000000` or pure white `#FFFFFF` for large surfaces. `#FFFFFF` is only the primary-button hover fill.
- Text contrast: body text at least 4.5:1, large text and UI at least 3:1. Do not put muted text below 12 px in the UI.

## Typography

- **UI, headings, body:** Inter (SIL Open Font License), bundled in `crates/muslin-app/assets/fonts/Inter.ttf` and installed at runtime. Headings 500-600 weight; body 400.
- **Code, data, MCP payloads:** JetBrains Mono (SIL Open Font License), bundled in `crates/muslin-app/assets/fonts/JetBrainsMono.ttf`.
- **Hierarchy in the app:** top-bar title 15 px, section labels 10.5 px uppercase with wide tracking, body 13 px, small 11 px, monospace 12 px. Metrics use right-aligned numbers with units.
- **Preview assets:** the software SVG preview references `Inter, Helvetica Neue, Helvetica, Arial, sans-serif`; the app bundles the real fonts so screenshots render with Inter and JetBrains Mono.

## Layout and components

- **Grid:** 4 px base; spacing steps 4, 8, 12, 16, 24, 32, 48. Radii: 8 px for buttons, inputs, and cards; 12 px for windows; 10 px for pills; 2 px for small handles.
- **Borders:** 1 px `LINE` or `LINE_STRONG`. Elevation comes from value steps (`BG` -> `SURFACE` -> `SURFACE_2` -> `SURFACE_3`), not heavy shadows or glassmorphism.
- **Canvas-first:** the 2D pattern canvas and 3D viewport are the largest surfaces. Chrome is compact, dark, and low contrast: 52 px top bar, 56 px left tool rail, 300 px right inspector, 52 px timeline, 28 px status bar.
- **Icons:** Lucide only, 16-20 px, 1.5-1.8 px stroke. Every icon-only button has a tooltip. No emoji, no Unicode glyph icons, no icon fonts.
- **Primary buttons:** `BRAND` fill with `ON_BRAND` text; hover `#FFFFFF`. Secondary: `SURFACE_2` with `LINE` border and `TEXT`. Disabled: `FAINT` text on `SURFACE_2`.
- **Simulation state:** running uses `INFO`, success uses `SUCCESS`, stale results use `WARNING`, failures use `DANGER`. Show the word next to the colour, not colour alone.
- **Motion:** short, functional transitions only; no looping decorative animation. Timeline playback advances frames at 12 fps.
- **Empty states:** one Lucide icon, one sentence, one primary action. No cartoons, no emoji.
- **Tables and metrics:** right-aligned numbers, units always shown.

## Preview and showcase style

- **Showcase screenshots** in `assets/showcase/` come from the real app UI through `muslin-editor --screenshot` (egui-wgpu offscreen on llvmpipe) or from the real wgpu viewport renderer via `muslin render-3d`. They are not mockups. Captions state that the window was rendered headlessly because the cloud VM has no display server.
- **Software SVG preview** (`muslin render` / `simulate --preview`) keeps the v0.1.0 palette and labels: `MUSLIN`, pattern title, `SOFTWARE PREVIEW / v<version>`, particle/triangle/time/spacing line, and `HEADLESS RENDER / v<version>`. It is labelled as a software preview and never presented as a GUI screenshot.
- **3D viewport renderer** uses the Meridian dark studio background, subtle floor grid, warm muslin and cool steel cloth palette, and soft PBR-ish shading.

## UI copy examples

- Empty state, no pattern: "No pattern open. Create a drape or open a `.muslin` file." Primary button: "New pattern".
- Stale simulation: "Pattern changed. Re-run the simulation to refresh results." Action: "Simulate on avatar".
- Missing capability: "Self-collision is not available yet. It is planned for v0.4." Do not hide unbuilt features behind fake buttons.
- MCP error text: short, actionable, e.g. "No simulation result is available. Call run_simulation first."

## Checklist for new assets or UI

- [ ] Uses only Meridian tokens (or a documented extension agreed with the brand owner).
- [ ] No emoji or glyph icons; Lucide only in UI.
- [ ] Text is real copy, no lorem ipsum, no invented claims.
- [ ] Dark surfaces use Meridian value steps; no pure black.
- [ ] Functional colours used only for status and data.
- [ ] Mark clear space and minimum size rules respected.
- [ ] Any screenshot or render is real output and labelled with how it was produced.
- [ ] Screens can be read with keyboard focus and sufficient contrast.
