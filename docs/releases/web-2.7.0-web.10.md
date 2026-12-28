# Muslin Web 2.7.0-web.10 (desktop 2.5.0)

**Spectrum 2 design rebuild of the web app and the desktop app, layout from the
25tonsna mockup, visual design audit, component gallery and enforcing checks.**

Web tag: `web-v2.7.0-web.10`. Workspace version `2.5.0` (desktop app and core
label bumped from 2.4.0 in the same change; no core API change, the wasm only
reports the new core version string).

## What changed

- **Token foundation (committed earlier as `2885b20`):**
  - `design/spectrum-tokens/` pins `@adobe/spectrum-tokens` **15.9.1**
    (Apache-2.0, 91 JSON files, `LICENSE`, `PIN.json`).
  - `design/gen-spectrum2.mjs` reads 2,724 tokens (707 colour-set, 980
    scale-set, 1,037 base) and writes one CSS file and one Rust module:
    `web/vendor/spectrum2.css` (6,212 lines, 6,167 custom properties, 2,793
    distinct names) and `crates/muslin-app/src/spectrum_tokens.rs` (275,055
    bytes; dark 705, light 705, base_color 104, desktop 980, mobile 980,
    base_number 678, text 14, motion 7). Motion values come from
    `@react-spectrum/s2` 1.9.0 (`--spectrum-motion-*` / `spectrum_tokens::motion`).
  - Fonts: `adobe-clean` first in the stack, then bundled **Source Sans 3**
    6.0.1 and **Inter** 6.0.1 (SIL OFL 1.1, with their OFL files). Adobe Clean
    is not copied. On a machine without Adobe Clean, Source Sans 3 draws the
    text.
  - Old Primer vendor CSS files deleted.
- **Web (`web/index.html`, `web/src/app.css`, `web/src/app.js`):**
  - Shell rebuilt from the mockup: full-height narrow left icon rail, top
    toolbar with segmented theme control and build field, main column card
    (header row + 3D / 2D view tabs, pill chip rows, big centre view with a
    small view chip top-left, transport row, three equal preview cards for
    Pattern / UV atlas / Texture), right inspector with collapsible sections,
    thin three-group status bar; breakpoints at 1180 / 900 / 480 px.
  - Every control rebuilt with S2 component classes and S2 tokens: Button,
    ActionButton, Slider, NumberField, TextField, Picker, Tabs,
    SegmentedControl, Switch, Checkbox, Section / Disclosure, Badge, Link,
    Card, Tooltip hint (native `title`), thin scrollbar, focus ring (2 px + 2 px
    gap). Canvas and preview colours are read from the tokens at runtime; no
    colour, font size or spacing literal remains in `app.css`, `index.html` or
    `app.js`.
  - `Preview cards` paint the pattern outline, a UV atlas placeholder and the
    fabric weave; 2D title moved bottom-left so it does not overlap the view
    chip; unchecked checkboxes show no tick; section titles wrap on a phone;
    status bar shows a one-line limits summary (full text in `title` and in
    the Status dialog); 3D handles are hidden while there is no result.
  - `web/scripts/check-spectrum.mjs` added (static checker) and the CI web job
    runs it before the browser check.
  - `web/scripts/check-web.mjs`: runtime S2 scan (every visible control on the
    desktop page, Export panel and phone page carries a `spectrum-…` class;
    body font stack and background token, focus ring tokens), plus three new
    assertions; total **232/232** pass. Layout-sensitive tests (orbit drag
    start point, trim probe sampling, clearing the selection before the dart
    pick) were updated for the new layout.
- **Desktop (`crates/muslin-app`):**
  - `spectrum.rs` replaces `primer.rs`; `opencodepers-ui` removed from
    `Cargo.toml` and `Cargo.lock`; JetBrains Mono removed; bundled Source Sans
    3 and Inter (OFL) added.
  - Widgets rebuilt to S2 (Button, ActionButton, Slider, Checkbox, Switch,
    Segmented, Tabs, TextField, Section, Badge / chips, focus ring).
  - Layout follows the mockup (rail, toolbar, main card with header tabs,
    chips, centre view with view chip, three preview cards, right inspector
    with collapsible section rows, three-group status bar).
  - New `--ui-demo spectrum-gallery`; snapshots regenerated.
  - `cargo fmt --check` clean; `cargo clippy --workspace --all-targets --locked
    -- -D warnings` clean; `cargo test -p muslin-app --locked` 29 passed.
- **Docs and proof:**
  - `docs/SPECTRUM2.md`: token package and version, generator, what the
    generated layers hold, the full control-to-component table, the honest
    list of S2 components Muslin does not use, desktop notes, gallery, checks,
    still-open list.
  - `docs/DESIGN_AUDIT.md`: mockup-layout mapping table, web findings and
    fixes (14), desktop findings and fixes (5), checks added, still-open list.
  - `docs/spectrum2-gallery.html` + `docs/measurements/gallery-dark.png`,
    `gallery-light.png` (web components left, desktop gallery right),
    `gallery-desktop-dark.png`, `gallery-desktop-light.png`.
  - `docs/measurements/`: before and after images for web 1440 and 390 px
    dark and light, desktop 1440 dark and light, desktop 3D dark, AI Studio
    light, plus `after-web-empty-dark.png`, `after-web-dialog-dark.png`,
    `after-web-focus-dark.png`.

## Numbers

- Local wasm: **1,987,161 bytes** (1,941 KB), SHA-256
  `40b3feceac8ff0cedc0bbcede45e15e9f1c9d152e6574ce54e6aa1b0b147ee3e`
  (same size as 2.7.0-web.9; the version string `2.5.0` has the same length as
  `2.4.0`; the core has no API change in this turn).
- Live Pages build for 2.7.0-web.10 (CI toolchain, `build.json` at commit
  `17fd6d3`, verified after merge): **1,986,585 bytes**, SHA-256
  `21dc7802fc60947d5409ef766b8ccf660fe2adf20c230a304424638d72cb04a5`
  (same size as the live 2.7.0-web.9 build; a separate figure from the local
  build). `build.json` reports version `2.7.0-web.10` and core `2.5.0`. The
  follow-up docs/version commit sets `web/package.json` to 2.7.0-web.10 and
  does not change Rust or the wasm; Pages rebuilds the same wasm with the new
  version label.
- Token package: `@adobe/spectrum-tokens` 15.9.1; 2,724 tokens read; 6,167 CSS
  custom properties; Rust token module 275,055 bytes.
- Web check (local, headless Chromium, SwiftShader software GL, 1440x900 and
  390x844, dark and light, WebGL 1 fallback): **232/232** pass.
- Desktop: fmt clean, clippy clean, 29 tests pass.

## Honest limits

- Web range slider fill is a fixed gradient (does not track the value); the
  desktop slider fill follows the value.
- No floating S2 tooltip component on either client (web: `title` + viewport
  hint chip; desktop: egui hover text in S2 tooltip style).
- Web dialogs use the S2 dialog shape but have no modal focus trap.
- Old showcase images in `README.md` (v1.x – v2.1.0) keep the Primer look of
  those releases.
- Hardware GPU, Firefox, Safari, iOS and physical phones remain untested.
