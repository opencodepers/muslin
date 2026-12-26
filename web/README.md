# Muslin Web

The browser build of Muslin, live at <https://opencodepers.github.io/muslin/>.
No install, no account, no server: a static site that runs the repository's own
`muslin-core` as WebAssembly — pattern templates, the real particle cloth
solver and the exporters — and draws the drape and the pattern with WebGL and
Canvas 2D.

## What it is

- **Solver:** `crates/muslin-web` is a small `cdylib` for
  `wasm32-unknown-unknown` around `muslin-core`
  (`templates::create_pattern`, `edit`, `markings`, `grading`, `sim::simulate`,
  `Pattern::from_json`, OBJ, glTF, GLB, SVG preview, simulation JSON and
  pattern JSON). It exposes a plain C ABI (`tm_templates`, `tm_new`, `tm_edit`,
  `tm_undo`, `tm_redo`, `tm_load_pattern`, `tm_load_result`, `tm_simulate`,
  `tm_stats`, `tm_export`, `tm_result_json`, `tm_pattern_json`) and needs no
  wasm-bindgen. The local release build is 1,547,454 bytes (1,511 KB); the
  live Pages build is 1,113,779 bytes.
- **Worker:** `web/src/sim-worker.js` owns a second wasm instance and runs the
  cloth solver off the main thread; the page loads the returned result back
  through `tm_load_result` for exports.
- **Renderer:** `web/src/app.js` is plain ES modules. The 3D Drape view draws
  the final cloth positions from the solver as a two-sided shaded triangle mesh
  in WebGL 2 with an orbit camera and a wireframe overlay, with a WebGL 1
  fallback (`?gl=1`, or when WebGL 2 is missing). The 2D Pattern view draws the
  pattern pieces, internal lines, labels and bounds from the core's pattern
  JSON on a Canvas 2D.
- **App:** Primer CSS and real Octicons in `web/vendor/`, dark, light and auto
  themes, custom scrollbars, one screen with a fixed rail and a status line.
  `window.__muslin` is the test hook the browser check uses.
- **Templates:** drape, panel, T-shirt on avatar, layered outfit on avatar,
  three-layer stack, and shirt with pleated skirt — all from
  `muslin_core::templates::create_pattern`.

## What works

- **Patterns:** the six built-in templates with their pieces, sewing
  relations, pins, pleats, trims, notches and seam allowances. Changing the
  template rebuilds the pattern through the core; avatar placement turns on
  automatically for the T-shirt, layered outfit and ensemble templates.
- **Pattern editing:** move, add (split a segment) or remove outline points
  (`set_outline_point`, `add_point`, `remove_point`), grade XS–XXL
  (`grading::grade_pattern`), resize pleats width/depth (`resize_pleat`), set
  dart intake (`set_dart_intake`), add/remove full darts, add/remove
  single/double/V notches (`markings::add_notch`/`remove_notch`), add/remove
  seam lines, and rename/duplicate/remove pieces — all through
  `muslin_core::edit` and `markings`, with undo/redo (8 steps kept). Each edit
  is validated by the core, clears the stale result and the next **Run
  simulation** drapes the edited pattern.
- **Project files:** **Save .muslin** downloads the current pattern document;
  **Open .muslin file** validates and loads one through `Pattern::from_json`.
  A saved edited pattern survives a page reload and drapes in the worker.
- **Simulation:** the real particle cloth solver (`sim::simulate`, PBD
  constraints, stitch constraints, ground plane, optional avatar mannequin
  collision, wind, self-collision) with a choice of 20 fabric presets and
  controls for steps (10–300), mesh spacing (20–80 mm), substeps, constraint
  iterations, wind speed and self-collision. The solver runs in a Web Worker
  and returns the same result as the main-thread path. The browser times the
  whole call and shows the real step count, simulated time, particle and
  triangle counts, wall time and ms per step the core returns.
- **Results:** the core's `SimulationSummary`: pinned particles, stretch, bend
  and stitch constraint counts, sewing relations, cloth area, fabric mass, mean
  drop, ground contact particles, stretch error max/mean, stitch gap max/mean,
  max speed and kinetic energy.
- **Views:** 3D Drape (two-sided fabric shading, orbit, zoom, reset, wireframe
  overlay) and 2D Pattern (outlines, internal lines, labels, bounds).
- **Export:** OBJ, glTF 2.0 and binary GLB of the last result, an SVG preview,
  the full simulation JSON (`SimulationResult`), the pattern JSON (`Pattern`)
  and PNG snapshots of either view.
- **Status:** a footer naming the solver version, pattern, steps, wall time,
  particle/triangle counts, renderer backend and limits, plus an in-app Status
  dialog listing what works, what is missing against the desktop app and what
  is not tested.

## What is missing against the desktop app

- **Still desktop-only in editing:** seam allowance and sewing relation
  editing, pleat add/remove, dart rotate/transfer/move, a blank new piece drawn
  from scratch, library management, and the UV seam and packing editor.
- The wgpu studio renderer, textures and fabric paint, fabric swatches on the
  3D view, avatars beyond the parametric mannequin, OBJ/glTF avatar import,
  animation clips, rigs, body motion and timeline playback.
- FBX export, textured OBJ/MTL/PNG export, textured glTF/GLB with baked fabric,
  animated morph targets, validation reports, library save/load and the AI
  prompt/spec/sketch workflows.
- The MCP server and the CLI.
- The UI caps steps at 300 and mesh spacing at 20 mm. The solver is
  single-threaded inside the worker, so a large run takes as long as the core
  takes while the page stays animated; the core allows up to 1,000 steps and
  5 mm spacing. Undo history and the last result are not saved in `.muslin`.

## Build, serve and check

Requirements: Rust 1.100+ with the `wasm32-unknown-unknown` target, Node 20+.

```sh
rustup target add wasm32-unknown-unknown
cargo build --release -p muslin-web --target wasm32-unknown-unknown
cd web
npm ci
cd ..
node web/scripts/build-web.mjs     # writes web/dist (wasm, src, vendor, build.json)
node web/scripts/serve-web.mjs     # http://127.0.0.1:4175/
```

If `CARGO_TARGET_DIR` is set, `build-web.mjs` looks for
`$CARGO_TARGET_DIR/wasm32-unknown-unknown/release/muslin_web.wasm`; set
`MUSLIN_WASM` to point at another file.

The browser check needs Playwright's Chromium once:

```sh
cd web && npx playwright install chromium && cd ..
node web/scripts/check-web.mjs
```

`check-web.mjs` serves `web/dist` and drives headless Chromium with real
pointer, keyboard, select and download events at 1440×900 and 390×844 in dark
and light, plus the WebGL 1 fallback. It asserts the templates, the real solver
run (step count, particles, triangles, measured wall time, summary values),
all editor controls, undo/redo, an edited-pattern simulation, grading, the
worker-vs-main-thread measurement, `.muslin` save/reload/open, the 3D drape
and 2D pattern views, every export, layout and a zero console-error count:
**59/59 checks pass**. Screenshots and `report.json` are in
[checks/](checks/report.json).

Numbers from the check run on this machine (headless Chromium, SwiftShader
software GL):

- Core `muslin-core` 2.1.0 in WebAssembly, local release 1,547,454 bytes / live
  Pages 1,113,779 bytes; WebGL 2 (WebGL 1 fallback passes too).
- Opening drape (two panels, 196 particles, 312 triangles), 60 steps:
  42 ms wall, 0.500 s simulated, stretch error max 0.0147, stitch gap max
  0.00 mm, cloth area 0.300 m², fabric mass 0.045 kg.
- T-shirt on avatar (4 pieces, 482 particles, 785 triangles), 40 steps at
  45 mm spacing and 4 iterations: 28 ms wall, 0.333 s simulated, stretch error
  max 1.291, stitch gap max 1.66 mm, cloth area 0.767 m², fabric mass 0.115 kg.
- Worker before/after, T-shirt graded M → L, 40 steps, 529 particles /
  873 triangles: main thread 17.9 ms with 0 animation frames (blocked); Web
  Worker 21.3 ms with 7 animation frames; identical result.
- Editor on shirt-and-skirt: pleat width 140 → 144 mm; dart intake
  24.0 → 18.5 mm; add/remove notch, seam line, outline point split (8 → 9 → 8
  segments), piece rename/duplicate/remove; saved `.muslin` 29,684 bytes and
  restored after reload; loaded pattern drapes in 20 steps (686 particles).
- A 10-step T-shirt run reports exactly 10 steps in the UI and in the exported
  simulation JSON.
- Pattern editing on the T-shirt (base area 0.76696 m²): Front body point
  `bottom` moved from (0, 0) to (-40, -30) mm gives 0.77979 m²; grading M → L
  gives 0.86686 m² (529 particles, 873 triangles, 11 ms for 20 steps).
- Exports: OBJ 68,502 bytes; glTF 45,931 bytes (1 mesh); GLB 35,064 bytes
  (glTF v2); SVG 114,389 bytes; simulation JSON 111,152 bytes; pattern JSON
  15,173 bytes.

Not tested: a hardware GPU, Firefox, Safari, iOS or a physical phone.

## Limits stated in the app

- Seam allowance/sewing editing, pleat add/remove, dart rotate/transfer, a
  blank new piece and the UV editor are not in the browser. Undo (8 steps) and
  results are in memory; `.muslin` files keep the pattern across reloads.
- Steps 10–300 and spacing 20–80 mm in the UI; single-threaded wasm solver in a
  Web Worker (no wasm threads).
- Not tested on a hardware GPU, Firefox, Safari, iOS or a physical phone.

## Files

- `index.html` — the single-screen workspace.
- `src/app.js` — Primer workspace, panels, WebGL drape view, 2D pattern view,
  exports and the `window.__muslin` test hook.
- `src/wasm.js` — loader for `muslin_web.wasm` and the `tm_*` C ABI.
- `src/sim-worker.js` — Web Worker that runs the cloth solver with its own wasm
  instance.
- `src/app.css` — layout, rail, status line and custom scrollbars.
- `src/icons.js`, `vendor/` — real Octicons, Primer CSS, Primer primitives and
  Noto fonts (MIT).
- `scripts/build-web.mjs`, `scripts/serve-web.mjs`, `scripts/check-web.mjs`.
- `checks/` — screenshots and `report.json` from the browser check.
