# Muslin roadmap

Goal: a free, MIT-licensed alternative to Marvelous Designer and CLO 3D, built in Rust with wgpu and native on Linux, macOS, and Windows. The first target is a solid 60% clone of Marvelous Designer's core loop; after that, push toward full parity.

`[x]` means shipped and documented. `[ ]` means planned and not built yet. Future items have no promised dates. The scope of v0.1.0 is defined in [SPEC.md](SPEC.md); choices made without Cudic are recorded in [DECISIONS.md](DECISIONS.md).

## v0.1.0 - Foundation (shipped 2026-12-17)

- [x] Public MIT repository `opencodepers/muslin`, Cargo workspace, version 0.1.0.
- [x] `muslin-core`: pattern data model with pieces, closed line/cubic Bezier outlines, seam lines, internal lines (guide/dart/grainline), sewing relations with reversal, pin groups, strict validation, `.muslin` JSON schema v1.
- [x] Built-in templates: `drape` (two panels sewn along a centre seam, pinned along both top edges) and `panel` (one panel pinned along its top edge).
- [x] Cloth meshing: adaptive Bezier flattening, resampled boundaries, interior lattice, constrained Delaunay triangulation, unique stretch edges, opposite-vertex bend pairs, zero-rest stitch pairs from sewing.
- [x] Cloth solver: deterministic PBD with stretch, bend, stitch, gravity, drag, pins, ground collision, and ground friction. No GPU required.
- [x] Export: Wavefront OBJ (metres, Y up, smooth normals, groups per piece) and a headless software SVG preview.
- [x] CLI `muslin`: `new`, `open`, `simulate`, `export`, `render`, `batch`, `mcp`.
- [x] Built-in MCP server over stdio: 10 tools, protocol negotiation, staleness tracking, tests, and [MCP guide](MCP.md).
- [x] Tests: core unit tests, MCP protocol tests, CLI integration tests including a real stdio MCP subprocess, determinism tests.
- [x] Documentation: README, [SPEC](SPEC.md), [CLI](CLI.md), [MCP](MCP.md), [ROADMAP](ROADMAP.md), [CHANGELOG](CHANGELOG.md), [DECISIONS](DECISIONS.md), [BRAND](BRAND.md), [PERFORMANCE](PERFORMANCE.md), [CONTRIBUTING](../CONTRIBUTING.md), [examples](../examples/README.md).
- [x] Meridian brand fallback: dark studio palette, cloth-on-rail mark, wordmark, social card, clear usage rules. No GUI yet; no fake screenshots.
- [x] CI: formatting and clippy on Ubuntu; tests and CLI smoke tests on Ubuntu, macOS, and Windows.
- [x] Release automation: native Linux, macOS, and Windows archives, per-archive `.sha256` files, and a combined `SHA256SUMS.txt` attached to the GitHub Release.
- [x] Version tag `v0.1.0` and published GitHub Release with built archives and checksums.
- [x] Honest measured performance log from one named machine ([PERFORMANCE](PERFORMANCE.md)).

## v0.2.0 - Desktop app, avatar, and T-shirt (shipped 2026-12-17)

First desktop release. Meridian v1.1 is reconciled in [BRAND.md](BRAND.md) and `crates/muslin-app/src/theme.rs`.

- [x] Add a desktop app crate (`muslin-app`, binary `muslin-editor`) with `eframe`/`egui` 0.31 and `wgpu` 24; keep `muslin-core` headless. Add `muslin-render` for the shared wgpu viewport renderer.
- [x] Reconcile the actual Meridian v1.1 `DESIGN.md` with the app tokens, mark, typography, and Lucide-only icon rule; update brand docs.
- [x] 2D pattern canvas with pan and zoom, grid, piece selection, point selection and dragging, and a zoom readout. (Millimetre rulers and snapping are not implemented.)
- [x] Draw and edit line and cubic Bezier outlines: add/move/remove points, control handles for the selected segment, convert segments between line and cubic.
- [x] Create and rename pieces (rectangle panel tool and inspector); piece deletion is not implemented.
- [x] Seam-line tool: toggle seam lines on outline segments; add named seam lines via CLI/MCP.
- [x] Internal line tools: guides, darts, grain lines; draw, edit, and remove via UI/CLI/MCP.
- [x] Undo/redo in the app; keyboard shortcuts for undo/redo.
- [x] File menu: new from template, open/save `.muslin`; dirty-state prompt is not implemented.
- [ ] Validation errors shown in the UI with the offending piece/segment highlighted.
- [x] CLI/MCP parity for the main pattern edits added in this release (`add-piece`, `rename-piece`, `set-point`, `add-point`, `remove-point`, `set-segment`, `add-seam`, `add-internal-line`, `add-sewing`; MCP `edit_piece` also has remove actions). CLI remove-seam/remove-internal-line/piece deletion and batch avatar/render3d remain open.
- [x] Exit criteria: a user can open/edit a pattern with curved edges and seams in the app, save it, reopen it, and simulate it from the CLI without hand-editing JSON. (Verified through the headless UI path and CLI tests; live window interaction still needs manual QA.)
- [x] 3D viewport with wgpu: simple avatar mannequin, cloth garment solved live in a worker thread, orbit camera, PBR-ish fabric shading, studio floor/grid.
- [x] Sewing: map seam lines between pieces, add sewing relations in the app, and show the sewing list. The built-in T-shirt has four pieces and ten sewing relations.
- [x] Working example: T-shirt sewn and simulated on the avatar in the app; `examples/tshirt.muslin` for the CLI.
- [x] Timeline playback: play/pause, frame step, scrub, and frame/time readout.
- [x] Headless 3D viewport rendering to PNG (`muslin render-3d`, MCP `render_viewport`) and headless app screenshots (`muslin-editor --screenshot`), working on software Vulkan (lavapipe).
- [x] Real showcase screenshots and renders in `assets/showcase/`, used in the README.
- [x] Tests for new CLI commands, avatar simulation, `edit_piece`, `render_viewport`, and the T-shirt workflow.
- [x] CI installs Mesa lavapipe on Ubuntu and runs headless render/screenshot smoke tests; release workflow builds and packages both binaries.
- [x] Version tag `v0.2.0` and published GitHub Release with Linux, macOS, and Windows archives plus SHA-256 checksums.
- [x] Measured v0.2.0 performance log naming the machine ([PERFORMANCE](PERFORMANCE.md)).

## v0.3.0 - Sewing depth and avatar

- [x] Interactive seam mapping: pick two seam lines, preview pairing direction, toggle `reverse_b`, show the sewing list. (Length-mismatch hints are not implemented.)
- [x] Sewing order list and editable sewing-relation names (add/remove relations in the app; names editable via CLI/MCP).
- [ ] Tacks (point-to-point and point-to-edge) and pleats, stored in the pattern and enforced by the solver.
- [x] Avatar mannequin: one neutral body with body collision and collision inflation. (Measurement presets and pose controls are not implemented.)
- [x] Collision against the avatar: primitive body collider and body friction. (Collision visualisation is not implemented.)
- [x] Dressing flow: wrap sewn pieces around the avatar, run/pause/cancel simulation, and play back frames.
- [ ] Internal darts actually modify cloth shape when used as sewing/closure features.
- [x] CLI/MCP tools to create and edit sewings and run avatar simulation. (Avatar presets and poses are not implemented.)
- [x] Exit criteria: build a sewn garment block in the UI, drape it on the avatar with seams holding and body collision active, and export the OBJ. (T-shirt example; window interaction verified through the headless UI path.)

## v0.4.0 - Fabric and solver depth

- [ ] Self-collision and piece-to-piece collision so cloth does not pass through itself or layer through itself.
- [ ] Layering controls and layer order.
- [ ] Separate stretch, shear, and bend behavior with fabric anisotropy.
- [ ] Fabric presets for silk, denim, leather, and knit, with measured parameter notes; no numbers without measurements.
- [ ] Friction between cloth layers and between cloth and body, with tuning controls.
- [ ] Wind, pressure, gravity controls, and timeline controls for those forces.
- [ ] Solver hardening: stability tests, regression scenes, and a benchmark log on named hardware.
- [ ] Optional XPBD or improved integration evaluated against the current PBD solver, with raw comparisons.
- [ ] Exit criteria: a side-by-side regression scene pack passes determinism/stability checks, and fabric presets produce clearly different behavior.

## v0.5.0 - 3D studio

- [x] `wgpu` 3D viewport with PBR-ish fabric shading, studio lighting, and floor/grid.
- [x] Camera orbit and zoom in the app; CLI/MCP camera yaw/pitch/distance/target/FOV controls. (Orthographic toggle and focus/reset are not implemented.)
- [ ] Fabric material previews with textures/normal maps where assets allow.
- [x] Timeline playback: play, pause, scrub, frame-step, and replay from captured frames.
- [x] Simulation controls in the UI with progress feedback and cancellation.
- [ ] Selection and inspection overlays (piece, seam, pin, collision, wireframe).
- [x] Measured viewport/simulation performance on named hardware; no unmeasured FPS claims.
- [x] Exit criteria: edit and simulate in the app, watch playback in a shaded 3D viewport, and save/reopen the project. (Window interaction verified through the headless UI path.)

## v0.6.0 - Retopology, UVs, and export

- [ ] Quad-friendly retopology or remeshing for simulation output while keeping seam structure.
- [ ] UV unwrap and UV layout; seam/edge-aware where practical.
- [ ] Export OBJ with UVs/normals/groups; add FBX and glTF export.
- [ ] Import support where feasible (at least OBJ) and format documentation.
- [ ] CLI/MCP export tools for the new formats and UV/retopo options.
- [ ] Exit criteria: produce a game/DCC-usable mesh with UVs from a draped pattern and load it in a third-party tool.

## v0.7.0 - AI workflow

- [ ] Text prompt to validated pattern pieces (using the core schema and validation).
- [ ] Sketch to pattern pieces with user review before sewing.
- [ ] Automatic sewing plan proposal, simulation preview, critique, and iteration.
- [ ] End-to-end flow: sketch or prompt -> pattern -> sewn avatar-fit garment -> simulated -> retopologised -> exported.
- [ ] MCP tools for the AI workflow, so external agents can do the same loop.
- [ ] Document cost, data handling, and an offline/no-AI path. No AI feature may bypass pattern validation.
- [ ] Exit criteria: a documented, tested example from prompt/sketch to exported mesh, with honest quality notes.

## v1.0.0 - Target: solid 60% of Marvelous Designer's core loop

"60%" will be judged against a written task matrix, not a feature count. The matrix must include, at minimum:

- [ ] 2D pattern drafting: draw/edit pieces with Bezier curves, internal lines, darts, seam lines; save and reuse patterns.
- [ ] Sewing: map seams, handle direction and length mismatch, tacks, pleats, sewing order.
- [ ] Avatar: choose body measurements, pose, and fit garments on the body.
- [ ] Cloth: believable stretch, bend, shear, friction, self-collision, layering, fabric presets, gravity/wind/pressure.
- [ ] 3D studio: PBR viewport, materials, lighting, camera, timeline playback.
- [ ] Output: retopology, UVs, OBJ/FBX/glTF export.
- [ ] Automation: headless CLI and MCP coverage of the core loop.
- [ ] Published gap list comparing the shipped workflow with Marvelous Designer at the same date; every unchecked gap named honestly.
- [ ] A user who knows Marvelous Designer can complete the core pattern-to-garment loop in Muslin without editing JSON.

## Beyond 60% - Toward parity

- [ ] Advanced garment construction and block libraries.
- [ ] Trim, buttons, zippers, piping, and hardware.
- [ ] Rigging, animation caching, and garment animation export.
- [ ] Collaboration, cloud, and plugin surfaces.
- [ ] Industry interchange and pipeline integrations.
- [ ] Performance work guided by measured profiles on named machines.

## Cross-cutting work

- [ ] Benchmark harness for repeatable solver and mesher measurements with machine metadata.
- [ ] Memory-use measurements alongside timing measurements.
- [ ] Signed/notarised macOS builds and installer polish for Linux/Windows.
- [x] Keep CI, release archives, docs, MCP schemas, and examples in sync with every release.
- [x] Keep MCP/CLI tool descriptions, schemas, and docs generated from or checked against the code.
