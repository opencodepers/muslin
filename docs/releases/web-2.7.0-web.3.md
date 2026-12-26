# Muslin Web 2.7.0-web.3

**Trim fabric material picker and kind-specific trim controls.**
<https://opencodepers.github.io/muslin/> · tag `web-v2.7.0-web.3` · built on
`muslin-core` 2.4.0 (small `crates/muslin-web` change, wasm rebuilt).

## What changed

- **Trim material picker (`web/src/app.js`):** the Add trim and Edit selected
  trim forms have a **Material** picker with the 20 `muslin_core` fabric
  presets. `add_trim` and `set_trim` send `material`; the core validates and
  stores it in `Trim.material`. The trim list shows it, `.muslin` save and
  reload keep it, `status().pattern.trims` and the simulated trims report it,
  and glTF/GLB export uses it for the trim material. Template defaults stay:
  the ensemble's buttons are leather, its piping silk, its zipper denim.
- **Kind-specific trim controls:** the Add trim form shows the zipper open
  field only when Kind is zipper. The Edit selected trim form shows Buttonhole
  link and Fasten/Unfasten only for a button, Zipper open and Set zipper open
  only for a zipper, and common fields plus Material for piping. The buttonhole
  link, fasten/unfasten and set-zipper buttons moved into the edit block for
  the matching kind, so there are no controls that do nothing for that kind.
- **Starting zipper opening on add (`crates/muslin-web/src/lib.rs`):**
  `add_trim` accepts `openFraction` (0..=1, default 0), validated by
  `muslin_core::edit::add_trim`.
- **Trim JSON from the solver (`crates/muslin-web/src/lib.rs`):** the
  `tm_simulate` trim records now include `"material"`, so the page's
  `status().simTrims` shows the material of every simulated trim.

## Sizes

- Local release wasm: **1,744,053 bytes** (1,704 KB), SHA-256
  `a4493ed2a0c159798ddcde55a4d83368016da1590867958537c277b9a3db3f08`
  (2.7.0-web.2: 1,743,710 bytes; **+343 bytes**).
- Live Pages build: **1,743,477 bytes** (1,703 KB), SHA-256
  `e7c1d337e185d7cb396a01e6762ce456418c64c2a3ee73522023c52e64ede2a6` (CI
  Pages toolchain, same source; 576 bytes smaller than the local release
  build; 2.7.0-web.2 live was 1,743,198 bytes, +279 bytes).

## Limits

- The 2D and 3D views colour trims by kind (yellow button, cyan zipper, magenta
  piping), not by material. The material is stored, saved, reported and used in
  glTF/GLB trim materials; it is not painted in the web views.
- Trim material is a `muslin_core` fabric preset id only; custom fabric
  parameters are not editable in the browser.
- Still not in the browser: separately draggable trim/buttonhole handles,
  editing a line-target tack as a line, manual UV edits combined with
  decimation/remesh (the core refuses it), the wgpu studio renderer, textures,
  avatar import, animation, FBX and textured exports, validation reports,
  library management, AI workflows, MCP and CLI; no wasm threads.
- Not tested on a hardware GPU, Firefox, Safari, iOS or a physical phone.

## Browser check

`npm ci && npx playwright install chromium` in `web/`, then
`node web/scripts/build-web.mjs && node web/scripts/check-web.mjs` with the
wasm built by `cargo build --release --locked -p muslin-web --target
wasm32-unknown-unknown`. **147/147** checks pass in headless Chromium
(SwiftShader); **142/142** before this change. New checks:

- Add-trim form shows the zipper open control only for zipper (button false,
  zipper true, piping false) and the Material picker for every kind with 20
  options.
- `add_trim` adds a button with material `silk`; `set_trim` edits name, spacing
  42 mm, size 16 mm, offset 1.5 mm, start 4 mm and material `leather`;
  `.muslin` save and reload keep `material: leather` on that button and
  `material: nylon` on the added zipper.
- Edit form shows button controls only for a button (material silk, buttonhole,
  fasten, unfasten; no zipper open, no set-zipper), zipper controls only for a
  zipper (material nylon, open, set-zipper; no fasten, no buttonhole), and no
  button or zipper controls for piping (material cotton poplin).
- `add_trim` adds a zipper with material `nylon` and starting open fraction
  0.35; `set_zipper_open` sets 0.5 from the edit form field.
- GLB export of the reloaded ensemble lists materials `fabric_cotton_poplin,
  fabric_denim, trim_thread, fabric_leather, fabric_silk, fabric_nylon`.

Before/after on the same machine:

| Measurement | 2.7.0-web.2 | 2.7.0-web.3 |
| --- | --- | --- |
| Local release wasm | 1,743,710 B | 1,744,053 B (+343) |
| Ensemble pattern link (7 edits) | 415 chars | 436 chars |
| Pattern link payload / encoded | 641 B / 284 B | 668 B / 300 B |
| Full-settings run link | 512 chars | 535 chars |
| Run link payload / encoded | 772 B / 360 B | 799 B / 377 B |
| Plain fallback run link | 1,062 chars | 1,098 chars |
| Legacy `#run=v1` link | 932 chars | 968 chars |
| Browser checks | 142/142 | 147/147 |

The link growth comes from the trim edit now carrying `material` and
`openFraction`. All links stay far under the 8,000-character cap. Solver
results are unchanged: drape 60 steps / 196 particles / 312 triangles;
T-shirt 40 steps / 529 particles / 873 triangles; the Web Worker run matches
the main-thread counts.

## Verification on the live page

After deploy (commit `7f8f5fb`, tag `web-v2.7.0-web.3`), the live page
<https://opencodepers.github.io/muslin/> was opened in headless Chromium
(SwiftShader) at 1440 x 900 and 390 x 844:

- `build.json` and the header report `2.7.0-web.3 · 7f8f5fb`, `muslin-core`
  2.4.0, wasm 1,743,477 bytes (SHA-256
  `e7c1d337e185d7cb396a01e6762ce456418c64c2a3ee73522023c52e64ede2a6`).
- Opening drape: WebGL 2, 60 steps, 196 particles, 312 triangles (55 ms at
  1440 px, 52 ms at 390 px).
- Status dialog states the trim material picker of 20 core presets, the
  kind-specific controls, and the limit that the 2D/3D views colour trims by
  kind, not by material.
- Live edit on `ensemble`: Material picker has 20 options for every kind; the
  zipper open field is visible only for zipper; adding a button trim with
  material `wool` (`trim-1` on `shirt_front`) works; the edit form for that
  button shows Buttonhole and Fasten and no zipper controls; editing its
  material to `denim` works (`size 17 mm` kept).
- No sideways scroll: `scrollWidth` 1440 / 1440 and 390 / 390 (body the same),
  zero console errors at both widths.

Not tested live: a hardware GPU, Firefox, Safari, iOS or a physical phone.
