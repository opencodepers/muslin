# Muslin Web 2.7.0-web.2

**Named not-carried list at copy, per-contributor cap breakdown, and a
single-setting cap warning.** <https://opencodepers.github.io/muslin/>
· tag `web-v2.7.0-web.2` · built on `muslin-core` 2.4.0 (wasm unchanged from
2.7.0-web.1; this release changes the web JS and CSS only).

## What changed

- **Copy press names what the link leaves out (`web/src/app.js`):** pressing
  **Copy run link** (or **Copy link**) builds the list from the current
  document and shows it in the panel and in the copy message, by name:
  - `simulated mesh/drape` with the last run's step, particle and triangle
    counts;
  - `manual UV edits` with the manual seam and island transform counts (from
    the UV edit or `Pattern::uv_edit`);
  - `redo history` with the count of undone edits;
  - `opened .muslin file pattern` (a link rebuilds from a template and edits);
  - `view state` (2D or 3D view, wireframe), `camera state` (yaw, pitch,
    distance), `theme state` (colour mode) and `panel state` (current panel).

  Items with nothing to leave out are omitted; if nothing applies, the panel
  says so. The list stays visible in the panel while the Share panel is open
  and each Copy press refreshes it and writes it into the copy message.
  Example (fresh page, `ensemble`, rename, 10-step run, one island UV move,
  2D view, moved camera, light theme; 256-character run link):

  ```
  Not carried from the current document: simulated mesh/drape (10 steps, 686 particles, 1,140 triangles); manual UV edits (0 manual seams, 1 island transform); view state (2D Pattern view); camera state (yaw -0.34, pitch 0.57, distance 2.35); theme state (colour mode light); panel state (current panel: share).
  ```

- **Over-cap warnings list every contributor and its measured cost
  (`web/src/share.js`):** `analyzeRunLink` and `analyzePatternLink` build real
  links for each tested value; nothing is estimated. The warning gives the
  link length, how far over 8,000 characters it is, the pattern-edit total
  (against no edits) with the largest edit named, and each run setting's link
  length minus its cheapest tested value with the other settings held. The
  setting costs are measured over the page's allowed control values (steps
  10..300, spacing 20..80, substeps 1..4, iterations 1..12, wind 0..10 in
  0.5 steps, avatar and self-collision on/off, the 20 fabric presets).
  Example after a 7,683-character pseudo-random rename and `steps = 20`:

  ```
  Run link is 8,002 characters, 2 over the 8,000-character cap. Contributors: pattern edits (2 edits: 2 × rename_piece; largest: rename_piece (7,683-character name) +7744 chars) adds 7,796 chars; fabric preset = cotton_poplin adds 11 chars; mesh spacing = 45 adds 6 chars; substeps = 1 adds 6 chars; constraint iterations = 4 adds 6 chars; wind speed = 0 adds 4 chars; avatar placement = on adds 4 chars; self-collision = off adds 4 chars; steps = 20 adds 3 chars. Setting costs are measured against that setting's cheapest tested value with the other settings as they are; the edit cost is measured against no edits. Copy is blocked; shorten the top contributor or save a .muslin file instead.
  ```

  On the earlier 12,000-character pseudo-random rename the pattern link is
  12,486 characters (4,486 over) and the full-settings run link is 12,615
  characters (4,615 over); the warning names the rename as the largest
  contributor for both.

- **Single-setting cap warning before the setting is changed:** the Solver
  settings panel (`#sim-cap-warning`) and the Run link section
  (`#share-run-single-warning`) compare every allowed value of each control
  with the cap using the current pattern edits and the other settings as they
  are. If one setting value alone pushes the link over, the panel says so by
  name, value, resulting length and how far over, before the user sets it:

  ```
  Warning: with the current pattern edits and the other settings as they are, steps = 20 alone pushes the run link to 8,002 characters, 2 over the 8,000-character cap. The link fits now at 8,000 / 8,000 characters; shorten the pattern edits before raising that setting.
  ```

  If no single setting can break the cap, the panel states that plainly with
  the measured maximum any one setting adds and the current headroom:

  ```
  Cap check: run link is 256 / 8,000 characters (headroom 7,744). No single setting alone can break the cap: the most any one setting adds is 4 characters (measured over the page's allowed values); the pattern edits decide the length.
  ```

- **Honest finding:** on a short link no single setting comes close to the
  cap (all eight settings together add only a few characters). A single
  setting can cross the cap only when the pattern edits already leave a
  headroom of a few characters (0 characters in the tuned case above); the
  edits decide the length. The panel says this instead of implying that a
  setting alone is a risk on an ordinary link.
- **Kept:** the whole-URL cap is 8,000 characters; the plain fallback
  `#run=v2p`, pattern links `#pattern=v1z`/`v1p` and legacy `#run=v1` links
  are unchanged and still work; no link format changed.

The page prints its own wall time, ms per step and fps for the viewer's
machine; no general frame-rate claim is made.

## Sizes

- Local release wasm: **1,743,710 bytes** (1,703 KB), SHA-256
  `73e1a7c876900a7c15b10e0682af2c173405ca534c46a97f3d936812feac1e9a`
  (unchanged: no Rust changed in this release).
- Live Pages build: **1,743,198 bytes** (1,702 KB), SHA-256
  `0baa53f315568046d97d44b551ec8ae782f046f306d03c446356503e97f19fd7` (CI
  Pages toolchain; the web-only change rebuilds the same wasm as
  2.5.0-web.1, 2.6.0-web.1 and 2.7.0-web.1).

## Limits

- The mesh is computed, not carried: a run link carries the pattern and the
  solver settings; the receiving browser rebuilds the pattern and runs its
  own drape. Neither link carries the simulated mesh/drape state, manual UV
  edits, redo history or the last result.
- A run link cannot rebuild a pattern opened from a `.muslin` file; save and
  send the file instead.
- View, camera, theme and panel state are not in a link.
- The cap is 8,000 characters for the whole shared URL; a longer link is
  refused before copy and never truncated.
- Manual UV edits are refused with decimation or remesh (core rule).

## Browser check

`npm ci && npx playwright install chromium` in `web/`, then
`node web/scripts/build-web.mjs && node web/scripts/check-web.mjs` with the
wasm built by `cargo build --release -p muslin-web --target
wasm32-unknown-unknown` and `CARGO_TARGET_DIR` pointing to the shared target
directory. **142/142** checks pass in headless Chromium (SwiftShader); the
new checks are in `web/checks/report.json` under `numbers.share`.

- Copy press names the six present parts for a 256-character link (text
  above); `notCarriedAtCopy.items` lists them in order.
- Short link: 256 / 8,000 characters, headroom 7,744, max single-setting add
  4 characters, no single-setting breaker.
- Tuned rename: 7,683-character pseudo-random name, link 8,000 / 8,000
  characters; `steps = 20` gives 8,002 characters (2 over) and the warning
  appears in the Solver settings panel and the Run link section before the
  control is changed. After setting steps to 20 with the real control, the
  link is 8,002 characters (2 over) and the over-cap warning lists every
  contributor (numbers above; steps 20 contributes 3 characters).
- Earlier over-cap checks: 12,486-character pattern link (4,486 over) and
  12,615-character run link (4,615 over), Copy disabled before copy, with the
  contributor breakdown; undo restores the 415-character pattern link and the
  512-character run link.
- Existing checks still pass: full-settings run link 512 / 8,000 characters
  (auto-run 40 steps / 1,195 particles / 2,080 triangles; hand-set equal),
  plain `#run=v2p` 1,062 characters, legacy `#run=v1p` 932 characters with
  defaults, malformed/out-of-range/unsupported-version errors, pattern link
  415 characters.
