# Muslin visual design audit: Spectrum 2 rebuild

This audit covers Muslin Web and the Muslin desktop app (`muslin-editor`) at the
time of the Spectrum 2 rebuild (desktop 2.5.0, web 2.7.0-web.10). It lists what
was inspected, what was wrong, what was fixed in this turn, and what is still
open. Screens are 1440×900 and 390×844 (phone), in dark and light. All images
are in [docs/measurements](measurements/).

## What was inspected

| Client | Screens and states | Images |
| --- | --- | --- |
| Web | Main screen 3D drape and 2D pattern (dark, light), phone 390 px (dark, light), empty state before a run, Status dialog, keyboard focus ring, Export panel, edit forms, inspector sections (open / collapsed), disabled controls, 3D handles, previews, status bar | `before-web-*.png`, `after-web-*.png`, `gallery-*.png`, `web/checks/*.png` |
| Desktop | Main window 3D drape and 2D pattern (dark, light), 3D view, AI Studio (light), Spectrum 2 gallery (`--ui-demo spectrum-gallery`), dialogs, disabled and hover pixels covered by egui tests and snapshots | `before-desktop-*.png`, `after-desktop-*.png`, `gallery-desktop-*.png`, `crates/muslin-app/tests/snapshots/*.png` |
| Both | Every interactive control (Button, ActionButton, Slider, NumberField, TextField, Picker, Tabs, SegmentedControl, Switch, Checkbox, Section, Badge, Link, Card, Tooltip, scrollbar, focus ring) in dark and light | `gallery-dark.png`, `gallery-light.png`, [spectrum2-gallery.html](spectrum2-gallery.html) |

## How the layout follows 25tonsna's mockup (`muslin-layout.png`)

| Mockup element | Web (1440) | Desktop | Reason |
| --- | --- | --- | --- |
| Full-height narrow left icon rail: tool group, plus, lower group, separator, view icons, bottom expand + grid icons | `.tm-rail`: panel buttons, add, view icons (3D / 2D / UV), bottom expand and inspector toggle | Same icon rail in `spectrum.rs` | View and panel switches stay in one fixed strip so the work area never moves; the rail names the tools by icon only. |
| Top toolbar: small buttons left, title / tab block, square icon buttons + segmented control + field right | Brand and Web badge, Run / Export / Share; document title and subtitle; Status, Auto / Light / Dark segmented control, theme icon, build field | Same toolbar order | Global actions act on the whole project, so they sit above all panels; the build field shows the shipped version. |
| Main column card: header row + tabs, pill chip rows, big centre view (2D / 3D / UV on dark canvas) with small tab chip top-left, three equal preview cards below (Pattern, UV atlas, Texture) | Card with title + view tabs + result count, chip rows (template, fabric, pieces, state, steps, particles, triangles), canvas with top-left view chip, transport row, three preview cards | Same card: header row, tabs, chips, canvas with view chip, three preview cards | The tab strip picks the channel in the view; chips show the state of the current pattern at a glance; the previews preview pattern, UV atlas and fabric texture beside the main view. |
| Right inspector column: header block, row of small buttons, fields with value boxes right, segmented rows, toggles, long field, stacked collapsible section rows with square icon + label, one value at right | `#panel`: "Pattern and run" header, solver badge, quick action buttons, then collapsible S2 sections (Pattern, Edit pattern, Multi-select and rotation, Project, …) with square icon + label | Same inspector order | Edit the selected thing, then tune values directly below it; each section folds so long forms stay navigable. |
| Thin bottom status bar with three groups | `#status-line`: solver version / pattern / simulation / renderer, limits summary, backend | Same three status groups | One line of facts about what the last run did and what the build cannot do; the full limits text is in the Status dialog and the span's title. |
| Responsive width | Breakpoints at 1180 px (rail inline, panel narrower), 900 px (single column, page scrolls, rail becomes a strip), 480 px (compact toolbar) | Desktop window minimum, panels resize | The browser is usable on a phone; the phone keeps the same order and the rail moves above the card. |

## Web findings and fixes

| # | Finding | Where seen | Fix |
| --- | --- | --- | --- |
| 1 | Primer look: GitHub blue focus rings, flat grey buttons, no S2 layers or font stack | `before-web-*.png` | Generated `spectrum2.css` (6,167 custom properties from `@adobe/spectrum-tokens` 15.9.1); Primer CSS files deleted; `index.html`, `app.css`, `app.js` rewritten on S2 tokens and S2 component classes. |
| 2 | Layout did not follow the mockup: left rail missing, previews missing, inspector was a flat list | `before-web-1440-dark.png` | New shell: full-height icon rail, top toolbar with segmented theme control, main card with header tabs, chip rows, canvas with view chip, transport and three preview cards, right inspector with collapsible sections, three-group status bar. |
| 3 | 2D pattern label overlapped the new view chip top-left | first smoke run | The 2D canvas title is drawn bottom-left; the chip stays top-left. |
| 4 | Texture preview painted the accent colour (looked like a blueprint) | first smoke run | Neutral `--spectrum-gray-200` ground with `--spectrum-gray-500` weave lines, neutral label. |
| 5 | Unchecked checkboxes showed a tick because the check gradient was always applied | `gallery-dark.png` | Check mark gradient only on `:checked`; unchecked is an empty S2 box. |
| 6 | Inspector section titles clipped at 390 px ("MULTI-SELECT AND ROTATION") and made the page 26 px wider than the phone | phone 390 | Section titles wrap (`white-space: normal`, `min-width: 0`); phone body scroll width is 390. |
| 7 | Status bar limits paragraph filled four lines at 1440 and was clipped by an ellipsis | `desktop-multiselect-2d-1440.png` (first run) | Status bar shows a one-line limits summary with the full text as `title`; full limits list stays in the Status dialog. No clipped text. |
| 8 | 3D drag handles floated over the empty state before a run | `after-web-empty-dark.png` (first run) | 3D piece and item handles are hidden while there is no simulation result (`!state.result`). |
| 9 | 3D orbit test dragged from the canvas centre, which is now where the cloth handles sit | check-web first run | Orbit drag starts at 80 % / 22 % of the canvas, clear of handles; the camera still orbits and redraws. |
| 10 | Trims and buttonhole probe sampled one pixel on a small ring and read an anti-aliased edge at the larger canvas scale | check-web | The probe samples four points inside the first trim triangle and keeps the most opaque pixel; the item must still be painted. |
| 11 | Multi-select test clicked the dart apex under the previous selection's centre handle | check-web | The test clears the selection (click on empty canvas) before picking the dart; selection logic is unchanged. |
| 12 | Theme test expected Primer colours | check-web | Updated to S2 dark `rgb(17, 17, 17)` and light `rgb(255, 255, 255)` (background-base-color); the theme check and S2 token check pass. |
| 13 | Canvas, thumbnail and preview colours were hand-typed Primer hex values | `app.js` | Read at runtime from S2 tokens (`tok()`, `tokAlpha()`, `rgbAlpha()`); canvas font uses Source Sans 3 / Inter. |
| 14 | Range inputs, selects, checkboxes, switches and section headers were unstyled Primer controls | panels, export, edit forms | `spectrum-Slider-input`, `spectrum-Picker-input`, `spectrum-NumberField-input`, `spectrum-TextField-input`, `spectrum-Switch-input`, `spectrum-Checkbox-input`, `spectrum-ActionButton` section headers with `aria-expanded`; runtime scan finds 0 controls without a `spectrum-` class. |

## Desktop findings and fixes

| # | Finding | Fix |
| --- | --- | --- |
| 1 | Primer skin (`primer.rs`) and the `opencodepers-ui` dependency | Deleted `primer.rs` and removed `opencodepers-ui`; `spectrum.rs` draws all widgets from `spectrum_tokens.rs` only. |
| 2 | Primer colours, radii, sizes, fonts | `spectrum.rs` maps S2 roles (background layers, borders, content, accent, negative, positive, notice, focus ring); sizes, spacing, radii, typography and motion come from the generated tokens; bundled Source Sans 3 and Inter (OFL) replace JetBrains Mono. |
| 3 | Widgets off the S2 spec | Buttons (fill accent / secondary / quiet, size S/M), quiet icon buttons, sliders (4 px rail, round handle), number fields, text fields, pickers, tabs (accent underline), switches, checkboxes, segmented rows, sections, chips / badges, tooltips, scrollbars, focus ring (2 px + 2 px gap), dialogs. |
| 4 | Layout did not follow the mockup | Left full-height icon rail, top toolbar, main column card (header row, tabs, chips, big view with view chip, three preview cards), right inspector with collapsible icon + label section rows and value at right, thin three-group status bar. |
| 5 | Desktop captures showed the old skin | New captures `after-desktop-1440-dark.png`, `after-desktop-1440-light.png`, `after-desktop-3d-dark.png`, `after-desktop-studio-light.png`, `gallery-desktop-dark.png`, `gallery-desktop-light.png`; the egui snapshots in `crates/muslin-app/tests/snapshots/` are regenerated; `--ui-demo spectrum-gallery` renders the component gallery. |

## Checks added so these cannot come back

- `web/scripts/check-spectrum.mjs` (CI step **Spectrum 2 static check**, before
  the browser check): generated CSS and Rust token layers are current, no
  Primer class / token, no hard-coded colour, font size or spacing in `app.css`,
  `index.html` or `app.js`, and every `index.html` control has an S2 class.
- Runtime scan in `check-web.mjs`: every visible control on the desktop page,
  the Export panel and the phone page carries a `spectrum-…` class, body font
  stack is `adobe-clean`, `Source Sans 3`, `Inter`, body background equals the
  S2 base token, and focus ring tokens resolve.
- `layoutScan` at 1440 and 390 px: no sideways scroll, no offscreen or clipped
  text.
- Desktop: `cargo fmt --check`, `cargo clippy --workspace --all-targets -- -D
  warnings`, `cargo test -p muslin-app` (29 tests, includes snapshot and window
  tests drawn with the S2 skin).

## Still open (honest list)

- **Web slider fill is static.** Range inputs use an S2 track and round handle,
  but the accent fill is a fixed gradient and does not track the current value.
  The desktop slider fill follows the value.
- **No floating S2 tooltip** on either client: web uses the native `title`
  attribute and the viewport hint chip, desktop uses an egui hover text drawn
  in the S2 tooltip style.
- **Web dialogs** (Status, and the forms) use the S2 dialog shape, but there is
  no modal focus trap; Escape and the backdrop close the Status dialog.
- **Desktop text fields and pickers** keep egui's immediate text editing with
  S2 visuals; IME and selection behaviour is egui's.
- **Old showcase images in README** (v1.x – v2.1.0) show the old Primer look
  because they are captures of those releases; the new Spectrum 2 captures are
  at the top of the Showcase section and in `docs/measurements/`.
- **Phone previews stay small** (three cards side by side at 390 px); they
  remain readable and nothing overflows, but they are not restacked.

---

# Round 2 - 25tonsna design-system order (desktop 2.6.0, web 2.7.0-web.11)

This round applied the same design-system order to Muslin, desktop and web, before any feature work. The audit ran first in the real builds and was repeated after the fixes. All paths below are relative to `docs/measurements/`.

## How the audit was run

- **Web:** built `web/dist` served by `web/scripts/serve-web.mjs`; headless Chromium (Playwright) at 1440x900 and 390x844, dark and light, `data-density="compact"` on the workspace and both densities on `workbench.html`. Checks: horizontal overflow/clipping of every visible element, control hit sizes and classes, console/page errors, live slider fill, floating tooltip, dialog focus trap and Escape restore, ComboBox filtering. Before images: `audit-before-web-{1440,390}-{dark,light}.png`.
- **Desktop:** debug `muslin-editor` rendered offscreen with wgpu on llvmpipe at 1440x900; dark/light, comfortable/compact; the workbench at 1440x2000 (top and scrolled bottom). Before image: `audit-before-desktop-1440-dark.png`. After images: `audit-after-desktop-1440-{dark,light,dark-compact}.png`, `workbench-desktop-1440-{dark,light}-{comfortable,compact}[-bottom].png`.
- **Structural checks:** `node web/scripts/check-spectrum.mjs` (token generation freshness, Tier 2/3 + density + reduced-motion markers, Primer absence, no hard-coded colour/font size/spacing/radius in web or desktop primitives, S2 class on every static HTML control). Live interaction checks were run with Playwright; results are listed per defect.

## Defects found and fixed

| # | Surface | Defect | Cause | Fix (token / primitive, not a one-off) | Before -> after | State |
| --- | --- | --- | --- | --- | --- | --- |
| 1 | Web workspace | Status bar limits text cut off at the right edge at 1440 | Status bar used a single non-wrapping limits paragraph wider than the bar | Status item is `min-width: 0`, the bar uses the S2 primitives and shows the one-line limits summary; the full list is in the Status dialog and the `title` | `audit-before-web-1440-dark.png` -> `audit-after-web-1440-dark.png` (clipped list empty at 1440 and 390) | fixed |
| 2 | Web workspace + workbench | Slider fill did not follow the value (fixed gradient) | No code updated a fill variable from `input.value` | `syncSliderFill` writes `--tm-fill` as a percentage; installed globally and called on bind, panel render, input and change; verified 27.27 % -> 81.82 % after moving the slider | `audit-before-web-1440-dark.png` -> `audit-after-web-1440-dark.png`, `workbench-web-1440-dark-comfortable.png` | fixed |
| 3 | Web workspace + workbench | Missing floating S2 tooltip; only native `title` hints | Tooltip primitive was CSS-only | `#op-tooltip` (`role="tooltip"`, S2 Tooltip surface) shown on `pointerover`/`focusin` for `[title]` and `[data-tooltip]`, hidden on leave/scroll/Escape, positioned from tokens; verified text "Pattern and run" on IconButton hover | `audit-before-web-1440-dark.png` -> `workbench-web-1440-dark-comfortable.png` | fixed |
| 4 | Web Status dialog, workbench dialog | Dialogs had no focus trap and did not return focus | `openDialog` only toggled `hidden` | Shared `openDialog`/`closeDialog`: moves focus into the dialog, traps Tab/Shift+Tab via the `focusables` list, Escape closes, focus returns to the opener. Verified with real keyboard: Shift+Tab from first lands on last ("Export OBJ"), Escape hides and puts focus back on `[data-open-dialog]` | `audit-before-web-1440-dark.png` -> `workbench-web-dialog-1440-dark.png` | fixed |
| 5 | Web edit panels (Pattern / Edit) | Text field and picker inputs clipped at the right edge (1460 px at 1440; 437 px at 390) | Primitive minimum width (`--spectrum-component-field-min-width`, 192 px) forced wider controls than the two-column edit grids (`1fr 1fr`) | Primitives keep their minimum at standalone use; the app edit fields set `min-width: 0` and every edit grid uses `minmax(0, 1fr)` tracks. Verified clipped list is empty at 1440 and 390, dark and light | `audit-before-web-1440-dark.png`, `audit-before-web-390-dark.png` -> `audit-after-web-1440-dark.png`, `audit-after-web-390-dark.png` | fixed |
| 6 | Web workbench ComboBox | The static "open" list sat on top of the next state label ("Template") | The dropdown is absolutely positioned for live use, including in the specimen | Specimen with `open: true` gets `is-open-specimen`, which puts the list in normal flow below its field. Verified no card element crosses the viewport or overlaps a label | workbench Web before fix (observed) -> `workbench-web-1440-dark-comfortable.png` | fixed |
| 7 | Web workbench labels (1440) | State labels wrapped mid-label ("SEG. DISABLED", "PICKER DISABLED") | Label column was 36 px (`spacing-400 * 3`) | Label column is 96 px (`spacing-400 * 8`) using the spacing token scale; labels fit on one line and the state row keeps its reserved row height | workbench Web before fix -> `workbench-web-1440-dark-comfortable.png` | fixed |
| 8 | Web workbench (390) | Number field in the split-pane specimen overflowed to 432 px | Fixed split-pane columns plus the slid number field width could not shrink | Split pane stacks under 700 px (handle becomes a horizontal divider) and pane content uses `minmax(0, 1fr)`; verified no clipped element at 390 in both densities | workbench Web before fix -> `workbench-web-390-dark-comfortable.png`, `workbench-web-390-dark-compact.png` | fixed |
| 9 | Web workbench dialog | Focus did not return to "Open dialog" after Escape | Opener was read from `ev.currentTarget` after an async import resolved (null by then) | `workbench.js` imports `openDialog` directly and captures `ev.currentTarget` synchronously | verified: `dialogFocusRestored: true` | fixed |
| 10 | Desktop workspace | 3D viewport hint line clipped at the right edge ("...to rotate |") | Painted without a width check at `rect.left() + 14` | Truncated with an ellipsis to `rect.width() - spacing-400 * 2` and the full text is attached as the hover tooltip on the hint strip; font and colour are `TEXT_MICRO` and a white token | `audit-before-desktop-1440-dark.png` -> `audit-after-desktop-1440-dark.png` | fixed |
| 11 | Desktop and web | No component workbench, no density, missing shared primitives | Only a partial gallery existed (button/slider/fields); primitives were scattered in `spectrum.rs` and `app.js` | Added `crates/muslin-app/src/primitives.rs` and `workbench.rs`, `--density comfortable|compact` tokens and helpers, expanded `web/src/primitives.js`/`primitives.css` and `workbench.html`/`workbench.js`; same 23 primitive names on both surfaces | `audit-before-desktop-1440-dark.png` -> `workbench-desktop-1440-dark-comfortable.png`, `workbench-web-1440-dark-comfortable.png` | fixed |
| 12 | Desktop tokens | Hard-coded colours and font sizes outside the generated token module (4 `Color32` literals in `spectrum.rs`, 21 in `app.rs`, 247 numeric `.size(...)` calls, one numeric radius) | Older code predated the token layer | Replaced with token roles (`base_color::WHITE`, dark preview tokens, palette roles for piece colours, `TEXT_MICRO`/`TEXT_CAPTION`/`TEXT_BODY_*`, radius tokens); `check-spectrum.mjs` now fails CI if any returns in `app.rs`, `spectrum.rs`, `primitives.rs` or `workbench.rs` | static check failure list -> `check-spectrum.mjs` passes (0 hard-coded) | fixed |
| 13 | Web README | README images still showed the old Primer skin (v1.6 - v2.1.0 showcase) | Old showcase embeds were never replaced after the S2 rebuild | README showcase now embeds only the current 2.6.0 desktop/web captures, the workbench and audit before/after pairs; the old Primer images stay in `assets/showcase/` as historical files and are no longer embedded | old README -> new Showcase section | fixed |
| 14 | Desktop workbench | Icons missing on icon buttons / disclosures, text centred in fields and table cells, badge labels hidden | Wrong Octicon aliases for the desktop set; shared painter anchored every `LEFT_CENTER`/`RIGHT_CENTER` text at the rect centre | Aliases mapped to desktop icons (`media`, `magnet`, `settings`, `rotate-ccw`, `pin`, `undo-2`, `redo-2`, `trash-2`, `folder-open`, `triangle-alert`); `draw_clipped` computes the anchor from `Align2`; badge labels painted on their tokens | first desktop workbench capture -> `workbench-desktop-1440-dark-comfortable.png`, `...-bottom.png` | fixed |
| 15 | Desktop density | No compact density existed | No density tokens or flag | Generated density tokens (`density_comfortable` / `density_compact`) and `--density`; shared primitives and workbench use `control_height()`, `panel_padding()`, `table_row_height()`, `tab_height()`, `segmented_height()` etc. | `workbench-desktop-1440-dark-compact.png`, `audit-after-desktop-1440-dark-compact.png` | fixed |

## Not fixed this turn (plain list)

- Desktop workbench captures are split into top and scrolled-bottom images (`workbench-desktop-1440-*-bottom.png`) because the offscreen wgpu texture limit is 2048 px; one image cannot hold the full 2,000+ px tall screen.
- The desktop workbench is a display-only specimen screen (forced states). Keyboard interaction, focus trap and live filtering are verified in the real desktop app and in the web workbench, not by clicking desktop workbench specimens.
- Desktop compact density switches the shared S2 primitives, toolbar/status and the workbench. Some older layout constants in `app.rs` (canvas gutters, preview card heights) still use fixed tokens rather than density-switched tokens.
- `--theme system` on the web preview in this environment follows the host preference; only explicit dark and light were captured.
- Hardware GPU, Firefox, Safari, iOS and physical phones remain untested.


---

# Round 3 - leftover UI defects and roadmap UI (desktop 2.7.0, web 2.7.0-web.12)

All paths below are relative to `docs/measurements/`. Before images were captured on the unchanged builds; after images are from the rebuilt desktop and web builds.

## UI defects found and fixed

| # | Surface | Defect | Cause | Fix (token / layout, not hand-placed text) | Before -> after | State |
| --- | --- | --- | --- | --- | --- | --- |
| 1 | Desktop 2D view | Shoulder and armhole measurement callouts overlapped each other when pieces sat close | Callouts drew at fixed pixel offsets from each measured point, with no shared layout area or measurement | `primitives::layout_callout_band` measures every label, stacks callouts in a reserved band above the piece inside the workarea (three rows), draws a leader line and dot to each measured point, and collapses overflow to a count badge (`3 more`). `fit_view` reserves `callout_band_height()` so the layout does not depend on zoom. Tests: `callouts_stack_without_overlap_and_collapse_to_more_badge`, `callout_layout_does_not_depend_on_anchor_zoom`. | `audit-before-desktop-2d-callouts.png` -> `audit-after-desktop-2d-callouts.png` | fixed |
| 2 | Desktop and web inspector | Inspector header/search overlapped the next section when the list scrolled | Header sat inside the scrolling column; web header had no fixed token height and no search field | Added `LAYOUT_DENSITY` tokens in `design/gen-spectrum2.mjs` (`inspector_header_height` 136/112) and generated `inspector_header_height()` in Rust and `--tm-inspector-header-height` in CSS. Desktop inspector header is an `allocate_ui_with_layout` block of that fixed height with a separator and the list ScrollArea below it. Web header is fixed with `flex: 0 0 var(--tm-inspector-header-height)` and the list scrolls under it; added the inspector search field that filters rows. | `audit-before-desktop-inspector-scroll.png`, `audit-before-web-inspector-scroll.png` -> `audit-after-desktop-inspector-scroll.png`, `audit-after-web-inspector-scroll.png` | fixed |
| 3 | Desktop shell layout | Old `app.rs` layout constants did not density-switch | `TOP_BAR_HEIGHT`, `BOTTOM_BAR_HEIGHT`, `RAIL_WIDTH`, `INSPECTOR_WIDTH`, `TIMELINE_HEIGHT`, `STUDIO_SPLIT` were hard-coded in `app.rs` | Moved all six to generated density tokens with accessors (`top_bar_height()`, `bottom_bar_height()`, `rail_width()`, `inspector_width()`, `timeline_height()`, `studio_split()`), replaced every use, and added a "Shell layout chrome" workbench card that shows token values and the specimen; compact density visibly shrinks bars, rail, inspector, header, callout band and timeline. | old workbench -> `audit-after-desktop-workbench-layout.png`, `audit-after-desktop-workbench-layout-compact.png` | fixed |
| 4 | Desktop and web status bar | Validation count overlapped the long status message/hint introduced with the validation feature | Left message and right status items were laid out in overlapping directions without truncation | Right-side items now allocate first (adapter, validation count), hint and message use truncating labels on desktop; web status items already truncate. Validation count reads `N validation error(s)` from the core validator. | `audit-after-desktop-inspector-scroll.png` after status bar fix | fixed |
| 5 | Desktop 3D viewport | Collision legend and count badge overprinted the viewport drag/orbit hint strip, found while capturing the overlay evidence | Badge y was `rect.bottom() - SPACE_MD`, inside the `SPACE_XL` hint strip drawn at the bottom of the viewport | Badge and legend moved up by the hint strip height (`rect.bottom() - SPACE_XL - SPACE_MD`); desktop screenshot `audit-after-desktop-collision-overlay.png` now shows the badge above the hint line with no overlap. No hand placement: the offset uses the same `SPACE_XL` token as the hint strip. | overlapping capture -> `audit-after-desktop-collision-overlay.png`, `audit-after-desktop-collision-overlay-tshirt.png` | fixed |
| 6 | Web status bar | Adding the validation count made the status bar wrap to two rows when the simulation text was long, then unwrap to one row after an edit; the footer height shifted 45 px -> 25 px and the 2D canvas height shifted 572 px -> 592 px, moving handles under the pointer | `.tm-status` and `.tm-status-group` had `flex-wrap: wrap` on desktop; `status-limits` repeated a long visible sentence | Desktop status bar and groups are `flex-wrap: nowrap` with one-line items and the visible limits text shortened to `limits: full list in Status (hover)` (full text stays in the tooltip and Status dialog); mobile keeps wrapping. `check-web.mjs` now covers the stable layout and the swatch/status checks. | debug capture of 45 px footer -> `audit-after-web-inspector-scroll.png` (25 px footer, one line) | fixed |
| 7 | Web fabric swatches | Swatch names overprinted the next row of swatches | `primitives.css` loads after `app.css` and its `.spectrum-ActionButton` height (24 px) won over the `.tm-swatch` height | Added higher-specificity `.tm-swatches .spectrum-ActionButton.tm-swatch` with `height: auto`, normal wrapping names and a 3-column grid; `check-web.mjs` asserts no two swatch rectangles overlap. | overlapping capture -> `audit-after-web-fabrics-avatar.png` | fixed |
| 8 | Web seam warning and validation panel | Warning text was unreadable on a solid red negative background; validation rows clipped to 24 px and overprinted the next section | Used `--spectrum-negative-background-color-default` (solid fill) for the panel, and `primitives.css` `.spectrum-ActionButton` height beat `.tm-validation-issue` | Panels use `--spectrum-negative-subtle-background-color-default` with readable negative content colour; validation rows use `.tm-validation-section .tm-validation-issue` with `height: auto`, normal wrapping and visible overflow. | warning/validation captures with solid red -> `audit-after-web-seam-preview.png`, `audit-after-web-validation.png` | fixed |

The workbench has the shell layout token card with validation and collision badges (`crates/muslin-app/src/workbench.rs`); the web workbench mirrors the same primitive set. No UI defect introduced by this round is left open.
