# Muslin Web 2.7.0-web.8

**3D rotation knob, flat vs draped mesh export, mirror/duplicate/grade-all
piece operations, and four desktop window snapshots.**

Web tag: `web-v2.7.0-web.8`. Workspace version stays `2.4.0` (no desktop version bump; the desktop app
gained the same rotation knob, piece operations, mesh-state selector and
kittest window snapshots in the same turn).

## What changed

- **Wasm (`crates/muslin-web/src/lib.rs`, core `crates/muslin-core`):**
  - `tm_edit` accepts `duplicate_piece` (`piece`, `new_piece`, `new_name`),
    `mirror_piece` (`piece`) and `grade_set` (`base`, `sizes`, `spacing_mm`),
    each one core edit and one undo step (`edit::duplicate_piece`,
    `edit::mirror_piece`, `edit::grade_set`).
  - `tm_export` accepts `obj`, `gltf`, `glb`, `svg` with an optional
    `:draped` or `:flat` mesh state; default stays `draped`. `flat` writes
    the pattern rest positions with Z = 0 (seam-allowance offset outline and
    pleat/dart rest offsets included, captured frames cleared); `draped`
    writes the final simulated particle positions. OBJ header says
    `# mesh state: draped (...)` or `# mesh state: flat pattern (...)`;
    glTF/GLB record `asset.extras.meshState`.
- **Web 3D view (`web/src/app.js`, `web/src/app.css`):** a rotation knob
  (`#drag3d-rot`, `.tm-drag3d-rot`) sits 30 px above the selected piece's
  move ring. Dragging it maps the pointer through the inverse handle basis
  into pattern millimetres and turns the piece about its own pattern mean
  (outline bounding-box centre) as one `transform_selection` edit; release
  does not add a second edit, so undo is one step (8-step web undo stack),
  the result is flagged stale, and the message names the angle and pivot.
- **Web piece panel:** `#btn-mirror-piece` sends `mirror_piece`;
  `#btn-duplicate-piece` sends `duplicate_piece` with the name in
  `#edit-piece-name` when it changed (else `"{name} {n}"`); `#btn-grade-set`
  with `#grade-spacing` sends `grade_set` for XS-XXL.
- **Web export panel:** `#export-mesh-state` selector (draped default, flat);
  flat OBJ downloads as `muslin-drape-flat.obj`, glTF/GLB hold the state in
  `asset.extras.meshState` and the filename stays the base name.
- **Desktop (`crates/muslin-app`):** same rotation knob on the 3D move ring,
  Selected piece card `Duplicate` (new-name field) and `Mirror`, Grading panel
  `Grade all six sizes`, Export dialog Mesh state selector, and four
  `egui_kittest` window snapshots (`window_tests.rs`).
- **Window snapshots:** four `egui_kittest` snapshots (pattern list, 2D view,
  3D view with drape, properties panel) compare on Linux; Windows CI measured
  2,881 to 3,317 changed pixels against the Linux references and macOS/Windows
  skip with a printed line unless platform references are generated there.
- **Check:** 14 new assertions in `web/scripts/check-web.mjs`; total
  **194/194** pass. Workspace tests 281 -> 295 (0 failed).

## Numbers

- Local wasm: **1,795,590 bytes** (1,753 KB), SHA-256
  `ed80b988a436c99daf426f6c97f597cfc3a725546fa347128f06874a67a11420`
  (2.7.0-web.7 local was 1,767,597 bytes; +27,993 bytes).
- Live Pages build (CI toolchain, `build.json` at commit `dbc239f`, verified
  after merge): **1,795,014 bytes**, SHA-256
  `21b8c97ea7233d1b8aef047d977429d9d256d3db7caec1aa7dfd998ea64eb6d8`
  (+27,417 bytes vs the live 2.7.0-web.7 build; a separate figure from the
  local build). The follow-up docs/version commit sets `web/package.json` to
  2.7.0-web.8 and does not change Rust or the wasm; Pages rebuilds the same
  wasm with the new version label.
- Check run (local, headless Chromium, SwiftShader software GL, 1440x900 and
  390x844, dark and light, WebGL 1 fallback): 194/194 pass.
  - 3D rotation: knob drag asked 40 deg; pivot (-150.00, 250.00) mm; start
    (-300.00, 0.00) -> (-104.21, -37.93) mm; turned 40.000 deg; radius
    291.5476 -> 291.5476 mm; undo 1; re-simulated particles 196 and bit-identical
    to baseline after undo.
  - Duplicate: `front-2` name "Front copy A", pieces 2 -> 3, undo 1; undo
    removes it. Mirror: centre x -150.00 mm, start x -300.00 -> 0.00 mm,
    undo 1, undo exact. Grade all: 2 -> 12 pieces (`@xs` and `@xxl` present),
    undo 1, undo restores the 2 original ids.
  - Flat OBJ `muslin-drape-flat.obj` 26,570 bytes, 196 vertices, max |Z|
    0.000000000 m, flat header true; draped OBJ 26,839 bytes, max |Z| 0.5000 m.
    glTF flat 19,467 bytes / draped 19,586 bytes, `meshState` `flat` / `draped`.
- Honest limits: the 3D knob moves or rotates the whole selected piece only
  (no point or trim handle in 3D); no browser frame-rate measurement was made
  for the higher-resolution drape; hardware GPU, Firefox, Safari, iOS and
  physical phones are untested; desktop window snapshots ran with software
  wgpu on Linux only.
