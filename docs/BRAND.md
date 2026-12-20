# Muslin brand and UI guide (GitHub Primer)

Muslin is a plain-woven cotton cloth used for toiles and pattern tests. The name fits a tool that lets designers test ideas in cloth before cutting the final fabric. Since v1.2.0 the product interface follows **GitHub Primer**, the shared UI standard set by Cudic for every core app and internal tool. Marketing websites are excluded.

**Source note.** The editor is a native Rust/egui app, so Primer React cannot be dropped in. The token values and components are ported into `crates/muslin-app/src/primer.rs` with real values from `@primer/primitives` 11.10.1 (light and dark functional tokens, type scale, 4 px spacing scale, radii, control sizes, border widths). Icons come from the unmodified SVGs in `@primer/octicons` 19.44.0, stored in `crates/muslin-app/assets/octicons/` and rendered from their real path data by `crates/muslin-app/src/icons.rs`. Context is in [DECISIONS.md](DECISIONS.md#d-65-github-primer-is-the-ui-standard-as-a-native-port). This file replaces the earlier Meridian brand guide.

## Name and voice

- **Name:** Muslin (capital M in prose; `muslin` in commands and code).
- **Tagline:** "Open-source 3D clothing design and cloth simulation."
- **Short description:** "Free, open-source (MIT) 3D clothing design and cloth simulation studio: pattern drafting, sewing, draping, and export. Built in Rust with wgpu. CLI and MCP server included."
- **Voice:** calm, precise, capable. Direct, technical, restrained. Short sentences. Active voice. Say what exists and say what does not. No hype, no filler words, no emoji.
- **No emoji and no glyph icons** in the product, docs, README, or assets. The app uses GitHub Octicons only. No icon fonts and no Unicode glyph icons in UI controls. Text labels such as `×`, `−`, and `+` inside ordinary sentences or numeric steppers are not icons; every icon control uses an octicon path.
- Performance and physics claims must name the machine and the measurement. "Feels fast" is not a claim; "1470 ms median on host 67qoucsytw" is.

## Logo mark

The mark is still the Muslin threshold: a solid circle divided by one horizontal gap.

- **In the app:** drawn by `primer::draw_mark` as a filled circle with a horizontal gap in the surface colour, tinted from the active theme's accent/foreground role depending on the surface. One colour only.
- **Rules:** gap is 4/56 of the diameter, centred on the horizontal axis; clear space is half the mark's diameter on every side; minimum symbol size 16 px; wordmark is Inter SemiBold, tight negative tracking, capital M.
- **Do not:** tint with gradients, outline, rotate, stretch, add shadows, or place on busy imagery without a solid overlay.
- **Legacy assets:** `assets/brand/muslin-mark.svg`, `muslin-wordmark.svg`, `social-preview.svg`, and `social-preview.jpg` are the v0.1.0 fallback cloth-on-rail files. They are not used by the app or README hero.

## Theme model

Primer has two colour modes, **light** and **dark**. Both are first-class and legible.

- **Default:** `System` follows the operating system (`ctx.system_theme()`); when the OS reports no preference, light is used.
- **User choice:** Settings → Theme offers a Primer segmented control: `System`, `Light`, `Dark`. A click applies immediately across the whole editor and saves the choice to `~/.muslin/ui-theme` (`System`, `light`, or `dark`).
- **Startup:** the saved preference loads at launch. CLI `muslin-editor --theme system|light|dark` overrides it for that run (window or `--screenshot`) without saving.
- **Scope:** the whole app chrome follows the theme: top bar, menus, 2D pattern canvas surface, canvas chips and seam labels, 3D viewport chrome and overlays, left tool rail, sewing list, layers and piece panel, fit readout, export/library/save-as/add-sewing/dirty/confirm modals, pattern library, settings, timeline, status bar, inputs, selects, checklists, sliders, toggles, tabs, and buttons. The 3D cloth scene and viewport background keep the renderer's studio look in both themes; surrounding chrome and overlay text switch with the theme.
- **Legibility:** body text contrast is checked in `primer.rs` tests (at least 4.5:1 for text on its surface) in both palettes, not only in dark mode.

## Palettes (`@primer/primitives` 11.10.1)

Implemented as `primer::LIGHT` and `primer::DARK`; the active palette is selected at runtime and read through semantic accessors (`bg()`, `surface()`, `text()`, `muted()`, `brand()`, `success()`, `warning()`, `danger()`, `info()`, `line()`, `line_strong()`). Values are resolved from Primer functional tokens:

| Role | Light | Dark | Primer token |
| --- | --- | --- | --- |
| App background `bg()` | `#ffffff` | `#0d1117` | `bgColor-default` |
| Muted surface `surface()` | `#f6f8fa` | `#151b23` | `bgColor-muted` |
| Card / control surface | `#ffffff` | `#0d1117` | `bgColor-default` |
| Active / pressed surface | `#e6eaef` | `#2a313c` | `control-bgColor-active` |
| Default border `line()` | `#d1d9e0` | `#3d444d` | `borderColor-default` |
| Strong border `line_strong()` | `#818b98` | `#656c76` | `borderColor-emphasis` |
| Primary text `text()` | `#1f2328` | `#f0f6fc` | `fgColor-default` |
| Muted text `muted()` | `#59636e` | `#9198a1` | `fgColor-muted` |
| Disabled text | `#818b98` | `#656c76` | `fgColor-disabled` |
| Text on emphasis | `#ffffff` | `#ffffff` | `fgColor-onEmphasis` |
| Accent `brand()` / `info()` | `#0969da` | `#1f6feb` | `bgColor-accent-emphasis` |
| Accent text / link | `#0969da` | `#4493f8` | `fgColor-accent` |
| Success | `#1f883d` / text `#1a7f37` | `#238636` / text `#3fb950` | `bgColor-success-emphasis` / `fgColor-success` |
| Attention / warning | `#9a6700`; muted `#fff8c5` | `#d29922`; muted `#bb800926` | `fgColor-attention`; `bgColor-attention-muted` |
| Danger | `#cf222e` / text `#d1242f` | `#da3633` / text `#f85149` | `bgColor-danger-emphasis` / `fgColor-danger` |
| Accent muted background | `#ddf4ff` | `#388bfd1a` | `bgColor-accent-muted` |
| Success muted background | `#dafbe1` | `#2ea04326` | `bgColor-success-muted` |
| Danger muted background | `#ffebe9` | `#f851491a` | `bgColor-danger-muted` |
| Neutral muted background | `#818b981f` | `#656c7633` | `bgColor-neutral-muted` |
| Control background rest / hover | `#f6f8fa` / `#eff2f5` | `#212830` / `#262c36` | `control-bgColor-rest` / `-hover` |
| Checked control | `#0969da` | `#1f6feb` | `control-checked-bgColor-rest` |
| Primary button hover / active | `#1f883d` hover `#1a7f37` | `#238636` hover `#29903b` | `button-primary-bgColor-*` |
| Danger button hover / active | `#cf222e` hover `#a40e26` | `#da3633` hover `#b62324` | `button-danger-bgColor-*` |
| Focus outline | `#0969da` | `#1f6feb` | `focus-outlineColor` |
| Selection | `#0969da33` | `#1f6febb3` | `selection-bgColor` |
| Modal backdrop | `#c8d1da66` | `#21283066` | `overlay-backdrop-bgColor` |
| Shadow colour | `#25292e` | `#010409` | `shadow-resting-*` |

Rules:

- Light mode uses `#ffffff` as the app and card background and `#f6f8fa` for muted chrome (top bar, tool rail, inspector, status bar, modal backdrop context), which matches Primer. Dark mode uses `#0d1117` and `#151b23`.
- Use Primer functional roles, not ad-hoc hex values. If a new colour is needed, add the matching `@primer/primitives` token to both palettes with its token name in a comment.
- Semantic colours (accent, success, attention, danger) are used on primary buttons, selected rows, status pills, validation, and destructive actions. Never rely on colour alone: pair it with a word or an icon (`READY`, `RUNNING`, `SIMULATED`, `STALE`).
- Borders are 1 px `borderColor-default`; emphasis borders use `borderColor-emphasis`. Elevation uses surface steps plus Primer's subtle shadow role for popovers/modals, not heavy drop shadows or glassmorphism.
- Text contrast: body text at least 4.5:1, large text and UI at least 3:1. Do not put UI text below 12 px.

## Typography

- **Token stacks:** `FONT_STACK_SANS` (`'Mona Sans VF', -apple-system, BlinkMacSystemFont, 'Segoe UI', 'Noto Sans Backtick Fix', 'Noto Sans', Helvetica, Arial, sans-serif, ...`) and `FONT_STACK_MONO` (`ui-monospace, SFMono-Regular, SF Mono, Menlo, Consolas, Liberation Mono, monospace`) are kept verbatim in `primer.rs`.
- **Runtime faces:** egui cannot query OS font stacks, so the bundled **Inter** (`crates/muslin-app/assets/fonts/Inter.ttf`, SIL OFL) stands in for the sans stack and **JetBrains Mono** (`JetBrainsMono.ttf`, SIL OFL) for the monospace stack. They are installed at startup by `primer::setup`. This is a documented stand-in, not the Mona Sans/system font itself.
- **Type scale (Primer `text-*`):** caption / body small `12 px` (`0.75rem`), body medium `14 px`, body large / title small `16 px` (600 weight for titles), title medium `20 px` (600), title large `32 px` (600), subtitle `20 px`, display `40 px`, code block `13 px`.
- **In the app:** top-bar title `16 px` semibold, section labels `12 px` uppercase with slight tracking, body `12-13 px`, modal title `20 px` semibold, version pill `12 px` monospace, metrics right-aligned with units, data and technical readouts in JetBrains Mono.

## Spacing, shape, and components

- **Spacing:** Primer 4 px scale: `2, 4, 8, 12, 16, 24` px (`space-xxs`, `space-xs`, `space-sm`, `space-md`, `space-lg`, `space-xl`).
- **Radii:** `3 px` small, `6 px` default (buttons, inputs, cards, menu rows), `12 px` large (dialogs/modals, large cards), full pill for status labels.
- **Control sizes:** small `28 px`, medium `32 px`, large `40 px`; default border width `1 px`. Icon buttons are `32 x 32` with a `16 px` octicon and `6 px` radius; every icon-only button has a tooltip.
- **Buttons:** primary = Primer green `#1f883d`/`#238636` (hero actions such as Simulate, Export, Accept, Generate draft); default = white/dark control surface with `line()` border and `text()` label, hover `control-bgColor-hover`; danger = red text and red-muted background/border for destructive actions (Delete piece, Discard changes, Remove, Reset); disabled = `fgColor-disabled` on disabled surface.
- **Inputs and selects:** `32 px` tall, `6 px` radius, `line()` border, `surface_2()` fill, accent focus outline; combo boxes and numeric fields use the same visuals.
- **Checkboxes:** `16 px` box with `3 px` radius; unchecked has strong border and inset surface; checked fills with checked accent and draws a real octicon check mark. No text glyphs.
- **Sliders:** Primer track and filled accent range, round thumb with contrast ring, built as a custom widget with the normal drag interaction.
- **Segmented control:** `2 px` inset track on muted surface, selected segment as a raised card; used for Theme (`System` / `Light` / `Dark`).
- **Pills and tabs:** compact rounded labels for status (`READY`, `AVATAR`, `SIMULATED`) using muted/emphasis backgrounds; segmented tabs for view modes and inspector sections.
- **Lists, tables, trees:** row hover uses control hover surface; selected row uses `bgColor-accent-muted`/`selection-bgColor` with accent emphasis border or text; separators are 1 px `line()`. Sewing list, layers, pattern library, envelope lists, piece list, and inspector metrics all use these rows.
- **Dialogs and modals:** opaque `surface_2()` card with 1 px `line()` border, `12 px` radius, Primer shadow role, dimmed backdrop, 20 px semibold title, close octicon button in the header, right-aligned footer actions.
- **Menus:** combo boxes and menu rows use Primer control surfaces and hover states; no native OS menu look inside the window.
- **Layout:** canvas-first. v1.2.0 chrome uses a `48 px` top bar, `48 px` left tool rail, `320 px` right inspector, `48 px` bottom timeline, and `32 px` status bar, each with 4 px padding steps. The 2D pattern canvas and 3D viewport stay the largest surfaces.
- **Icons:** `@primer/octicons` 19.44.0, 16 px grid, filled paths flattened and rasterised once per `(context, icon)` to a cached alpha texture, then tinted with the active foreground role so icons are crisp in light and dark mode. `assets/octicons/` holds the unmodified SVG files. The old UI aliases map to real octicon names in `crates/muslin-app/src/icons.rs` (for example `save` → `file-check-16`, `magnet` → `table-16`, `spline` → `graph-16`, `layers` → `stack-16`, `rotate-3d` → `sync-16`, `library` → `book-16`).
- **Motion:** short functional transitions; the modal fade is brief and non-looping. Timeline playback advances frames at 12 fps.
- **Empty states:** one octicon, one sentence, one primary action. No cartoons, no emoji.

## Preview and showcase style

- **Showcase screenshots** in `assets/showcase/` come from the real app UI. The v1.2.0 light and dark window shots (`v12-primer-light.png`, `v12-primer-dark.png`, 1440 x 900) were captured from the real `muslin-editor` window running under **Xvfb** on **llvmpipe** software Vulkan (see [PERFORMANCE.md](PERFORMANCE.md#xvfb-window-captures-for-v120) for the exact recipe). Supporting v1.2.0 state images (`v12-primer-2d-light.png`, `v12-primer-settings-dark.png`, `v12-primer-library.png`, `v12-primer-export-light.png`, 1600 x 1000) come from the real `muslin-editor --screenshot` path on llvmpipe. They are not mockups.
- **Software SVG preview** (`muslin render` / `simulate --preview`) keeps its v0.1.0 palette and labels: `MUSLIN`, pattern title, `SOFTWARE PREVIEW / v<version>`, particle/triangle/time/spacing line, and `HEADLESS RENDER / v<version>`. It is labelled as a software preview and is not a GUI screenshot.
- **3D viewport renderer** keeps its studio background, subtle floor grid, warm muslin and cool steel cloth palette, and soft PBR-ish shading. Viewport chrome (toolbar, pills, status text) follows Primer light/dark.

## UI copy examples

- Empty state, no pattern: "No pattern open. Create a drape or open a `.muslin` file." Primary button: "New pattern".
- Stale simulation: "Pattern changed. Re-run the simulation to refresh results." Action: "Simulate on avatar".
- Settings, Theme: "Follow the system by default, or pick a light or dark theme." Options: System, Light, Dark.
- Destination path placeholder: "Destination .glb path" (matches the selected format).
- MCP error text: short, actionable, e.g. "No simulation result is available. Call run_simulation first."

## Checklist for new assets or UI

- [ ] Uses only Primer tokens from `primer.rs` (light and dark), or adds the matching `@primer/primitives` token to both palettes with its token name.
- [ ] No emoji or glyph icons; every UI icon is a real octicon from `assets/octicons/`.
- [ ] Works and stays legible in both Light and Dark mode, and under System.
- [ ] Text is real copy, no lorem ipsum, no invented claims.
- [ ] Uses Primer spacing (4 px steps), radii (3/6/12 px), control sizes, and 1 px borders.
- [ ] Functional colours are paired with a word or icon, never colour alone.
- [ ] Mark clear space and minimum size rules respected.
- [ ] Any screenshot or render is real output and labelled with how it was produced and the VM.
- [ ] Keyboard focus is visible (accent outline) and contrast meets 4.5:1 for body text.
