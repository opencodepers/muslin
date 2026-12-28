# Muslin on Adobe Spectrum 2

Muslin Web and the Muslin desktop app (`crates/muslin-app`) are both drawn from
one official Adobe token source. No colour, size or spacing value is typed by
hand in the web styles or the JS styles, and the desktop skin reads only the
generated Rust token module.

## Token package

| What | Value |
| --- | --- |
| Package | `@adobe/spectrum-tokens` (Spectrum 2 line, Apache-2.0) |
| Pinned version | **15.9.1** (published 2026-11-22) |
| Vendored input | `design/spectrum-tokens/src/*.json` (91 files), `LICENSE`, `PIN.json` |
| Tokens read | **2,724** (707 colour-set incl. alias chains, 980 scale-set, 1,037 base) |
| Generator | `design/gen-spectrum2.mjs` (`node design/gen-spectrum2.mjs`, `--check` for CI) |
| Generated web layer | `web/vendor/spectrum2.css` — 6,212 lines, 6,167 `--spectrum-*` custom properties (2,793 distinct names) |
| Generated Rust layer | `crates/muslin-app/src/spectrum_tokens.rs` — 275,055 bytes; `TOKEN_VERSION = "15.9.1"`, `TOKEN_COUNT = 2724` |

Rust module counts: `dark` 705, `light` 705, `base_color` 104, `desktop` 980,
`mobile` 980, `base_number` 678, `text` 14, `motion` 7.

**Motion:** `@adobe/spectrum-tokens` 15.9.1 has no motion tokens (the design
data has none either), so the motion values come from the pinned
`@react-spectrum/s2` 1.9.0 package: durations 0.13 / 0.15 / 0.2 / 0.3 s and
easing `cubic-bezier(0.45, 0, 0.4, 1)`, `cubic-bezier(0, 0, 0.4, 1)`,
`cubic-bezier(0.5, 0, 1, 1)`. They are emitted as `--spectrum-motion-*` in the
CSS and as `spectrum_tokens::motion` in Rust.

**What the generated CSS holds**

- `:root` — base tokens; `:root, [data-color-mode="light"]` and
  `[data-color-mode="dark"]`, plus `@media (prefers-color-scheme: dark)` for
  `data-color-mode="auto"` — every semantic colour token (accent, neutral,
  negative, informative, notice, positive; background base / layer-1 /
  layer-2; border; text; focus indicator; disabled; visual colours);
- `:root, [data-spectrum-scale="desktop"]` and the mobile scale at
  `max-width: 640px` or `[data-spectrum-scale="mobile"]` — spacing,
  typography sizes and line heights, component heights, track and handle
  sizes, radii;
- composite typography tokens are expanded (`-font-size`, `-line-height`, …);
- the font stack: `adobe-clean`, then `Source Sans 3`, then `Inter`.

**Fonts.** Adobe Clean is Adobe's licensed font and is not copied. The S2 font
stack lists `Adobe Clean` first and uses it where the machine has it. Bundled
free fonts (SIL OFL 1.1, in `web/vendor/fonts/` with their `*-OFL.txt` files,
and in `crates/muslin-app/assets/fonts/`): **Source Sans 3** 6.0.1 (variable,
latin) and **Inter** 6.0.1 (fallback). On a machine without Adobe Clean,
**Source Sans 3 draws the body and UI text** on both web and desktop; Inter
draws Latin text only if Source Sans 3 is missing. Code labels on desktop use
the egui monospace font; the web uses the system monospace stack.

## Web: generated CSS plus spec-built components (not Gen2 SWC)

We generate one CSS token stylesheet from `@adobe/spectrum-tokens` and build
each control to the S2 component spec. Reason: the Spectrum Web Components Gen2
package (`@adobe/spectrum-wc`) is still `2.0.0-beta.8` (not stable), and
`@react-spectrum/s2` 1.9.0 is React and needs a build step. The page is a plain
ES-module wasm page with no build server, so a generated CSS layer plus S2
markup and classes is the fit. Sources read for component states and sizing:
s2.spectrum.adobe.com component specs and the compiled S2 CSS in
`@react-spectrum/s2` 1.9.0 (focus ring 2 px thick, 2 px gap; heights 24 px
size S / 32 px size M desktop, 30 / 40 px mobile; slider track 4 px, handle
16 px; switch 26×16; checkbox box 16 px).

No Primer file remains: `web/vendor/primer*.css` is deleted, `index.html` loads
`vendor/spectrum2.css`, `vendor/fonts.css`, `src/app.css`, and no Primer class
or `--color-*` token is left in the page, `app.css` or `app.js`. The old
`crates/muslin-app/src/primer.rs` skin and the `opencodepers-ui` dependency are
deleted on desktop too.

### Every control and its Spectrum 2 component

| Control in Muslin | S2 component | Classes | S2 states | Where |
| --- | --- | --- | --- | --- |
| Run simulation, Export, Share, Run, Apply point, Grade, Grade all six sizes, Reset view, Compare, dialog close, form submit buttons | Button | `spectrum-Button` + `--fill --accent` or `--secondary`, `--sizeS` / `--sizeM` | default, hover, down, keyboard focus, disabled | top toolbar, viewport, inspector, export panel, edit forms, dialogs |
| Tool rail panel buttons, add, 3D / 2D / UV view icons, expand, inspector toggle, inspector quick actions (undo, redo, refresh, clock), transport buttons, zoom +/−, section headers, dialog close X | ActionButton | `spectrum-ActionButton --sizeS` (`--quiet` for icon-only and rail) | default, hover, down, focus, disabled, selected (`is-active`) | rail, viewport, inspector, transport, dialogs |
| Simulation steps, mesh spacing, iterations, substeps, wind speed, self-collision distance, playback speed, grade ease | Slider | `spectrum-Slider-input` (track 4 px, accent fill, 16 px round handle) | default, hover, down, focus, disabled | panel forms (generated rows) |
| Edit X / Y, nest gap, grade value, pattern widths, trim spacing / size / offset / start, buttonhole length / angle, pleat width / depth | NumberField | `spectrum-NumberField-input` | default, hover, focus, disabled | edit forms, inspector |
| Piece name, shared link text, trim / tack names, dialog text fields | TextField | `spectrum-TextField-input` | default, hover, focus, disabled | edit forms, dialogs |
| Template, Fabric, Piece, Outline point, Grade from / to, Seam line, Notch, Pleat, Sewing relation, Trim, Buttonhole, Pin group, Tack, UV island, camera view, export format | Picker | `spectrum-Picker-input` | default, hover, focus, disabled | panel forms, inspector, export |
| 3D Drape / 2D Pattern view tabs | Tabs | `spectrum-Tabs`, `spectrum-Tabs-item` (`is-active`, `aria-selected`) | default, hover, selected, focus | card header |
| Auto / Light / Dark theme choice, view chip | SegmentedControl | `spectrum-SegmentedControl` (`.tm-seg`, `is-active`) | default, hover, selected, focus | top toolbar |
| Avatar placement and body collision, self-collision, wireframe overlay in 3D, symmetry, export options toggles | Switch | `spectrum-Switch-input` (+ `tm-switch-input`), 26×16 track | off, on, hover, focus, disabled | panel forms, export |
| Reverse seam, shift-select, solve option checkboxes in edit and export forms | Checkbox | `spectrum-Checkbox-input` (+ `tm-checkbox-input`), 16 px box | off, on, hover, focus, disabled | panel forms, export |
| Inspector sections (Pattern, Edit pattern, Multi-select and rotation, Project, Export, UV, …) | Section / Disclosure | `spectrum-ActionButton` header with `aria-expanded` + caret, section body | open, collapsed, hover, focus | right inspector |
| Web / solver / simulation chips, status badges, overlap-free / error / notice states | Badge | `spectrum-Badge`, `--accent`, `--positive`, `--negative`, `--notice`, `--neutral` | static roles | card header, inspector, viewport, status |
| "What works and what is missing" links, open docs links | Link | `spectrum-Link` | default, hover, focus | status line, panels |
| Right inspector frame, preview cards, dialog boxes | Card | `spectrum-Card` | layer-1 surface with S2 border and radius | inspector, previews, dialogs |
| Viewport hint "Drag to orbit · wheel to zoom", control `title` hints | Tooltip | hint chip + native tooltip (`title`) styled in S2 neutral | static | viewport, rail |
| Thin custom scrollbars in rail, inspector, panel, export preview | Scrollbar | `::-webkit-scrollbar` / `scrollbar-color` with S2 grey tokens | default, hover | rail, inspector, panel |
| Every focusable control | Focus ring | 2 px indicator, 2 px gap, `--spectrum-focus-indicator-color` | `:focus-visible` | everywhere |

### S2 components Muslin does not use (honest list)

Muslin has no such control yet, so these are not styled: **ComboBox**,
**SearchField**, **TagGroup / Tag**, **ColorArea**, **ColorSlider**,
**ColorWheel**, **ColorField**, **ColorSwatch** (the web has no colour input),
**RangeSlider**, **ProgressBar**, **ProgressCircle**, **Meter**, **Avatar**,
**Table / TableView**, **TreeView**, **SideNavigation**, **Breadcrumbs**,
**Accordion**, **Calendar / DatePicker**, **Coachmark**, **ContextualHelp**,
**Divider** (used only as a token border), **FloatingActionButton**,
**IllustratedMessage**, **StatusLight**, **Steplist**, **Toast** (status text is
plain text, errors are inline), **AlertDialog**, **Menu**, **DropZone**,
**Tabs (vertical)**, **RadioGroup**, **InFieldProgressBar**.

## Desktop (`crates/muslin-app`)

- `crates/muslin-app/src/spectrum_tokens.rs` is generated from the same token
  JSON (`design/gen-spectrum2.mjs`): `dark` / `light` semantic colours,
  `base_color`, `desktop` / `mobile` scales (spacing, component sizes, radii,
  typography sizes and line heights), `base_number` (border widths, weights,
  opacity), `text`, `motion` (durations and easing).
- `crates/muslin-app/src/spectrum.rs` draws the skin from those tokens only
  (the old `primer.rs` is deleted and the `opencodepers-ui` dependency is
  removed from `Cargo.toml` and `Cargo.lock`).
- Widgets rebuilt to S2: buttons and quiet icon buttons (size S/M, fill accent
  / secondary / quiet), sliders (4 px rail, round handle), number fields,
  text fields, pickers, tabs (accent underline), switches, checkboxes,
  segmented rows, sections, chips / badges, tooltips, scrollbars, focus rings
  (2 px + 2 px gap) and dialogs.
- Layout follows the mockup: full-height narrow left icon rail, top toolbar,
  main column card with header row and view tabs, chip rows, big centre view
  (2D / 3D / UV) with a small view chip top-left, three preview cards below
  (Pattern, UV atlas, Texture), right inspector column with collapsible
  section rows, and a thin bottom status bar with three groups.
- Captures: `docs/measurements/after-desktop-1440-dark.png`,
  `after-desktop-1440-light.png`, `after-desktop-3d-dark.png`,
  `after-desktop-studio-light.png`, `gallery-desktop-dark.png`,
  `gallery-desktop-light.png`.

## Gallery

`docs/spectrum2-gallery.html` shows every component above in dark and light,
with the web components on the left and the desktop gallery capture on the
right. Rendered images: `docs/measurements/gallery-dark.png` (dark) and
`gallery-light.png` (light). The desktop gallery is also reachable with
`muslin-editor --ui-demo spectrum-gallery`.

## Checks that enforce this

1. `node web/scripts/check-spectrum.mjs` (CI step **Spectrum 2 static check**,
   runs before the browser check):
   - fails if `web/vendor/spectrum2.css` or
     `crates/muslin-app/src/spectrum_tokens.rs` differ from the generator
     output (`gen-spectrum2.mjs --check`);
   - fails on any Primer class, Primer stylesheet, Primer token (`--color-*`)
     or the word Primer in `index.html`, `app.css`, `app.js`;
   - fails on a hard-coded colour (hex, `rgb()`, `hsl()`, named colour), font
     size or spacing length in `app.css`, in `style="…"` attributes in
     `index.html`, or in the JS styles (`.style.*`, inline style strings,
     canvas `ctx.font`, and any colour literal anywhere in `app.js`);
   - fails on any `button`, `select`, `input` or `a` in `index.html` without a
     `spectrum-…` component class.
2. `web/scripts/check-web.mjs` runtime S2 checks (in the CI web job):
   - every visible `button`, `select`, `input`, `textarea` and `a` on the
     desktop page, the Export panel and the phone page carries a
     `spectrum-…` component class;
   - the token layer drives body type (`adobe-clean`, `Source Sans 3`,
     `Inter`), body background equals `--spectrum-background-base-color`, and
     the focus ring tokens resolve.
3. `cargo test -p muslin-app` snapshot and window tests draw the desktop UI
   with the S2 skin (`--ui-demo spectrum-gallery` included).

## Still open (honest list)

- Web range slider fill is a fixed gradient (it does not track the current
  value yet); the desktop slider fill follows the value.
- Web tooltips are the native `title` attribute and the viewport hint chip;
  there is no floating S2 tooltip component on either client yet.
- Desktop text fields and pickers inside large forms keep egui's immediate
  text editing with S2 visuals; IME and selection behaviour is egui's.
- Web dialogs use the S2 dialog shape for the import and export dialogs, but
  no modal focus trap is implemented.

## Tier layers, shared primitives and workbench

Generated by `node design/gen-spectrum2.mjs` from the same pinned `@adobe/spectrum-tokens` 15.9.1 JSON into `web/vendor/spectrum2.css` (6,481 lines, 6,416 `--spectrum-*` custom property declarations) and `crates/muslin-app/src/spectrum_tokens.rs`.

| Tier | Count | What it holds |
| --- | --- | --- |
| Tier 1 core / alias | **2,737** | 2,724 official Spectrum 2 tokens (707 colour, 980 scale, 1,037 base) + 7 motion tokens (`@react-spectrum/s2` 1.9.0) + 6 z-layer tokens |
| Tier 2 semantic | **84** | surface (base, layer-1, layer-2, elevated, selected), ink (default, subdued, disabled, accent, status), border (default, muted, strong, status), focus ring, status (positive/notice/negative/info/neutral), density name + comfortable/compact rows |
| Tier 3 component | **66** | button, icon button, field, number field, slider field, picker, tabs, segmented control, switch, checkbox, table, badge, toast, dialog, panel, split pane, toolbar, status bar, scroll list, tooltip |

Density: CSS defaults to comfortable on `:root, [data-density="comfortable"]`; `[data-density="compact"]` overrides the semantic density block. Rust exposes `spectrum_tokens::density_comfortable` and `density_compact`; desktop `--density comfortable|compact` and `spectrum::control_height()` / `panel_padding()` / `table_row_height()` / `tab_height()` / `segmented_height()` read them. Motion: `@media (prefers-reduced-motion: reduce)` and `[data-reduced-motion="true"]` set all durations to 0 ms. Web workspace `index.html` sets `data-density="compact"`; `workbench.html` defaults comfortable.

### Shared primitives (same names and shapes)

| Primitive (web `primitives.js` / desktop `primitives.rs`) | Web component classes | Desktop function |
| --- | --- | --- |
| Button | `Button`, `Button--accent/secondary/quiet`, `Button--sizeS/M`, loading spinner | `button` |
| IconButton | `ActionButton`, `ActionButton--quiet`, `is-active` | `icon_button` |
| Tabs | `Tabs`, `Tabs-item` | `tabs` |
| SegmentedControl | `SegmentedControl`, `.tm-seg-btn` | `segmented_control` |
| SliderField (slider + number field) | `Slider`, `Slider-input`, `NumberField-input` | `slider_field` |
| NumberField / TextField / Picker / ComboBox | `NumberField-input`, `TextField-input`, `Picker-input`, `op-combo*` | `number_field`, `text_field`, `picker`, `combobox` |
| Switch / Checkbox | `Switch`, `Checkbox` | `switch`, `checkbox` |
| Tooltip / Badge / Toast | `Tooltip` (floating `#op-tooltip`), `Badge`, `Toast` | `tooltip`, `badge`, `toast` |
| Section / Disclosure | `Disclosure`, `op-card`/`op-section` | `section`, `disclosure` |
| SplitPane / Table / ScrollList | `op-split*`, `Table`, `op-scroll-list` | `split_pane`, `table`, `scroll_list` |
| Dialog / Toolbar / StatusBar / PanelHeader | `Dialog`/`op-dialog*`, `Toolbar`, `StatusBar`, `PanelHeader` | `dialog`, `toolbar`, `status_bar`, `panel_header` |

Every primitive owns measured text (label row and hint row heights reserved), minimum sizes from component tokens, ellipsis truncation inside its clip rect and spacing from tokens. Legacy opencodepers names remain as aliases where the web app used them (`TextInput`, `NumberInput`, `Slider`, `Toggle`, `Dropdown`, `SectionHeader`).

### Workbench

- **Web:** `web/workbench.html` (copied to `web/dist/workbench.html` by `web/scripts/build-web.mjs`); query parameters `?theme=dark|light&density=comfortable|compact&motion=reduce`, live colour-mode, density and motion controls, open-dialog specimen. 10 cards, all 23 primitives in default, hover, active, focus, disabled, error, empty and loading states. Screenshots: `docs/measurements/workbench-web-{1440,390}-{dark,light}-{comfortable,compact}.png` and `workbench-web-dialog-1440-dark.png`.
- **Desktop:** `muslin-editor --ui-demo spectrum-workbench` (alias `spectrum-gallery`), `--ui-demo spectrum-workbench-bottom` for the scrolled half, `--theme dark|light`, `--density comfortable|compact`. Screenshots: `docs/measurements/workbench-desktop-1440-{dark,light}-{comfortable,compact}.png` and `...-bottom.png`.
- The workbench is the audit gate: no feature work until it exists and the audit is clean, and every UI change adds a workbench case and a screenshot (see `AGENTS.md` and `docs/ROADMAP.md`).

### Checks that enforce it

- `node web/scripts/check-spectrum.mjs`: generator `--check` (token layer current), Tier 2/Tier 3/density/reduced-motion/z markers in CSS and Rust, no Primer anywhere, no hard-coded colour/font size/spacing/radius in `app.css`, `primitives.css`, `index.html`, `workbench.html`, `app.js`, `primitives.js`, `workbench.js`, every static HTML control carries a Spectrum 2 class, and no hard-coded colour/font size/radius/spacing in `crates/muslin-app/src/{app,spectrum,primitives,workbench}.rs`.
- `web/scripts/check-web.mjs`: runtime S2 scan and version checks against 2.6.0 / 2.7.0-web.11. The workbench interactions and overflow checks were run with Playwright during this audit (results in `docs/DESIGN_AUDIT.md`); the workbench page is copied into `dist` by `build-web.mjs` and its primitive coverage is asserted by `check-spectrum.mjs`.
