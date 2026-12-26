# Muslin Web 2.1.0-web.3

Release date: 2026-12-26. Tag: `web-v2.1.0-web.3`.
Live: <https://opencodepers.github.io/muslin/>

The desktop crates and `muslin-core` are unchanged. This release finishes the
browser pattern editor on top of the core's existing `edit` and `markings`
modules, adds `.muslin` open/save, and moves the cloth solver to a Web Worker.

## Added

- **WebAssembly ABI (`crates/muslin-web`)**
  - `tm_edit` accepts, beyond `set_point` / `grade` / `resize_pleat` /
    `set_dart_intake`: `add_piece` (duplicate with a new id), `remove_piece`,
    `rename_piece`, `add_point` (split a segment), `remove_point`, `add_dart`,
    `remove_dart`, `add_notch`, `remove_notch`, `add_seam` (a seam line) and
    `remove_seam`.
  - `tm_load_pattern` opens a `.muslin` document with `Pattern::from_json`
    (validated), resets undo/redo and returns the canonical pattern JSON.
  - `tm_load_result` loads a `SimulationResult` computed in the worker back
    into the page's wasm instance so the existing exporters use it.
  - Smallest honest core API: no new core functions were needed; the ABI calls
    `edit::upsert_piece`, `edit::remove_piece`, `edit::rename_piece`,
    `edit::add_point`, `edit::remove_point`, `edit::add_dart`,
    `edit::remove_dart`, `edit::add_seam`, `edit::remove_seam`,
    `edit::resize_pleat`, `edit::set_dart_intake`,
    `markings::add_notch`, `markings::remove_notch`, `Pattern::from_json` and
    `SimulationResult::from_json`.
  - Local release wasm: 1,547,454 bytes, SHA-256
    `a7cacb1bba6390442bb65c482635416eafb47b1bca044a681aecea81623875ac`.

- **Editor UI**
  - **Pleat:** pick a pleat, set width and depth, **Resize pleat**
    (`resize_pleat`).
  - **Dart:** list full darts with their intake, set intake (`set_dart_intake`),
    add a dart at the piece centre (`add_dart`), remove the selected dart.
  - **Notch:** add single / double / V notches at a segment and `t`
    (`markings::add_notch`), remove the selected notch.
  - **Seam line:** add a seam line on the selected outline segment, remove the
    selected seam line.
  - **Outline point:** split a segment at `t` (de Casteljau `add_point`) and
    remove the point at a segment end (`remove_point`).
  - **Piece:** rename, duplicate to `<id>-2`, remove.
  - Every accepted edit is validated by the core, clears the stale result and
    adds one undo step (8 steps are kept; older ones roll off).

- **Project files (.muslin)**
  - **Save .muslin** downloads the current edited pattern document (the core's
    `Pattern` JSON) as `<name>.muslin`.
  - **Open .muslin file** reads a file through `Pattern::from_json` and
    validation, resets the edit history and makes it the current pattern.
  - Checked round-trip: save the edited shirt-and-skirt pattern (5 pieces),
    reload the page, open the file, and the pleat width (144 mm), dart intake
    (18.5 mm), double notch, renamed piece "Front edited" are back; a 20-step
    run then drapes the loaded pattern in the worker.

- **Web Worker solver**
  - `web/src/sim-worker.js` owns a second wasm instance. The page sends the
    pattern JSON and settings, the worker runs `Pattern::from_json` +
    `sim::simulate`, and returns the result data plus `SimulationResult` JSON;
    the page loads that result into its own engine (`tm_load_result`) so
    exports keep working. If workers are unavailable the page falls back to
    the main thread and says so in the message.

- **Browser check:** 59/59 checks. New checks cover the worker before/after
  measurement, every editor control (pleat resize, dart add/remove/intake,
  notch add/remove, seam line add/remove, point split/remove, piece
  rename/duplicate/remove), the `.muslin` save/reload/open round-trip and a
  worker run of the loaded file. New screenshots:
  `desktop-editor-1440.png`, `desktop-editor-reloaded-1440.png`.

## Measured in the check

Same template (T-shirt on avatar, graded M → L), 40 steps, 45 mm spacing,
4 iterations, same 529 particles / 873 triangles:

| Path | Wall time | Animation frames during the run |
| --- | --- | --- |
| Main thread (`simulateDirect`) | 17.9 ms | 0 (page blocked) |
| Web Worker (UI **Run simulation**) | 21.3 ms | 7 |

The worker adds about 3 ms of copy/worker overhead on a run this small; it
does not make the solver faster. Its gain is that the page keeps animating
and accepting input; the result is identical.

Editor check numbers (shirt-and-skirt template): pleat
`skirt-front-box-pleat` width 140 → 144 mm; dart `waist_dart_1` intake
24.0 → 18.5 mm; notch `notch-1` added as V on `shirt_front/hem` t = 0.4 and
removed, then a double notch at t = 0.6 kept; seam line `seam-1` added on
`shirt_front/hem` and removed; `shirt_front` outline segments 8 → 9 → 8;
piece renamed and duplicate `shirt_front-2` added and removed. Saved
`.muslin`: 29,684 bytes.

## Limits

- Seam allowance and sewing relation editing, pleat add/remove, dart
  rotate/transfer/move, a blank new piece drawn from scratch, and the UV
  editor are still desktop-only.
- The worker runs the same single-threaded wasm solver; there are no wasm
  threads. The undo stack and the last result are not saved in `.muslin`.
- Checked only in headless Chromium with SwiftShader (software GL), 1440 and
  390 px, dark and light, plus the WebGL 1 fallback. No hardware GPU, Firefox,
  Safari, iOS or physical phone result.
