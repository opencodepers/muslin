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
