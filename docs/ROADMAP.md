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

## v0.2.0 - 2D pattern studio

First GUI release. The design-system source of truth will be Meridian; the current fallback tokens are in [BRAND.md](BRAND.md).

- [ ] Add a desktop app crate with `wgpu` for rendering and a native window; keep `muslin-core` headless.
- [ ] Load the actual Meridian `DESIGN.md`, reconcile it with the fallback tokens, and update brand docs and assets.
- [ ] 2D pattern canvas with pan, zoom, millimetre rulers, grid, and snapping.
- [ ] Draw and edit line and cubic Bezier outlines: add/move/delete points, control handles, close/open paths, insert and split segments.
- [ ] Create, rename, and delete pieces; select and move multiple pieces; layers/order.
- [ ] Seam-line tool: choose a contiguous chain of outline segments and name it.
- [ ] Internal line tools: guides, darts, grain lines; edit and delete them.
- [ ] Undo/redo, multi-select, copy/paste, delete, keyboard shortcuts.
- [ ] File menu: new from template, open/save `.muslin`, recent files, dirty-state prompt.
- [ ] Validation errors shown in the UI with the offending piece/segment highlighted.
- [ ] CLI/MCP parity for any pattern edit added in this release.
- [ ] Exit criteria: a user can draw a two-piece pattern with curved edges and seams in the GUI, save it, reopen it, and simulate it from the CLI without hand-editing JSON.

## v0.3.0 - Sewing and avatar

- [ ] Interactive seam mapping: pick two seam lines, preview pairing direction, toggle `reverse_b`, show length mismatch.
- [ ] Sewing order list and editable sewing-relation names.
- [ ] Tacks (point-to-point and point-to-edge) and pleats, stored in the pattern and enforced by the solver.
- [ ] Avatar mannequin: at least one neutral body, measurement presets, and basic pose controls.
- [ ] Collision against the avatar: body collider, body friction, and collision visualisation.
- [ ] Dressing flow: place sewn pieces around the avatar, pin/drag points, run/pause/reset simulation.
- [ ] Internal darts actually modify cloth shape when used as sewing/closure features.
- [ ] CLI/MCP tools to create and edit sewings, tacks, pleats, avatar presets, and poses.
- [ ] Exit criteria: build a sewn garment block in the UI, drape it on the avatar with seams holding and body collision active, and export the OBJ.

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

- [ ] `wgpu` 3D viewport with PBR materials, studio lighting, and shadow options.
- [ ] Camera orbit, pan, zoom, orthographic/perspective toggle, focus/reset.
- [ ] Fabric material previews with textures/normal maps where assets allow.
- [ ] Timeline playback: play, pause, scrub, frame-step, replay from cache/checkpoints.
- [ ] Simulation controls in the UI with progress feedback and cancellation.
- [ ] Selection and inspection overlays (piece, seam, pin, collision, wireframe).
- [ ] Measured viewport/simulation performance on named hardware; no unmeasured FPS claims.
- [ ] Exit criteria: edit and simulate in the app, watch playback in a PBR viewport, and save/reopen the project.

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
- [ ] Keep CI, release archives, docs, MCP schemas, and examples in sync with every release.
- [ ] Keep MCP/CLI tool descriptions, schemas, and docs generated from or checked against the code.
