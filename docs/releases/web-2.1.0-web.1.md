# Muslin Web 2.1.0-web.1 — 2026-12-26

Tag: `web-v2.1.0` · Live app: <https://opencodepers.github.io/muslin/>

The first real browser build of Muslin. The desktop 2.1.0 application and crate
versions are unchanged; this release adds the new `muslin-web` crate and the
`web/` app, and ships them to GitHub Pages.

## What was built

- **`crates/muslin-web`** — `cdylib` for `wasm32-unknown-unknown` around the
  repository's own `muslin-core`: `templates::create_pattern`, `sim::simulate`
  (the real PBD particle cloth solver), OBJ, glTF, GLB, SVG preview, simulation
  JSON and pattern JSON. Plain C ABI (`tm_*`), no wasm-bindgen. Local release
  build (Rust 1.101.0): 1,086,334 bytes (1,061 KB), SHA-256
  `72dc6d38d128132c2e98d34556389e4860749df8ae84030ff19b881f87fb25f1`.
  `cargo test -p muslin-web` passes (1 host test covering the six templates, a
  real simulate run and every export through the ABI).
- **`web/`** — plain ES modules plus Primer CSS and real Octicons, dark, light
  and auto themes, custom scrollbars, one screen with a fixed rail:
  - Patterns: six built-in templates (drape, panel, T-shirt on avatar, layered
    outfit on avatar, three-layer stack, shirt and pleated skirt), rebuilt by
    the core; avatar placement turns on for the avatar templates.
  - Simulation: the real solver with 20 fabric presets, steps 10–300, spacing
    20–80 mm, substeps, iterations, wind and self-collision. The page times the
    whole `simulate` call and shows the real step count, simulated time,
    particle/triangle counts, wall time and ms per step.
  - Results panel: the core's `SimulationSummary` (constraints, sewing
    relations, area, mass, mean drop, ground contact, stretch error, stitch
    gap, max speed, kinetic energy).
  - Views: 3D Drape in WebGL 2 (two-sided fabric shading, orbit, zoom, reset,
    wireframe overlay; WebGL 1 fallback with `?gl=1`) and 2D Pattern on a
    Canvas 2D (outlines, internal lines, labels, bounds) from the pattern JSON.
  - Export: OBJ, glTF 2.0, GLB, SVG preview, simulation JSON, pattern JSON and
    PNG snapshots of either view.
  - Status line: solver version, pattern, steps and wall time, particle and
    triangle counts, renderer backend, limits. Status dialog: what works, what
    is missing against the desktop app, what is not tested.
- **CI and deployment** — new `web` job in `ci.yml` (builds the wasm, runs the
  browser check and uploads screenshots/report) and a new `pages.yml` workflow
  that builds and deploys `web/dist`.

## Verification

`node web/scripts/check-web.mjs` (headless Chromium, SwiftShader software GL,
1440×900 and 390×844, dark and light, plus `?gl=1`): **35/35 checks pass**,
zero console errors. Screenshots and `web/checks/report.json` are committed.

Numbers from this run:

- Opening drape (two panels, 196 particles, 312 triangles), 60 steps: 38 ms
  wall, 0.500 s simulated, stretch error max 0.0147, stitch gap max 0.00 mm,
  cloth area 0.300 m², fabric mass 0.045 kg.
- T-shirt on avatar (4 pieces, 482 particles, 785 triangles), 40 steps at
  45 mm spacing and 4 iterations: 24 ms wall, 0.333 s simulated, stretch error
  max 1.291, stitch gap max 1.66 mm, cloth area 0.767 m², fabric mass
  0.115 kg.
- A 10-step T-shirt run reports exactly 10 steps in the UI and in the exported
  simulation JSON (111,152 bytes).
- Exports: OBJ 68,502 bytes; glTF 45,931 bytes (1 mesh); GLB 35,064 bytes
  (glTF v2); SVG 114,389 bytes; pattern JSON 15,173 bytes; PNG view 1,022×639.
- Desktop 1440 dark/light and phone 390 dark/light: no sideways scroll, no
  clipped text; 2D pattern view draws in both themes.

## Limits stated in the app

- Six built-in templates, read-only: no pattern editing, darts/pleats/notch
  edits, UV seam/packing editor, grading, or undo/redo (nothing is edited).
- No wgpu studio renderer, textures or fabric paint, fabric swatches on the 3D
  view, avatar import or avatars beyond the parametric mannequin, animation,
  rigs or timeline playback.
- No FBX export, textured OBJ/glTF, animated morph targets, validation
  reports, library save/load, AI workflows, MCP server or CLI.
- Steps 10–300 and spacing 20–80 mm in the UI (core allows 1,000 steps and
  5 mm spacing); single-threaded WebAssembly; no persistent storage between
  page loads.
- Not tested on a hardware GPU, Firefox, Safari, iOS or a physical phone.
