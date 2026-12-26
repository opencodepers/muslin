# Muslin Web

The browser build of Muslin, live at <https://opencodepers.github.io/muslin/>.
No install, no account, no server: a static site that runs the repository's own
`muslin-core` as WebAssembly — pattern templates, the real particle cloth
solver and the exporters — and draws the drape and the pattern with WebGL and
Canvas 2D.

## What it is

- **Solver:** `crates/muslin-web` is a small `cdylib` for
  `wasm32-unknown-unknown` around `muslin-core`
  (`templates::create_pattern`, `edit`, `grading`, `sim::simulate`, OBJ,
  glTF, GLB, SVG preview, simulation JSON and pattern JSON). It exposes a plain
  C ABI (`tm_templates`, `tm_new`, `tm_edit`, `tm_undo`, `tm_redo`,
  `tm_simulate`, `tm_stats`, `tm_export`, `tm_result_json`,
  `tm_pattern_json`) and needs no wasm-bindgen. The local release build is
  1,114,163 bytes (1,088 KB); the live Pages build is LIVE_MUSLIN_BYTES bytes.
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
- **Pattern editing:** move any outline point by clicking it in the 2D Pattern
  view or picking it from the list and typing millimetre coordinates
  (`muslin_core::edit::set_outline_point`), grade the pattern from a base size
  to a target size XS–XXL with the core's M-based size table
  (`muslin_core::grading::grade_pattern`), and undo/redo (8 steps). Each edit
  is validated by the core, clears the stale result and the next **Run
  simulation** drapes the edited pattern. The ABI (`tm_edit`) also accepts
  `resize_pleat` and `set_dart_intake`; the page has no controls for those yet.
- **Simulation:** the real particle cloth solver (`sim::simulate`, PBD
  constraints, stitch constraints, ground plane, optional avatar mannequin
  collision, wind, self-collision) with a choice of 20 fabric presets and
  controls for steps (10–300), mesh spacing (20–80 mm), substeps, constraint
  iterations, wind speed and self-collision. The browser times the whole
  `simulate` call and shows the real step count, simulated time, particle and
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

- **Pattern editing beyond outline points and grading:** adding or removing
  pieces, darts, pleats, notches, seam allowance, sewing edits, and the UV seam
  and packing editor. The built-in templates are the only starting point; the
  page has no `.muslin` open/save and edits live in memory only.
- The wgpu studio renderer, textures and fabric paint, fabric swatches on the
  3D view, avatars beyond the parametric mannequin, OBJ/glTF avatar import,
  animation clips, rigs, body motion and timeline playback.
- FBX export, textured OBJ/MTL/PNG export, textured glTF/GLB with baked fabric,
  animated morph targets, validation reports, library save/load and the AI
  prompt/spec/sketch workflows.
- Opening `.muslin` project files (the pattern JSON exports, but there is no
  open/import here), the MCP server and the CLI.
- The UI caps steps at 300 and mesh spacing at 20 mm so a run stays
  interactive in single-threaded WebAssembly; the core allows up to 1,000 steps
  and 5 mm spacing.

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
outline-point edits, undo/redo, an edited-pattern simulation, grading, the
3D drape and 2D pattern views, every export, layout and a zero console-error
count: **41/41 checks pass**. Screenshots and `report.json` are in
[checks/](checks/report.json).

Numbers from the check run on this machine (headless Chromium, SwiftShader
software GL):

- Core `muslin-core` 2.1.0 in WebAssembly, local release 1,114,163 bytes / live
  Pages LIVE_MUSLIN_BYTES bytes; WebGL 2 (WebGL 1 fallback passes too).
- Opening drape (two panels, 196 particles, 312 triangles), 60 steps:
  38 ms wall, 0.500 s simulated, stretch error max 0.0147, stitch gap max
  0.00 mm, cloth area 0.300 m², fabric mass 0.045 kg.
- T-shirt on avatar (4 pieces, 482 particles, 785 triangles), 40 steps at
  45 mm spacing and 4 iterations: 24 ms wall, 0.333 s simulated, stretch error
  max 1.291, stitch gap max 1.66 mm, cloth area 0.767 m², fabric mass 0.115 kg.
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

- Six built-in templates as the starting point; outline-point moves and M-based
  grading with an 8-step undo. No piece/dart/pleat/notch/seam/UV editing, no
  avatar import or animation, and no `.muslin` open/save in the browser.
- Steps 10–300 and spacing 20–80 mm in the UI; single-threaded WebAssembly.
- No persistent storage between page loads.
- Not tested on a hardware GPU, Firefox, Safari, iOS or a physical phone.

## Files

- `index.html` — the single-screen workspace.
- `src/app.js` — Primer workspace, panels, WebGL drape view, 2D pattern view,
  exports and the `window.__muslin` test hook.
- `src/wasm.js` — loader for `muslin_web.wasm` and the `tm_*` C ABI.
- `src/app.css` — layout, rail, status line and custom scrollbars.
- `src/icons.js`, `vendor/` — real Octicons, Primer CSS, Primer primitives and
  Noto fonts (MIT).
- `scripts/build-web.mjs`, `scripts/serve-web.mjs`, `scripts/check-web.mjs`.
- `checks/` — screenshots and `report.json` from the browser check.
