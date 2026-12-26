# Muslin Web 2.1.0-web.2 — 2026-12-26

Tag: `web-v2.1.0-web.2` · Live app: <https://opencodepers.github.io/muslin/>

Patterns are editable in the browser: moves go through the repository's own
`muslin_core::edit` and `muslin_core::grading`, and the next simulation drapes
the changed pattern. Desktop crate versions and `muslin-core` are unchanged.

## What changed

- **`crates/muslin-web`** — new `tm_edit`, `tm_undo`, `tm_redo` exports.
  `tm_edit` accepts `set_point` (`edit::set_outline_point`), `grade`
  (`grading::grade_pattern`, M-based size table), `resize_pleat` and
  `set_dart_intake` (`edit::set_dart_intake`). `tm_simulate` simulates the
  current edited pattern; `resetPattern: true` or `tm_new` starts again from the
  template. Undo keeps 8 steps in memory and reports `undoDepth`/`redoDepth` in
  `tm_stats`. Local release build: 1,114,163 bytes (1,088 KB), SHA-256
  `5f1f6e6230f34772d84bb96503e17db597bf0885c83021c8430fa813902a3f50`.
  `cargo test -p muslin-web` passes.
- **`web/`** — new **Edit pattern** section in the Pattern panel: piece and
  outline-point selects, X/Y millimetre inputs, **Apply point**, **Undo** /
  **Redo** buttons with counts, and **Grade** from → to (XS–XXL). Clicking a
  point in the 2D Pattern view selects it and highlights it. An edit validates
  through the core, clears the stale result, and the next **Run simulation**
  drapes the edited pattern. Status line limits updated to name the editing
  scope.
- **Checks and docs** — `check-web.mjs` now runs 41 checks including point
  edits, undo/redo, an edited-pattern simulation and grading. Screenshots
  `desktop-edit-1440.png`, `desktop-edit-run-1440.png` and
  `desktop-graded-pattern-1440.png` added.

## Numbers from the check

- T-shirt on avatar, base cloth area 0.76696 m² (482 particles, 785
  triangles at 40 steps / 45 mm spacing).
- Move Front body point `bottom` (line start) from (0, 0) to (-40, -30) mm:
  cloth area 0.77979 m²; 20 steps: 490 particles, 799 triangles, 11 ms wall.
- Grade M → L: cloth area 0.86686 m²; 20 steps: 529 particles, 873 triangles,
  11 ms wall.
- 41/41 checks pass in headless Chromium (SwiftShader), zero console errors.

## Limits

- Editing covers outline-point moves and M-based grading. `tm_edit` also
  accepts `resize_pleat` and `set_dart_intake`, but the page has no controls
  for them yet. Adding/removing pieces, notches, seam allowance, sewing edits
  and the UV seam/packing editor are still desktop only.
- Edits and undo history live in memory only; reloading resets to the
  template. There is no `.muslin` open/save in the page (pattern JSON export
  only).
- Simulation still runs on the main thread in single-threaded WebAssembly; the
  UI caps steps at 300 and spacing at 20 mm.
- Hardware GPU, Firefox, Safari, iOS and physical phones are untested.
