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
  `tm_stats`, `tm_export`, `tm_result_json`, `tm_pattern_json`, `tm_uv`,
  `tm_attachments`, `tm_validation`, `tm_seam_preview`, `tm_collision_overlay`,
  `tm_fabrics`, `tm_fabric_preview`, `tm_avatar_options`, `tm_avatar_import`,
  `tm_avatar_clear`) and needs no wasm-bindgen. The local release build for
  2.7.0-web.12 is **2,162,072 bytes** (2,111 KB), SHA-256
  `3077b6a7a391673043e20e4a9882a5e240ab9f73163ac37faddeeaf79bd4b036`,
  core `2.7.0`. GitHub Pages rebuilds from `main` on merge; the **live Pages
  build** is reported by `build.json` on the site (deployed commit, wasm size
  and SHA-256), and earlier live numbers are kept in the release notes and
  measurement reports.
- **Worker:** `web/src/sim-worker.js` owns a second wasm instance and runs the
  cloth solver off the main thread; the page loads the returned result back
  through `tm_load_result` for exports.
- **Renderer:** `web/src/app.js` is plain ES modules. The 3D Drape view draws
  the final cloth positions from the solver as a two-sided shaded triangle mesh
  in WebGL 2 with an orbit camera and a wireframe overlay, with a WebGL 1
  fallback (`?gl=1`, or when WebGL 2 is missing). The cloth samples the
  core-baked fabric texture (`muslin_core::solid_fabric_texture`, 256 px) through
  UVs taken from the simulation's pattern positions at a 160 mm repeat, so all
  20 fabric presets and 4 paint patterns (plain, stripes, checks, denim_twill)
  show on the cloth; weave contrast is centred on the texture mean so light and
  dark presets both read. The 2D Pattern view draws the pattern pieces, internal
  lines, labels and bounds from the core's pattern JSON on a Canvas 2D.
- **App:** Adobe Spectrum 2 from one generated token layer
  (`web/vendor/spectrum2.css`, from `@adobe/spectrum-tokens` 15.9.1, see
  [docs/SPECTRUM2.md](../docs/SPECTRUM2.md)) and real Octicons, dark, light and
  auto themes, S2 components, custom scrollbars, the mockup layout (left icon
  rail, top toolbar, main card with view tabs, centre view, three preview
  cards, right inspector, three-group status bar).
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
  (`grading::grade_pattern`), resize/add/remove pleats (`resize_pleat`,
  `add_pleat`, `remove_pleat`), set dart intake, add/remove/rotate/move/transfer
  full darts (`set_dart_intake`, `add_dart`, `remove_dart`, `rotate_dart`,
  `move_dart`, `transfer_dart`), add/remove single/double/V notches
  (`markings::add_notch`/`remove_notch`), add/remove seam lines, set piece and
  per-edge seam allowances (`markings::set_piece_seam_allowance`,
  `set_edge_seam_allowance`), sew and unsew seam lines (`edit::sew_seams`,
  `remove_sewing`), rename/duplicate/remove pieces, and draw a blank rectangle
  piece (`edit::add_blank_piece`), add/remove trims (button, zipper, piping) on
  a seam or internal line (`add_trim`, `remove_trim`), choose the trim's
  material from the 20 core fabric presets, edit an existing trim's name, kind,
  attachment, material, spacing, size, offset, start and zipper opening
  (`set_trim`), with kind-specific controls (button: buttonhole link and
  Fasten/Unfasten; zipper: open fraction and Set zipper open, including a
  starting `openFraction` on `add_trim`; piping: common fields only), add/edit/remove buttonholes (`add_buttonhole`,
  `set_buttonhole`, `remove_buttonhole`), fasten/unfasten a button through a
  buttonhole and set a zipper's open fraction (`fasten_button`,
  `set_zipper_open`), add/edit/remove pin groups (seam or point, optional
  release step; `edit::add_pin`/`set_pin`/`remove_pin`) and tacks (point,
  line, or whole outline edge / seam line target, optional release step;
  `add_tack`/`set_tack`/`set_tack_edge_target`/`remove_tack`) — all
  through `muslin_core::edit` and `markings`, with undo/redo (8 steps kept). Each edit is validated by the
  core, clears the stale result and the next **Run simulation** drapes the
  edited pattern. Piece labels in the 2D Pattern view show the seam allowance.
- **Trims and buttonholes in the views:** the 2D pattern view draws every trim
  and buttonhole (red) from the core's own 2D trim meshes (`tm_attachments`);
  the 3D drape view draws the simulated trim and buttonhole meshes bound to
  the cloth at the final pose. Each trim is painted in the flat base colour of
  its chosen `muslin_core` fabric preset: the core sends the linear RGB in the
  trim records; the 2D view fills with its sRGB value and the 3D view uploads
  the linear value and lights it with the cloth shader. Texture, sheen,
  roughness and metallic are not drawn. Very light presets (chiffon, organza,
  tulle, linen, canvas, fleece, cotton poplin) can look near-white and organza
  and tulle are close. Buttonholes stay red; thread/teeth keep the accent. The
  material is stored in the pattern, saved in `.muslin`, reported in
  `status().pattern.trims` and `status().simTrims`, and its full PBR factors
  are used for the trim material in glTF/GLB export.
- **Pattern import:** the Pattern panel's **Import SVG or DXF pattern** file input reads an SVG or DXF pattern through wasm `tm_import_pattern` (core `import_pattern_str`), sets the imported pattern and reports pieces, holes, grain lines, notches, seam allowance rules and every ignored metadata item in the note under the input. Fixtures: `examples/patterns/metadata_sample.svg` and `.dxf`.
- **Project files:** **Save .muslin** downloads the current pattern document
  (including seam allowance rules and `Pattern::uv_edit`); **Open .muslin
  file** validates and loads one through `Pattern::from_json`. A saved edited
  pattern survives a page reload and drapes in the worker.
- **Share links (no backend):** the **Share** button and Share panel build
  two kinds of versioned link in the URL fragment, both with no backend:
  - **Pattern link** `#pattern=v1z.<data>` (deflate-raw + base64url) or
    `#pattern=v1p.<data>` (plain base64url when compression is not available
    or does not shrink the payload). The payload is JSON
    `{"v":1,"t":"<template id>","e":[<edit ops>]}`: template id plus edits
    accepted by `muslin-core`, not the mesh. Opening it rebuilds the pattern
    and does **not** start a drape (the canvas shows "Press Run simulation").
  - **Run link** `#run=v2z.<data>` or `#run=v2p.<data>` (same encodings,
    same 8,000-character cap). The payload is JSON
    `{"v":2,"t":"<template id>","e":[<edit ops>],"r":{"steps":<1..1000>,"fabric":"<preset id>","spacingMm":<20..80>,"substeps":<1..4>,"iterations":<1..12>,"windSpeedMS":<0..10>,"avatar":<true|false>,"selfCollision":<true|false>,"bodySize":"s|m|l","bodyPose":"a_pose|t_pose|arms_down|sitting","avatarMeasurements":<object|null>,"poseBlend":<object|null>,"importedAvatar":<object|null>}}`:
    the pattern plus every setting the page passes to the solver, including
    the body and avatar the run was made with. Opening a run link in a fresh
    page, or pasting one into the panel and pressing **Open link**, rebuilds
    the pattern, restores the solver settings, body size/pose and imported
    avatar in the controls, starts the drape automatically in the Web Worker
    and shows the result (steps, particles, triangles, wall time, the 3D drape
    and the readout). The same pattern, run settings and body/avatar give the
    same result as setting the controls by hand and pressing Run. A run link
    does not start the opening drape again. Older `#run=v1...` links
    (2.6.0-web.1: steps and fabric only) and `#run=v2...` links without body
    fields still open and run; the missing settings take defaults: spacing
    45 mm, 1 substep, 4 iterations, 0 m/s wind, avatar = the template default,
    self-collision off, body `m` `a_pose`, no custom measurements, pose blend
    or imported avatar. Desktop **Run link** links use
    `#run=v3p.<data>`: a full pattern plus the same run and body/avatar
    fields, under a 200,000-character cap; the browser opens them too.
  - **The mesh is computed, not carried:** neither link holds the simulated
    mesh or drape state; the receiving browser rebuilds the pattern and runs
    its own drape with the carried settings. Links are deterministic in the
    same browser (the same template, edits and run settings give the same
    link). Copy uses the clipboard with a select-and-copy fallback; pasting
    either kind and pressing **Open link** keeps the rest of the page state.
  **Cap:** the whole shared URL must be at or under **8,000 characters**; the
  panel shows both link lengths, payload bytes and the cap before any click.
  Over the cap, that link's Copy button is disabled and a warning gives the
  length, how far it is over and every measured contributor with its character
  cost (pattern edits and largest edit against no edits; each run setting
  against its cheapest tested value with the other settings held); the link is
  never truncated. Before a setting is changed, the Solver settings panel and
  the Run link section compare every allowed value of the control with the cap
  and warn by name and value if one setting alone would push the current edits
  over; if none can, they state the measured maximum any one setting adds and
  the headroom. Malformed,
  over-cap, unknown-template, invalid-run-settings and unsupported-version
  (`v2...` pattern / `v5...` run) links show a clear error and keep the
  current pattern. **What a legacy `#pattern=v1` / `#run=v2` link carries:**
  the template id, the edits and the solver settings (steps, fabric preset,
  mesh spacing, substeps, constraint iterations, wind speed, avatar placement,
  self-collision, body size, body pose, custom measurements, pose blend,
  imported avatar mesh). It still does not carry the simulated mesh/drape,
  manual UV edits or an opened `.muslin` pattern; press **Copy link** or
  **Copy run link** and the panel names those parts by name with counts.
- **Full link v4 (full pattern, manual UV edits and final drape):** the
  **Full link** and **Full run link** fields, and the Link / Run link fields
  when the pattern was opened from a `.muslin` file, build `#pattern=v4…` and
  `#run=v4…` links. `v4` carries the full pattern object (so the opened
  `.muslin` pattern and any manual UV edit saved in `Pattern::uv_edit` travel),
  the run settings for run links, and the final drape positions quantized to
  0.1 mm (little-endian int16 xyz in base64url, with the core summary). T-shirt
  checked run: 482 particles / 785 triangles, 4 UV islands with 1 manual seam;
  pattern link 6,195 / 8,000 chars, run link 6,330 / 8,000 chars. Opening a v4
  link restores the full pattern, the UV edit/layout and the same drape without
  running the solver; the wasm `tm_load_shared_drape` rebuilds the core mesh
  topology from the pattern and spacing, checks particle/triangle counts against
  the carried summary and validates a real `SimulationResult`. Over the 8,000
  character cap (e.g. a 12,000-character pattern name gives a 13,647-character
  link) it is refused with length, cap, measured contributors and a blocked
  copy, never truncated. **Still cannot travel in v4:** animation timeline
  frames, rig clips, resolved trim/buttonhole/tack overlays, undo/redo
  history, view, camera, theme and panel state.
- **UV editor:** after a simulation, **Build UV layout** runs
  `muslin_core::uv_edit::UvEditDocument` on the simulated mesh and draws the
  atlas. Click near a triangle edge to mark or unmark a manual UV seam; choose
  an island to move, rotate or scale; repack; undo/redo. Distortion stats and
  the overlap report come from the core. **Restore saved UV edit** reloads
  `Pattern::uv_edit` after opening a `.muslin` and re-simulating. OBJ, glTF
  and GLB exports use the manual UV layout automatically when `Pattern::uv_edit`
  is present and matches the simulated mesh: manual seam cuts (per-corner UVs),
  island transforms and undo state (textured export paths in core use the same
  layout). OBJ animation frames carry the same manual layout through
  `export_obj_frame_with_options` (each frame keeps its own positions). A
  manual UV edit is carried through decimation and remesh: the Export panel's
  mesh-density controls (decimate triangle target, uniform remesh, target
  edge mm) apply `muslin_core::decimate` to the split manual-UV mesh, keep
  every UV finite and in [0, 1], and show the core report (triangles and
  vertices before/after, method, UV stretch and UV area distortion).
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
- **Views:** 3D Drape (two-sided fabric shading with the core-baked fabric
  texture mapped through pattern-position UVs, orbit, zoom, reset, wireframe
  overlay), 2D Pattern (outlines, internal lines, labels, bounds), the avatar
  body mesh from the core mannequin or imported avatar, the timeline bar
  (Play/Pause, Previous/Next frame, Loop playback, 0.5x/1x/2x speed, scrub) and
  **Map pattern on avatar** (core `avatar_wrap_map` wrap placement preview with
  the same numbers and error wording as the desktop drape, without a solver run).
- **Export:** OBJ, glTF 2.0 and binary GLB of the last result, an SVG preview,
  the full simulation JSON (`SimulationResult`), the pattern JSON (`Pattern`)
  and PNG snapshots of either view.
- **Status:** a footer naming the solver version, pattern, steps, wall time,
  particle/triangle counts, renderer backend and limits, plus an in-app Status
  dialog listing what works, what is missing against the desktop app and what
  is not tested.

## What is missing against the desktop app

- **Still desktop-only in editing:** trim texture/sheen/roughness shading
  (only the flat fabric base colour is drawn), changing trim
  spacing/size/angle or buttonhole angle/length by dragging (they stay
  numeric fields), multi-select in the 3D view (3D item handles move one
  selected point, trim or buttonhole at a time in the pattern plane only;
  the selected piece has a 3D move ring and rotation knob), and library
  management.
- The wgpu studio renderer, fabric swatches on the 3D view, rig export/editing
  and trim texture/shading. The mannequin and imported avatar mesh are drawn
  in the 3D view from the core mesh; glTF/GLB animation clips play in the
  timeline, built-in Walk/Turn body motion moves the jointed mannequin the
  cloth collides with, and the core's 13-joint rig with walk/turn clips is
  reported. Timeline playback is in the browser: Play/Pause timeline,
  Previous/Next frame, Loop playback, 0.5x/1x/2x speed and a scrub slider over
  the core frames, using the frame spacing from the core frame times.
- Animated morph targets and validation reports, library save/load and the AI
  prompt/spec/sketch workflows. FBX export, textured OBJ/MTL/PNG, textured
  glTF/GLB with baked fabric and round-trip OBJ/FBX mesh import are now in the
  browser (see What works).
- **The MCP server and the CLI.**
- The UI caps steps at 300 and mesh spacing at 20 mm. The solver is
  single-threaded inside the worker, so a large run takes as long as the core
  takes while the page stays animated; the core allows up to 1,000 steps and
  5 mm spacing. Pattern and UV undo history and the last result are not saved
  in `.muslin`.
- **What the browser build does not do:** no trim texture, sheen or roughness
  (only the flat preset base colour is shown); trim and buttonhole handles drag only in
  the 2D view and only move a trim's start/offset or a buttonhole's centre
  (spacing, size, angle and length stay numeric; 3D item handles move a
  selected point, trim or buttonhole in the pattern plane only; on curved
  edges the released handle can sit slightly away from the rigid preview); no
  no server-side short links
  or link history, and v4 full links still omit animation timeline frames, rig
  clips, resolved trim/buttonhole/tack overlays and undo/redo history (legacy
  `#pattern=v1` / `#run=v2` links still omit the full pattern, manual UV edits
  and the final drape; the receiving browser computes the mesh for legacy run
  links; an imported avatar mesh is carried only when the whole link fits
  under the cap);   no studio renderer (the cloth uses its core-baked fabric
  texture on the 3D cloth; trim materials stay flat base colour); no rig export
  or rig editing in the browser (glTF clip playback, built-in Walk/Turn body
  motion with jointed mannequin collision, the core 13-joint rig with
  walk/turn clips, avatar import, 3D avatar mesh drawing, avatar mapping
  preview and timeline playback are in the browser); no validation reports,
  AI workflows, library UI, MCP server or CLI; no wasm threads.
  Textured exports bake the cloth mesh's fabric paint only (512 px default; the
  OBJ set downloads three files: OBJ, MTL and PNG); mesh density applies to the
  cloth mesh only.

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

### Preview builds (separate from stable Pages)

The stable channel is `.github/workflows/pages.yml` on `main`. Approved changes
use `.github/workflows/preview.yml`: add the `preview` label to a pull request
or start the workflow by hand with a `ref` input. It builds the same wasm and
`web/dist`, then runs:

```sh
PREVIEW_REF=<ref> PREVIEW_SHA=<sha> node web/scripts/build-preview.mjs
```

That writes `web/dist-preview/preview/` with its own small `index.html`
("PREVIEW BUILD — this is not the stable Muslin Web release."), `build-info.json`
and the app under `app/`, checks that `web/dist` hashes did not change, and the
workflow uploads the folder as artifact `muslin-preview-<run id>`. GitHub Pages
serves one deployment per repository and the stable channel owns it, so there is
no second Pages deployment and the preview never deploys to Pages. Download the
artifact and open `preview/index.html`; see [../docs/DEPLOYMENT.md](../docs/DEPLOYMENT.md).

The browser check needs Playwright's Chromium once:

```sh
cd web && npx playwright install chromium && cd ..
node web/scripts/check-web.mjs
```

`check-web.mjs` serves `web/dist` and drives headless Chromium with real
pointer, keyboard, select and download events at 1440×900 and 390×844 in dark
and light, plus the WebGL 1 fallback. It asserts the templates, the real solver
run (step count, particles, triangles, measured wall time, summary values),
all editor controls (including the trim material picker, kind-specific trim
controls, starts-open zipper add, edits to existing trims, buttonholes, pins
and tacks), undo/redo, an edited-pattern simulation, grading, the
worker-vs-main-thread measurement, `.muslin` save/reload/open/drape, the UV
editor and its save/restore round trip, manual-UV OBJ/glTF/GLB exports
compared with the UV document, 2D and 3D trim/buttonhole drawing from core
geometry, share links (pattern and v2 run links, fresh-page and pasted
rebuild, run-link auto-run with all eight solver settings restored, hand-set
versus link-result match, legacy v1 run link with defaults, plain fallback,
malformed/out-of-range/unsupported-version errors, over-cap refusal before
copy for both links with the contributor breakdown, the named not-carried list
at copy press, the single-setting cap warning before a change and the measured
no-risk statement, undo restoring the links), the 3D drape and 2D pattern
views, 3D rotation knob (40 deg asked, measured 40.000 deg, undo particles
bit-identical), piece operations (duplicate with new name, mirror, grade all
six sizes, one undo step each), flat vs draped OBJ/glTF export, 3D item
handles, multi-select of pins/tacks/pleats/seam allowances with
shift+click and rubber-band select, line/edge/seam-target tacks, manual UV
with decimation/remesh and its UV distortion report, FBX and textured
OBJ/MTL/PNG and glTF/GLB exports with round-trip import, every export,
layout and a zero console-error count: **228/228 checks
pass** (194/194 for 2.7.0-web.8; 180/180 on the item 5 branch; 173/173 for 2.7.0-web.6). Screenshots and `report.json` are in
[checks/](checks/report.json).

Numbers from the check run on this machine (headless Chromium, SwiftShader
software GL):

- Core `muslin-core` 2.5.0 in WebAssembly, local release 1,987,161 bytes
  (1,941 KB), SHA-256
  `40b3feceac8ff0cedc0bbcede45e15e9f1c9d152e6574ce54e6aa1b0b147ee3e`
  (round 6 local was 1,795,590 bytes; +191,571 bytes). WebGL 2 (WebGL 1 fallback
  passes too).
- Wheel of round 7 (all 34 new checks passed): 3D item handles — a trim handle
  drag changed trim offset 0 -> -30 mm in one edit (point unchanged); a point
  handle drag moved (950.8, 541.2) -> (980.8, 541.2) mm for a +30.00 mm ask
  (trim unchanged); undo restored each exactly and the stale text showed.
  Multi-select — shift+click picked a pin, tack, pleat and seam allowance;
  a rubber-band drag picked 11 items including `pleat:skirt-front-box-pleat`;
  a group move moved pin/tack/pleat by 41.73 mm (asked 41.73) in one edit,
  undo exact; Delete of 4 items removed the pin, tack, pleat and both seam
  allowance rules in one edit, undo restored. Tacks — a line-target tack
  added with [0,0] -> [100,50] was edited as a line to end [140,60] and stayed
  `kind: line`; it was converted to `{"kind":"edge","piece":"shirt_front","segment":"hem"}`
  and then to `seam: "hem"`; the 2D target line matched the core endpoints
  [[-510,0],[0,0]]. Manual UV + decimation — 312 -> 156 triangles at target
  156 with the manual UV marker, 118 `vt` all in [0,1], UV stretch mean 0.0082
  and area error mean 0.0035, seam kept; glTF 156 triangles with one in-range
  UV per vertex; uniform remesh at 20 mm gave 312 -> 327 triangles, method
  `uniform_remesh`, UV distortion finite. FBX `muslin-drape.fbx` 46,022 bytes
  starting `; FBX 7.4.0`, core import returns 312 triangles with UVs;
  textured OBJ set 26,854 / 202 / 196,947 bytes (PNG 256 x 256, `mtllib
  muslin.mtl`, `usemtl muslin_fabric_paint`, `# texture: stripes`, MTL
  `map_Kd`, re-imported with the same face count); textured glTF 282,224 bytes
  with an embedded PNG buffer; textured GLB 212,172 bytes with a PNG image
  bufferView and `baseColorTexture`.
- 3D rotation knob and piece operations (round 6): knob `#drag3d-rot` 30 px
  above the move ring; a 40 deg drag turned piece `front` about pivot
  (-150.00, 250.00) mm: start (-300.00, 0.00) -> (-104.21, -37.93) mm, turned
  40.000 deg, radius 291.5476 -> 291.5476 mm, one undo step, message names
  `transform_selection`; undo restored the 196 baseline particle positions bit
  for bit and the start point (-300.00, 0.00) mm. Duplicate made `front-2`
  "Front copy A" (2 -> 3 pieces, undo 1); mirror moved the start x -300 -> 0.00
  mm about the -150.00 mm centre (undo 1, undo exact); grade all made the
  XS-XXL nest (2 -> 12 pieces with `@xs` and `@xxl`, undo 1, undo restored 2
  pieces with matching ids). Flat OBJ `muslin-drape-flat.obj` 26,570 bytes, 196
  vertices, max |Z| 0.000000000 m, header `# mesh state: flat pattern`; draped
  OBJ `muslin-drape.obj` 26,839 bytes, max |Z| 0.5000 m, header draped; glTF
  `asset.extras.meshState` = `flat` / `draped` (19,467 / 19,586 bytes,
  `muslin-drape-flat.gltf` / `muslin-drape.gltf`).
- Trim colours (2.7.0-web.5): 2D attachment rgb = sRGB of the preset base
  colour: denim (121, 147, 175), leather (132, 111, 97), silk (221, 149, 162),
  nylon (111, 129, 144); canvas pixels within 24 of preset sRGB on the edited
  test pattern: leather 65, denim 441, nylon 855; old kind colours within 20:
  0, 0, 0. 3D simulated trim materials: denim, leather, silk, nylon (and
  leather, nylon on added trims) with linear preset colours. glTF and GLB
  `baseColorFactor`: leather [0.23, 0.16, 0.12, 1], nylon [0.16, 0.22, 0.28,
  1], silk [0.72, 0.30, 0.36, 1], denim [0.19, 0.29, 0.43, 1], `trim_thread`
  [0.86, 0.84, 0.76, 1]; `trim-1` body `fabric_leather`, `trim-2` body
  `fabric_nylon`.
- 2D drag handles (2.7.0-web.4): 11 handles (5 trims, 6 buttonholes).
  Buttonhole drag of 36, 24 px = 75.12, -50.08 mm at 0.4793 px/mm moved
  `buttonhole-1` from (31, 12) to (106.1, -38.1) mm (error 0.017, 0.022 mm),
  angle 25° and length 22 mm kept, one edit. Trim drag of 32, 14 px moved
  `trim-1` start 4.0 → 70.8 mm and offset 1.5 → -27.7 mm, spacing 42 mm and
  size 16 mm kept, handle moved 18.66 px, one edit. Undo and redo restore each
  as a single step.
- Opening drape (two panels, 196 particles, 312 triangles), 60 steps:
  50 ms wall, 0.500 s simulated, stretch error max 0.0147, stitch gap max
  0.00 mm, cloth area 0.300 m², fabric mass 0.045 kg.
- T-shirt on avatar (4 pieces, 482 particles, 785 triangles), 40 steps at
  45 mm spacing and 4 iterations: 41 ms wall, 0.333 s simulated, stretch error
  max 1.291, stitch gap max 1.66 mm, cloth area 0.767 m², fabric mass 0.115 kg.
- 2D drag handles (2.7.0-web.4): adding, editing and saving trims and
  buttonholes is unchanged; in the 2D view the page now also draws one ring
  handle per trim (mesh centre) and per buttonhole (`at`) and drags them with
  real pointer events in the check. Trim handle drag maps onto the attachment
  edge (start along the edge, offset from it, clamped start); buttonhole drag
  moves the centre. One edit and one undo step per drag; undo/redo restore.
- Trim material and kind-specific controls (2.7.0-web.3): the Add trim form
  shows the zipper open field only for Kind = zipper and the Material picker
  (20 presets) for every kind. A button added with material `silk` is edited to
  `leather` (name, spacing 42 mm, size 16 mm, offset 1.5 mm, start 4 mm), a
  zipper is added with material `nylon` and starting open fraction 0.35, then
  opened to 0.5 from the edit form; a piping trim keeps the default
  `cotton_poplin`. The edit form shows button controls only for a button
  (buttonhole, Fasten, Unfasten), zipper controls only for a zipper (open
  fraction, Set zipper open) and neither for piping. `.muslin` save and reload
  restore `material: leather` and `material: nylon`; the reloaded drape GLB
  export lists materials `fabric_cotton_poplin, fabric_denim, trim_thread,
  fabric_leather, fabric_silk, fabric_nylon`. Since 2.7.0-web.5 the 2D and 3D
  views paint trims in the preset base colour (see the trim colours bullet).
- Share links (2.7.0-web.2, lengths at 2.7.0-web.3): test pattern `ensemble`
  with 7 edits (rename, grade, add seam, add buttonhole, add trim, add pin, add
  tack). Pattern link: payload 668 bytes → 300 bytes deflate-raw + base64url,
  436 / 8,000 characters (was 641 / 284 / 415 at 2.7.0-web.2; `#pattern=v1z.…`); fresh-page open rebuilt the same pattern in 36.9 ms and
  does not auto-run (no result); pasted-link open rebuilt it in 15.9 ms with
  view and theme kept and no auto-run. Run link v2 with steps 40, fabric
  `denim`, spacing 35 mm, 2 substeps, 6 iterations, 3.5 m/s wind, avatar off
  and self-collision on: payload 799 bytes → 377 bytes deflate-raw + base64url,
  535 / 8,000 characters (was 772 / 360 / 512 at 2.7.0-web.2; `#run=v2z.…`); fresh-page open rebuilt the pattern
  in 56.7 ms, restored all eight settings in state and controls, and ran the
  drape in the Web Worker: 40 steps, 1,195 particles, 2,080 triangles in
  1,338 ms, result shown. Hand-set comparison: the same pattern with the same
  controls set by hand and Run simulation gave 40 steps, 1,195 particles,
  2,080 triangles in 834 ms (equal counts). Plain fallback (`#run=v2p.…`, no
  CompressionStream/DecompressionStream) opens and runs with all settings;
  plain link 1,098 characters (payload 799 bytes; was 1,062 / 772) and the
  browser builds the same plain link. Legacy `#run=v1p` link (steps 40, `denim` only) still opens
  and runs (legacy link 968 characters, was 932): 40 steps, 766 particles,
  1,284 triangles, with defaults spacing
  45 mm, 1 substep, 4 iterations, 0 m/s wind, avatar on (template default),
  self-collision off. Over-cap case: 12,000-character pseudo-random rename
  gives a 12,486-character pattern link (4,486 over) and a 12,615-character
  full-settings run link (4,615 over); both Copy buttons disabled with the
  length and cap shown, no truncation; undo restores the 436-character
  pattern link and the 535-character run link. Malformed, `v2` pattern /
  `v3` run versions, legacy invalid run settings, unknown fabric and six
  out-of-range or wrong-type v2 settings (spacing 99, substeps 9, iterations
  0, wind −1, avatar `"yes"`, self-collision `1`) are refused with the pattern
  kept.
- Named not-carried list and cap warning (2.7.0-web.2): on a fresh page with
  an `ensemble` rename, 10-step run, one island UV move, 2D view, moved
  camera and light theme, pressing **Copy run link** produced a 256-character
  link and the message `Not carried from the current document: simulated
  mesh/drape (10 steps, 686 particles, 1,140 triangles); manual UV edits
  (0 manual seams, 1 island transform); view state (2D Pattern view); camera
  state (yaw -0.34, pitch 0.57, distance 2.35); theme state (colour mode
  light); panel state (current panel: share).` The same link showed `No single
  setting alone can break the cap: the most any one setting adds is 4
  characters` (headroom 7,744). With a 7,683-character pseudo-random rename
  the link was 8,000 / 8,000 characters and the panel warned
  `steps = 20 alone pushes the run link to 8,002 characters, 2 over the
  8,000-character cap` before the setting was changed; setting steps to 20
  made the link 8,002 characters (2 over) and listed every contributor:
  pattern edits +7,796 (largest rename 7,683-character name +7,744), fabric
  preset `cotton_poplin` +11, mesh spacing 45 +6, substeps 1 +6, constraint
  iterations 4 +6, wind 0 +4, avatar on +4, self-collision off +4, steps 20
  +3. On a short link no single setting alone crosses the cap; a setting can
  only cross it when the edits already leave a headroom of a few characters
  (0 characters in the tuned case).
- Worker before/after, T-shirt graded M → L, 40 steps, 529 particles /
  873 triangles: main thread 17.7 ms with 0 animation frames (blocked); Web
  Worker 21.3 ms with 6 animation frames; identical result. The worker adds a
  few milliseconds of copy overhead on a small run; its gain is keeping the
  page live.
- Editor on shirt-and-skirt: pleat width 140 → 144 mm; dart intake
  24.0 → 18.5 mm; rotate 20° (mouth moves 78.77 mm); move (10, -5) mm; transfer
  (15, -10) mm; add/remove knife pleat 20 × 10 mm; add/remove sewing relation;
  seam allowance 12 mm piece / 8 mm edge; add/remove notch, seam line, outline
  point split (8 → 9 → 8 segments), piece rename/duplicate/remove; blank piece
  `pocket` (4 segments, 120 × 160 mm); buttonhole `buttonhole-1` on shirt_front
  at (-255, 189) mm (18 mm); button trim `trim-1` on shirt_front/hem fastened
  through `buttonhole-1` then unfastened (link kept); zipper trim `trim-2`
  opened to 0.5 at 20 mm spacing; piping trim on internal line `waist_dart_1`
  added and removed; pin `pin-1` on shirt_front/hem seam with release step 5;
  point pin `pin-2` at (-10, 20) mm added and removed; tack `tack-1`
  shirt_front → shirt_back at (15, -10) mm with release step 6. Then edited in
  place: trim `trim-1` name "Front button edited", spacing 42 mm, size 16 mm,
  offset 1.5 mm, start 4 mm; buttonhole `buttonhole-1` at (31, 12) mm, 22 mm,
  25°; pin `pin-1` point target (12, -8) mm, release 9; tack `tack-1` from
  (8, 6) mm to `shirt_back` (25, -12) mm, release 11; an extra buttonhole was
  added and removed. Saved `.muslin` 32,456 bytes and restored after reload
  with seam allowance rules, blank piece, edited trims, buttonhole, fastening
  state, pin and tack; loaded pattern drapes in 20 steps (719 particles,
  89 ms).
- 3D trim/buttonhole draw after that reloaded drape: 5 trim meshes and 6
  buttonhole meshes, 15 GL draws, 4,544 triangles; an overlay-only draw into
  the cleared 3D canvas covers 927 pixels (722 bright).
- 2D draw after that reloaded drape: 5 trims (120 / 416 / 320 / 1,456 / 84
  triangles) and 6 buttonholes (48 triangles each); the sampled pixel at each
  attachment centroid is opaque, and the zipper samples read cyan
  (54, 187, 236) and (55, 198, 251).
- OBJ animation frames with a manual UV edit (core test, 4-step panel, 3
  captured frames): frame 0 and the last frame carry the manual source
  comment, their face-corner UVs match the UV document and differ from the
  automatic layout, frame 0 uses its own positions, and decimation/remesh
  with a manual edit is refused.
- UV editor on that 719-vertex / 1,191-triangle mesh: 6 islands, 221 seam-cut
  edges, stretch error max 1.917, overlap-free; canvas click marks 1 manual
  seam; move/rotate/scale keep 1 transform and 4 undo steps; repack, undo and
  redo restore transforms; saved `.muslin` 33,903 bytes with `uv_edit`
  (1 manual seam, 1 transform, 4 undo snapshots); restored after reload,
  open and a 20-step run with the same 6 islands, 1 manual seam, 1 transform,
  stretch max 1.917 and overlap-free report.
- Manual UV exports on that restored mesh: OBJ 3,573 cloth face-corner UVs and
  glTF/GLB 3,573 triangle-corner UVs match the UV document (OBJ carries the
  manual-source comment); glTF 224,452 bytes, GLB 171,832 bytes. Core test
  `crates/muslin-core/tests/v23_uv_export.rs` proves they differ from the
  automatic layout.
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

- The UV editor needs a simulation result on the current mesh; pattern edits
  drop a stale UV edit. A manual UV edit is kept through decimation and remesh
  with UV distortion reported; the mesh density controls apply to the cloth
  mesh only. A line-target tack stays a line when edited, and an edge target
  follows its piece edge or seam. The trim material
  is stored, saved, reported, used in glTF/GLB trim materials and (base colour
  only, no texture or sheen) painted in the 2D and 3D views. Undo histories and
  results are in memory; `.muslin` files keep the pattern and its `uv_edit`
  document across reloads.
- Steps 10–300 and spacing 20–80 mm in the UI; single-threaded wasm solver in a
  Web Worker (no wasm threads).
- Not tested on a hardware GPU, Firefox, Safari, iOS or a physical phone.

## Files

- `index.html` — the single-screen workspace.
- `src/app.js` — Spectrum 2 workspace, panels, WebGL drape view, 2D pattern view,
  exports and the `window.__muslin` test hook.
- `src/wasm.js` — loader for `muslin_web.wasm` and the `tm_*` C ABI (including
  `tm_uv`).
- `crates/muslin-core/tests/v23_uv_export.rs` — core test that OBJ, glTF and
  GLB carry the manual UV edit.
- `src/sim-worker.js` — Web Worker that runs the cloth solver with its own wasm
  instance.
- `src/app.css` — layout, rail, status line and custom scrollbars.
- `src/icons.js`, `vendor/` — real Octicons, generated Spectrum 2 CSS and token fonts (no Primer file).
- `scripts/build-web.mjs`, `scripts/serve-web.mjs`, `scripts/check-web.mjs`.
- `checks/` — screenshots and `report.json` from the browser check.
