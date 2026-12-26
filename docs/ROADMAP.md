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

## v0.3.0 - Cloth solver depth, exports, and editor controls (shipped 2026-12-17)

Merged the planned sewing/avatar and fabric/solver work into one release: layered physics, real exports, CLI/MCP parity, and headless-verified UI controls.

- [x] Spatial-hash self-collision with layer-priority separation and tangential cloth-to-cloth friction.
- [x] Layer order on pieces; collar (3) above jacket (2) above pleated skirt (1) above shirt (0) in the layered template.
- [x] Separate stretch, shear, bend, and crease behavior; shear edges from grainline; pleat/dart/guide fold constraints; internal lines and darts drive the solver.
- [x] Eight fabric presets with `docs/FABRIC.md` marking every value as reference or tuned by eye; no lab-measured claims.
- [x] Wind (constant and sinusoidal gust with 3D direction) and pressure (inflate/deflate with piece selection).
- [x] Tacks (point-to-point and point-to-line between pieces) and pleats (fold line, width, depth), stored in the pattern and enforced by the solver.
- [x] Avatar S/M/L size presets with height/chest/waist/hip readout and A-pose, T-pose, arms down, sitting poses.
- [x] glTF 2.0 and GLB with UVs, per-piece colors, and baked morph-target animation; OBJ per frame; JSON animation cache `muslin-animation-cache` v1.
- [x] Retopology (triangle pairing into quads where possible, leftover triangles) and shelf-packed per-piece UV layout; limits documented.
- [x] CLI: `remove-piece`, `remove-seam`, `remove-internal-line`, `set-layer`, `add-tack`, `remove-tack`, `add-pleat`, `remove-pleat`, all simulate physics/export flags, all export formats.
- [x] Batch: `avatar`, all solver options, export outputs, `render3d`, and `export ... format=...`.
- [x] MCP: 13 tools with `export_mesh`; extended `run_simulation` and `edit_piece`; `layered` template.
- [x] Editor: fabric, wind/gust/azimuth, pressure, layer gap, layers, tacks, pleats, body size/pose and measurements, layered template button, add tack/pleat modals; headless flags for physics.
- [x] Layered showcase scene (`examples/layered.muslin`) rendered through the real renderer into `assets/showcase/`; T-shirt scene kept working and re-rendered.
- [x] New unit, CLI, and MCP tests for every new solver feature and export format; existing suite kept green.
- [x] Version tag `v0.3.0`, GitHub Release with Linux x86_64, macOS arm64, Windows x86_64 archives, source archive, `.sha256` files, combined checksums, and notes listing sizes/hashes.
- [x] Measured v0.3.0 release-profile performance log with machine named ([PERFORMANCE](PERFORMANCE.md)).
- [ ] Interactive seam mapping with length-mismatch hints (the UI still lacks length-mismatch hints).
- [ ] Collision visualisation overlays.

## v0.4.0 - AI design workflow (shipped 2026-12-17)

Pulled forward from the old v0.7.0 slot as Cudic's headline feature. It is an offline, deterministic design assistant: a rule-based prompt grammar plus parametric block templates, a sketch contour tracer, a seam-matching proposal, and a measured fit/retry loop. It is not a neural model and uses no network or API keys. Remaining roadmap sections were renumbered (see [DECISIONS.md](DECISIONS.md#d-34-v040-pulls-the-ai-workflow-forward-and-renumbers-the-roadmap)).

- [x] Text prompt to validated pattern pieces (using the core schema and validation). Rule-based grammar with synonyms for T-shirt, shirt, dress (A-line/fitted), skirt (straight/A-line/pleated), trousers, hoodie, jacket, coat; shows what was understood and rejects prompts without a garment; structured garment specs accepted through CLI and MCP.
- [x] Sketch to pattern pieces with user review before sewing. SVG path/shape parsing and PNG decoding with threshold/Sobel edge detection, contour following, simplification, cubic Bezier fitting, closing, and an optional mirrored back piece; draft preview in CLI/app/MCP, explicit accept before simulation.
- [x] Automatic sewing plan proposal, simulation preview, critique, and iteration. Label/side/length seam matching with a length-mismatch and unpaired-seam report; fit critique from cloth strain, body penetration/gap, collision pairs, stitch gap, and silhouette coverage; automatic ease/length retries (default 2, max 4) keeping the best and recording every iteration.
- [x] End-to-end flow: sketch or prompt -> pattern -> sewn avatar-fit garment -> simulated -> retopologised with UVs -> exported. `muslin design-to-mesh` writes pattern, result, report, SVG preview, OBJ, retopo OBJ with UVs, glTF, and GLB (plus animation cache with frames).
- [x] MCP tools for the AI workflow, so external agents can do the same loop. Seven new tools (20 total): `design_from_prompt`, `design_from_spec`, `design_from_sketch`, `review_design`, `accept_design`, `propose_sewing`, `simulate_design`; draft stays separate until accepted.
- [x] Document cost, data handling, and an offline/no-AI path. No AI feature may bypass pattern validation. [docs/AI.md](AI.md) covers what it does and cannot do, nothing leaving the machine, zero cost, the manual path, and the validation/repair gate applied to every draft and iteration.
- [x] Exit criteria: a documented, tested example from prompt/sketch to exported mesh, with honest quality notes. Prompt and sketch flows, validation rejection, sewing proposal, and full pipeline are tested; real showcase renders are in `assets/showcase/`; quality limits and heuristic fit scoring are stated in AI.md, SPEC, and DECISIONS.
- [x] Editor design panel with prompt/sketch fields, draft preview, understanding and seam report, Accept and simulate / Edit first / Discard, plus headless `--design-prompt` and `--design-sketch` screenshot flags.
- [x] Version tag `v0.4.0`, GitHub Release with Linux x86_64, macOS arm64, Windows x86_64 archives, source archive, `.sha256` files, combined checksums, and notes listing sizes/hashes.
- [x] Measured v0.4.0 release-profile performance log with machine named ([PERFORMANCE](PERFORMANCE.md)).

## v0.5.0 - Solver hardening and editor depth (shipped 2026-12-17)

The cloth-physics and preset items originally planned here shipped in v0.3.0; the remaining work is hardening and interactive depth. Originally numbered v0.4.0; moved down when the AI design workflow was pulled forward to v0.4.0.

- [x] Self-collision and piece-to-piece separation (shipped in v0.3.0).
- [x] Layering controls and layer order (shipped in v0.3.0).
- [x] Separate stretch, shear, bend, and crease behavior; grain-based shear edges (shipped in v0.3.0).
- [x] Fabric presets for cotton poplin, denim, silk, knit jersey, wool, leather, organza, neoprene, with honest tuned/reference notes (shipped in v0.3.0).
- [x] Friction between cloth layers, cloth and body, and cloth and ground (shipped in v0.3.0; velocity damping, not calibrated Coulomb).
- [x] Wind, pressure, and gravity controls (wind/pressure shipped in v0.3.0; UI wind is azimuth-only; implicit pressure mode added in v0.5.0).
- [x] Interactive seam-length mismatch hints in the 2D editor (live pair lengths, signed mismatch, and 2% warning colour on the canvas and sewing list).
- [x] Custom avatar measurements and pose blending; per-piece fabric overrides (height/chest/waist/hip fields with preset reset, From/To/Blend pose slider, per-piece fabric rows in the inspector and CLI/MCP/config).
- [x] UI export for glTF/GLB, retopo OBJ, frame sequences, and animation cache (Export modal format selector plus headless `--export-format`/`--export-out`).
- [x] Drag-editing tacks and pleats in the 2D view (canvas handles for tack point/target/line and pleat ends, with undo/redo history).
- [x] Pressure-volume or implicit pressure integration for high pressure on light fabric (implicit CFL-capped velocity update in `PressureMode::Implicit`; direct stays the default; D-41).
- [x] Solver hardening: regression scene pack, continuous-collision or tunnelling tests, and benchmark log on named hardware (8 scenes in `examples/regression/`, deterministic hash check, fast/tight silk and body-tunnelling tests, wind implicit drag fix, collision grid clamp, measured log in [PERFORMANCE.md](PERFORMANCE.md)).
- [x] Optional XPBD or improved integration evaluated against the current PBD solver, with raw comparisons (optional `SolverKind::Xpbd`; PBD kept as default after 8-scene comparison, D-42).
- [x] Exit criteria: a side-by-side regression scene pack passes determinism/stability checks across fabric presets (all 8 scenes deterministic and stable over 2 runs each, release build).

Decisions D-41 to D-46 are recorded in [DECISIONS.md](DECISIONS.md); raw timings and hashes are in [PERFORMANCE.md](PERFORMANCE.md); release notes are in [releases/v0.5.0.md](releases/v0.5.0.md).

## v0.6.0 - 3D studio (shipped 2026-12-17)

- [x] `wgpu` 3D viewport with PBR-ish fabric shading, studio lighting, and floor/grid.
- [x] Camera orbit and zoom in the app; CLI/MCP camera yaw/pitch/distance/target/FOV controls; orthographic/perspective toggle, focus/reset, fit-to-garment, and front/back/side/three-quarter presets in app, CLI, and MCP.
- [x] Fabric material previews with procedural/generated WGSL patterns (denim twill, knit rib, wool, leather grain, silk, organza weave, neoprene matte, plain weave) and per-fabric roughness/sheen/specular; no copied assets.
- [x] Timeline playback: play, pause, scrub, frame-step, and replay from captured frames.
- [x] Simulation controls in the UI with progress feedback and cancellation.
- [x] Selection and inspection overlays (selected piece highlight, seam lines, pins/tacks, collision points, wireframe toggle, measurements readout) in 3D and 2D, with headless flags for each state.
- [x] Studio look: studio softbox/dusk/neutral lighting, studio/neutral/clean background, grid/plain/none floor, clean render output, and optional N-frame turntable in app, CLI, and MCP.
- [x] Measured viewport/render times and simulation-while-viewing on named hardware in [PERFORMANCE.md](PERFORMANCE.md); no unmeasured FPS claims.
- [x] CLI/MCP parity for camera, material, overlay, lighting/background/floor, and turntable options; docs updated (CLI, MCP, SPEC, README, CHANGELOG, DECISIONS D-47..D-52).
- [x] Tests for new options; full suite green; fmt and clippy clean; CI 3 OS green.
- [x] Version tag `v0.6.0`, GitHub Release with Linux x86_64, macOS arm64, Windows x86_64 archives, source archive, `.sha256` files, combined checksums, and notes listing sizes/hashes.
- [x] Real showcase renders/screenshots generated with the release binary on llvmpipe, inspected, saved in `assets/showcase/`, and linked from README.
- [x] Exit criteria: edit and simulate in the app, watch playback in a shaded 3D viewport, and save/reopen the project. (Window interaction verified through the headless UI path.)

## v0.7.0 - Retopology, UVs, and export (shipped 2026-12-17)

- [x] Quad-friendly retopology for simulation output: deterministic triangle pairing into quads, leftover triangles kept (shipped in v0.3.0; pairing-only, no decimation/smoothing).
- [x] UV layout and export of OBJ with UVs/normals/groups: shelf-packed per-piece UV atlas from pattern positions (shipped in v0.3.0; not seam-aware unwrap).
- [x] glTF 2.0, GLB, OBJ per frame, JSON animation cache, and CLI/MCP export tools (shipped in v0.3.0).
- [x] Seam-aware UV unwrap with distortion minimisation (LSCM-style flatten with pattern-projection fallback, padded atlas, before/after stretch and area stats); shelf atlas kept via `--uv-mode shelf`. Used for OBJ, retopo OBJ, FBX, glTF, and GLB.
- [x] Remeshing/decimation: seam/boundary-preserving QEM edge collapse with UV interpolation and optional uniform remesh; before/after triangle/vertex counts, edge length, area, UV stretch/area, normal deviation, and seam/boundary flags reported in `--mesh-report` and MCP `detail`.
- [x] FBX export and import (documented ASCII FBX 7.4 subset: mesh, normals, UVs, per-piece objects, Lambert material factors) and OBJ/mesh JSON import so exported geometry round-trips; supported and unsupported FBX features documented in [EXPORT.md](EXPORT.md).
- [x] Materials in glTF/GLB: per-fabric PBR factors (base colour, roughness, metallic 0, double-sided) with `KHR_materials_sheen`, one primitive per piece, each piece assigned its fabric material; factors only, no textures.
- [x] Third-party load check: Blender 4.2.9 LTS loaded the T-shirt GLB and OBJ (counts, UVs, materials, morph targets/action for GLB); Blender rejected ASCII FBX. Recorded in [EXPORT.md](EXPORT.md).
- [x] Tests, docs (EXPORT, SPEC, README, CLI, MCP, CHANGELOG, ROADMAP, PERFORMANCE, DECISIONS), showcase images (UV checker, wireframe before/after, Blender import), batch/CLI/MCP flags and tools; MCP tool count 22.
- [x] Release v0.7.0: tag, GitHub Release with Linux x86_64, macOS arm64, Windows x86_64 archives, source archive, per-file `.sha256`, combined checksums, notes with sizes/hashes, downloaded and verified with `sha256sum -c`, CI 3 OS green.
- [x] Exit criteria: produce a game/DCC-usable mesh with UVs from a draped pattern and load it in a third-party tool. (Blender loaded GLB/OBJ; ASCII FBX is documented as unsupported by Blender.)

## v1.0.0 - Target: solid 60% of Marvelous Designer's core loop (shipped 2026-12-18)

"60%" is judged against the written task matrix in [MATRIX.md](MATRIX.md), not a feature count. Matrix result: 29 yes, 3 partial, 1 no (33 rows); the gap list names every partial and missing task with its closest workaround.

- [x] 2D pattern drafting: draw/edit pieces with Bezier curves, internal lines, darts, seam lines; save and reuse patterns. (At v1.0.0 darts were straight internal lines only; full two-leg darts shipped in v1.3.0.)
- [x] Sewing: map seams, handle direction and length mismatch, tacks, pleats, sewing order. (Sewing order is not implemented, marked no in the matrix with a workaround.)
- [x] Avatar: choose body measurements, pose, and fit garments on the body. (Fit is measured and reported; automatic pattern resize is partial.)
- [x] Cloth: believable stretch, bend, shear, friction, self-collision, layering, fabric presets, gravity/wind/pressure.
- [x] 3D studio: PBR viewport, materials, lighting, camera, timeline playback.
- [x] Output: retopology, UVs, OBJ/FBX/glTF export. (At v1.0.0 retopology was quad pairing plus decimation/remesh; all-quad retopology shipped in v1.3.0.)
- [x] Automation: headless CLI and MCP coverage of the core loop. (MCP tool count 25.)
- [x] Published gap list comparing the shipped workflow with Marvelous Designer at the same date; every unchecked gap named honestly.
- [x] A user who knows Marvelous Designer can complete the core pattern-to-garment loop in Muslin without editing JSON. (Verified through CLI, batch, MCP, and the headless editor UI; live windowed interaction remains unverified in the cloud VM.)

Closed in v1.0.0: piece deletion and validation errors highlighted in the UI with the offending piece/segment, dirty-state prompt, millimetre rulers and snapping on the pattern canvas, CLI `remove-sewing`/`remove-seam`/`remove-internal-line`/`remove-piece` and batch avatar/render3d parity, pattern library with save-as from the app, layer controls in the app, fit readout, FBX in the app export modal, and cubic handle dragging.

## v1.1.0 - Sewing order and auto-fit (shipped 2026-12-21)

Closed the two highest-value open rows in the [MATRIX.md](MATRIX.md) gap list. Matrix result: 31 yes, 2 partial, 0 no (33 rows); darts and retopology remain partial.

- [x] Sewing order: `SewingRelation.stage` (0..=999, default 0), validation, `set_sewing_stage`, per-stitch stage in the mesh, and staged activation in the PBD/XPBD loops (`1 + ceil(ramp * k / (max_stage + 1))`, `--sewing-ramp-steps`); all-zero stages keep v1.0.0 behaviour bit-identical.
- [x] Automatic fit resize for any pattern: `auto_fit_pattern` reuses the critique/retry loop (baseline plus up to 4 candidates, default 2), resizes width ease about X = 0 and length about Y = 0, transforms pins/tacks/internal lines/pleats, forces the avatar on, and keeps the best fit score.
- [x] Editor: stage field in the Add sewing modal, `stage N` on sewing rows, Stage −/+ controls for the selected relation, **Auto-fit pattern** button with worker and undo, fit readout update, and `--ui-demo auto-fit`.
- [x] CLI/batch: `set-sewing-stage`, `auto-fit`, `add-sewing --stage`, `simulate --sewing-ramp-steps`; batch `set_sewing_stage`, `add_sewing stage=`, `simulate sewing_ramp_steps=`.
- [x] MCP: `set_sewing_stage`, `auto_fit_pattern`, `add_sewing` `stage`, `run_simulation` `sewing_ramp_steps` (27 tools total).
- [x] Tests: core tests for staged sewing, stage editing, and the auto-fit loop; CLI `v11_sewing_order_and_auto_fit_work`; MCP `v11_sewing_stage_and_auto_fit_tools_work`; full suite, fmt, and clippy clean; CI 3 OS green.
- [x] Docs and showcase: MATRIX (31 yes, 2 partial, 0 no), SPEC section 18, CLI, MCP, CORE_LOOP, PERFORMANCE (v1.1.0 measured run on named machine), DECISIONS D-62 to D-64, README, CHANGELOG, release notes; `assets/showcase/v11-sewing-order.png` and `v11-auto-fit.png`.
- [x] Release v1.1.0: tag, GitHub Release with Linux x86_64, macOS arm64, Windows x86_64 archives, source archive, per-file `.sha256`, combined checksums, notes with sizes/hashes, downloaded and verified with `sha256sum -c`; unpacked Linux binaries ran `scripts/core-loop.sh`.

Decisions D-62 to D-64 are recorded in [DECISIONS.md](DECISIONS.md); release notes are in [releases/v1.1.0.md](releases/v1.1.0.md).

## v1.2.0 - GitHub Primer UI (shipped 2026-12-20)

Cudic changed the UI standard for every core app and internal tool to GitHub Primer (`@primer/react`, `@primer/primitives`, `@primer/octicons`). Marketing websites are excluded. Muslin is a native Rust/egui app, so Primer is ported into `muslin-app` rather than embedded. This is a UI release; the core-loop matrix stays at 31 yes, 2 partial, 0 no.

- [x] `primer` theme module with real `@primer/primitives` 11.10.1 light and dark colour roles, foreground/background/border/accent/success/attention/danger tokens, Primer type scale, verbatim system font stack constants, 4 px spacing scale, radii, and control sizes.
- [x] Runtime theme switching with semantic accessors; both palettes legible (contrast checked in tests); the whole UI repaints when the theme changes.
- [x] Restyle every panel, menu, button, input, list, table, tab, toggle, slider, dialog, and modal: top bar, 2D canvas chrome, 3D viewport chrome, tool rail, sewing list, layers/piece panel, fit readout, design assistant, export modal, library modal, Save As, validation banner, dirty prompt, settings, timeline, and status bar.
- [x] Working light/dark toggle: System follows the OS by default, System/Light/Dark segmented control in Settings applies immediately and saves to `~/.muslin/ui-theme`, startup loads it, and `muslin-editor --theme system|light|dark` overrides for one run.
- [x] Replace Lucide icons with real `@primer/octicons` 19.44.0 SVG paths (38 unmodified files, cached rasterisation, theme tint); no typed glyphs or emoji as UI icons.
- [x] New headless demo states `settings` and `physics`; seam hint chips measured and clamped so long labels do not clip in 2D mode.
- [x] Real screenshots in both modes captured from the running window under Xvfb with llvmpipe, inspected and fixed (modal opacity, seam label clipping, control legibility), plus headless 2D/settings/library/export states in `assets/showcase/v12-*`.
- [x] Docs and brand guide rewritten for the Primer standard: README, BRAND, CHANGELOG, ROADMAP, MATRIX, SPEC section 19, CLI, MCP, PERFORMANCE (Xvfb recipe and v1.2.0 numbers), DECISIONS D-65 to D-67, release notes.
- [x] Tests: primer theme resolution, preference parsing, and contrast tests; full workspace suite, fmt, and clippy clean; CI 3 OS green.
- [x] Release v1.2.0: tag, GitHub Release with Linux x86_64, macOS arm64, Windows x86_64 archives, source archive, per-file `.sha256`, combined checksums, notes with sizes/hashes, downloaded and verified with `sha256sum -c`; unpacked Linux binaries ran `scripts/core-loop.sh`.

Decisions D-65 to D-67 are recorded in [DECISIONS.md](DECISIONS.md); release notes are in [releases/v1.2.0.md](releases/v1.2.0.md).

## v1.3.0 - Full darts, all-quad retopology, sewing timing, and OBJ materials (shipped 2026-12-21)

Closes both remaining partial rows (`Darts`, `Retopology`), adds explicit sewing start/release timing for seams plus pin and tack release timing with timeline cue markers, and writes OBJ material sidecars with colour, roughness, and texture paths. Matrix is now 33 yes, 0 partial, 0 no; MCP has 28 tools.

- [x] Full two-leg darts: `DartSpec { apex, leg_a, leg_b }` on `dart` internal lines with geometry validation (`intake_mm`, `length_mm`, mouth centre), rest-shape wedge closure with lift and crease pairs in meshing, and crease-driven simulation; legacy straight dart lines keep the old fold behaviour.
- [x] Dart manipulation in core/CLI/MCP/UI: `add_dart`, `update_dart`/`set_dart`, `set_dart_intake`, `rotate_dart`, `transfer_dart`; CLI `add-dart`, `set-dart`, `rotate-dart`, `transfer-dart`; MCP `edit_piece` actions `add_dart`/`set_dart`/`rotate_dart`/`transfer_dart`; editor Dart tool creates full darts with draggable apex and leg handles, plus inspector intake and ±5° rotate controls.
- [x] All-quad retopology: linear Catmull-Clark subdivision turns every source triangle into three quads (source corners plus edge and face midpoints), with UVs interpolated from the seam-aware layout, area-weighted quad normals, and zero leftover triangles; optional QEM `target_quads` decimates seam-preserving before subdivision. CLI/MCP/app accept a quad budget (`--retopo-quads`, `retopo_quads`, export modal field).
- [x] Explicit sewing timing: per-relation `start_step` and `release_step` (1-based, `release_step > start_step`) override the stage schedule; optional `release_step` for pin groups and tacks; active/release logic in PBD and XPBD, timing reported in mesh and simulation sewing reports; timeline cue ticks for sewing starts and seam/pin/tack releases; CLI `add-sewing`/`set-sewing-timing`/`set-pin-release`/`set-tack-release`, MCP `set_sewing_timing` and `edit_piece` `set_pin_release`/`set_tack_release` actions, batch options, editor form fields and selected-relation timing editor with Clear.
- [x] OBJ material sidecars: `export_mtl_string` writes fabric colours and scalar factors (`newmtl fabric_<name>`, `Kd`, `Ks`, `Ns`, `d`, `Pr`); OBJ exports write `<stem>.mtl` beside the OBJ with a `mtllib` reference, `map_Kd`/`map_Pr` texture paths, and generated 64 x 64 diffuse and roughness PNG maps per fabric; README and EXPORT show Blender and Autodesk Maya import steps.
- [x] Pattern and result compatibility: schema stays `1`; new fields use serde defaults/skip-none, so v0.1-v1.2 patterns and results still load.
- [x] Tests: new CLI and MCP end-to-end feature tests, core dart/timing/retopo/MTL tests, editor handle-drag test; full workspace suite, fmt, and clippy clean.
- [x] Docs and release: README, MATRIX (33 yes, 0 partial, 0 no), ROADMAP, CHANGELOG, SPEC, CLI, MCP (28 tools), EXPORT, FABRIC, DECISIONS D-68 to D-74, PERFORMANCE, and release notes; headless v1.3.0 UI captures in `assets/showcase/v13-*`.
- [x] Release v1.3.0: tag, GitHub Release with Linux x86_64, macOS arm64, Windows x86_64 archives, source archive, per-file `.sha256`, combined checksums, notes with sizes/hashes, downloaded and verified with `sha256sum -c`; unpacked Linux binaries ran `scripts/core-loop.sh`.

Decisions D-68 to D-74 are recorded in [DECISIONS.md](DECISIONS.md); release notes are in [releases/v1.3.0.md](releases/v1.3.0.md).

## v1.4.0 - Imported avatars, animated drape, multi-layer cloth, fabric library, and faster solver (shipped 2026-12-21)

- [x] Avatar import for OBJ, glTF, and GLB with normalization, optional skinning/clips, BVH triangle collider, and imported body replacing the mannequin in renders and cloth collision. Outward winding requirement documented.
- [x] glTF/GLB animated drape: per-step skinned pose and collider update, frame body poses, editor timeline scrub, renderer posed frames, CLI/MCP `--avatar-animation`, example `examples/avatar-rigged.glb`.
- [x] Multi-layer cloth: per-piece thickness in cross-layer collision, symmetric mass-weighted response, `layer_gap_mm`, layer ordering preserved, `stack` template (layers 0/1/2), editor `--ui-demo layers`, CLI/MCP template `stack`.
- [x] Built-in fabric preset library: 20 presets with metadata, tags, aliases, `search_fabrics`; CLI `fabric list/show`; MCP `search_fabrics` (29 tools); editor searchable Fabric library cards; 12 new renderer materials.
- [x] Faster solver with measured before/after table: reusable scratch grid and pair set, squared-distance and max-target early rejects, sqrt-free collider rejection; 1.05x-1.12x on four workloads on host `bmbp3lu6s4` (see [PERFORMANCE.md](PERFORMANCE.md#v140-measurements-2026-12-21)).
- [x] Tests, fmt, clippy, full workspace suite, headless v1.4.0 showcase captures in `assets/showcase/v14-*`.
- [x] Docs and release: README, CHANGELOG, MATRIX, SPEC, CLI, MCP, FABRIC, EXPORT, PERFORMANCE, DECISIONS, examples README, release notes, tag and GitHub Release with all nine assets verified.

Decisions D-75 to D-80 are recorded in [DECISIONS.md](DECISIONS.md); release notes are in [releases/v1.4.0.md](releases/v1.4.0.md).

## v1.5.0 - Trim and hardware, garment blocks, and pleats (shipped 2026-12-22)

Closed the two largest "Beyond 60%" rows end to end: trims and hardware, and garment blocks with pleats.

- [x] Trim model, geometry, and binding: `Trim {kind: button|zipper|piping, attachment: seam|internal_line, spacing, size, offset, start, material}`; buttons with disc/shank/thread cross, zippers with tape/teeth/slider/pull, rounded piping tube; trims bound to nearest cloth triangles follow the drape; 3D viewport, renders, and OBJ/FBX/glTF/GLB exports.
- [x] Trim editing: CLI `add-trim`, `list-trims`, `move-trim`, `remove-trim`; MCP `add_trim`, `list_trims`, `move_trim`, `remove_trim`; editor Trim panel (type picker, spacing, size, offset, start, material, edge selection, list, offset move, remove); JSON round trip with schema `1`.
- [x] Garment blocks: bodice, sleeve, and skirt blocks in XS-S-M-L-XL with darts, seams, and grainlines; insertable as normal editable pieces; CLI `blocks list|show`, `add-block`; MCP `list_blocks`, `insert_block`; editor Blocks panel with size cards and insert.
- [x] Pleats and tacks: knife and box pleats with depth and repeat count (1..=64) driven through mesh offsets/lifts/creases and the solver; modal/CLI/MCP/batch support.
- [x] `ensemble` template and showcase renders in `assets/showcase/v15-*` (garment with zipper, buttons, piping, and pleated skirt).
- [x] Tests, fmt, clippy, full workspace suite, headless Trim/Blocks panel checks, measured performance table on host `rqsekr2v1k`, docs, version 1.5.0, tag `v1.5.0`, and GitHub Release with all nine assets verified.

Decisions D-81 to D-85 are recorded in [DECISIONS.md](DECISIONS.md); release notes are in [releases/v1.5.0.md](releases/v1.5.0.md).


## v1.6.0 - Trim simulation, sewn blocks, rigging export, benchmark harness, and UI polish (shipped 2026-12-22)

Closed the next four open rows end to end: trim physics and closures, blocks that sew at seams, rigging/animation export, and the benchmark harness with memory.

- [x] Trim physics and closures: button/zipper colliders push non-owning cloth particles; buttonholes on pieces and button fastening (projected particle, excluded from self-collision); opening zipper changes station rest lengths and garment shape; visible in viewport, renders, exports and result JSON; CLI and MCP commands for every closure edit.
- [x] Blocks that sew: `sew_block`/`unsew_block` connect block seams (ensemble sleeve into armhole with three relations), keep darts and seams editable; CLI `sew-block`/`unsew-block` and MCP `sew_block`/`unsew_block`; editor Sew/Unsew block.
- [x] Rigging and animation export: 13-joint generated humanoid skeleton, skin weights, solver-baked walk and turn clips; glTF/GLB `JOINTS_0`, `WEIGHTS_0`, skin, inverse bind matrices, `cloth_baked`/`walk`/`turn` animations; Khronos validator 0 errors, 0 warnings.
- [x] Benchmark harness with memory: `muslin bench` runs four fixed scenes, writes JSON and Markdown with wall, CPU, peak RSS, VM name, CPU count and CPU model; measured table in `docs/PERFORMANCE.md` and `docs/benchmarks/v1.6.0.json`.
- [x] Full-quality UI: Primer tokens light/dark, Octicon SVGs only, Trim and Blocks controls fit at 1600 x 900 with no new panel below the fold; pointer-event UI checks exercised Unfasten, zipper slider drag, and Sew block in headless egui (no X server available for a physical mouse).
- [x] Tests, fmt, clippy `-D warnings`, full workspace suite, docs and version 1.6.0, tag `v1.6.0`, GitHub Release with all nine assets verified.

Decisions D-86 to D-91 are recorded in [DECISIONS.md](DECISIONS.md); release notes are in [releases/v1.6.0.md](releases/v1.6.0.md).

## v1.7.0 - Rigid trims, per-tooth zipper, arbitrary seams, rig editor, and live window check (shipped 2026-12-22)

Closed the open trim-hardware, seam-sewing, rig-editing, and live-interaction rows end to end.

- [x] Rigid trim bodies: buttons, zipper sliders, and pulls solve as bodies with gravity, tether spring, triangle collision/friction, and cloth push-out; they stay on the surface through a full drape and no longer pass through fabric. Result JSON reports body counts, contacts solved, and validation.
- [x] Per-tooth zipper slider and pull animation: full-length teeth carry per-tooth open/side state; opening follows slider position tooth by tooth; result exposes teeth, slider travel, and pull travel.
- [x] Offline AI workflow from prompt, spec, or clean sketch: v2.0.0 ships the deterministic procedural generator and contour tracer with parsed intents, front/back sketch sheets, sewn avatar drape, fit loop, target-edge retopo, seam-aware UV with overlap check, baked fabric textures, and textured OBJ/FBX/glTF/GLB exports through CLI, MCP, and the AI Studio editor. It is not a neural/LLM/image model and needs no cloud, key, or model download; honest limits are in [AI.md](AI.md). Neural image-to-pattern, arbitrary prose understanding, and textured garment construction details remain open.
- [x] Arbitrary seam sewing: `sew_seams`/`unsew_seams`/`list_sewing` sew any seam to any seam (including same-piece), survive a drape, unsew, and list their seams; editor Blocks combos/list, CLI, and MCP.
- [x] Rig editor: joint add/remove/move/rename/parent, IK handles with CCD solve, clip retargeting by joint names; exports keep skin/animation valid (Khronos glTF-Validator 0 errors, 0 warnings; 4 infos, 9 hints; `animationCount: 4`, `hasSkins: true`). Editor Rig panel, CLI `rig ...`, MCP `edit_rig`/`retarget_rig`/`export_rig`.
- [x] Live window check: real `muslin-editor` window under Xvfb with xdotool on `rqsekr2v1k`; typed fields, dragged controls, combo popups, zipper slider, Add trim, Sew seams, Update joint, Add/Solve IK, Retarget; captures in `assets/showcase/v17-live-*.png`.
- [x] Full-quality UI: Primer tokens light/dark, Octicon SVGs only, no typed glyphs or emoji, nothing below the fold at 1440 x 900; six new headless screenshots in both themes (`assets/showcase/v17-*.png`).
- [x] Measured cost on the fixed scene: `ensemble_trims_avatar_60` 612.0 ms wall / 610.0 ms CPU / 8.5 MiB on `rqsekr2v1k` (3 runs), vs 450.7 ms / 450.0 ms / 8.8 MiB v1.6.0 baseline on the same VM (+161.3 ms wall, +35.8%); report `docs/benchmarks/v1.7.0.json`.
- [x] Tests, fmt, clippy `-D warnings`, full workspace suite, docs and version 1.7.0, tag `v1.7.0`, GitHub Release with all nine assets verified.

Decisions D-92 to D-97 are recorded in [DECISIONS.md](DECISIONS.md); release notes are in [releases/v1.7.0.md](releases/v1.7.0.md).

## v1.8.0 - Real SVG/DXF pattern import, layered pressure garments, walk/turn body motion, and compact self-collision (shipped 2026-12-22)

- [x] Real SVG and DXF pattern import: outlines, closed holes (as `InternalLineKind::Hole` cut lines), grain lines, matching-edge seam lines and v1.7 arbitrary sewing relations; correct unit scale; survives a drape; round-trip samples in `examples/patterns/muslin_sample_tee.svg` and `.dxf` (2 pieces, 1 hole, 2 grain lines, 2 sewing relations); measured SVG 0.069 ms / DXF 0.048 ms import median on `k11fifbu5e`; CLI `import-pattern`, MCP `import_pattern`, editor upload button and dialog.
- [x] Layered garments with per-layer fabric and pressure (0..2x): `SimConfig.layer_settings`, inter-layer collision through a full drape, editor Layer stack panel, CLI `--layer-fabric`/`--layer-pressure`, MCP `run_simulation.layer_settings`; fixed `pressure_layers_1/2/3` bench on `k11fifbu5e`: 72.7 / 146.9 / 218.0 ms wall median (2.02x / 3.00x single layer).
- [x] Body motion in the sim: `BodyMotion {None, Walk, Turn}` + cycles, procedural rig walk/turn on the avatar, cloth follows and stays sewn; frames 0/15/30/45 at 45 steps spacing 40 on `k11fifbu5e`; max stitch gap walk 0.65 mm / turn 3.80 mm; bench 52.4 / 52.4 / 52.9 ms (still/walk/turn); CLI, MCP, editor Body motion + timeline play/pause, loop, speed.
- [x] Faster self-collision broad phase: compact packed-key spatial hash with contiguous buckets preserving particle order; before/after on `pressure_layers_3` on `k11fifbu5e`: 223.5 ms (legacy, 3 runs) -> 218.0 ms (5 runs), -5.5 ms (-2.5%); all four reference scene hashes unchanged; report `docs/benchmarks/v1.8.0.json`.
- [x] Full-quality UI: Pattern import dialog, Layer stack panel with per-layer pressure/fabric, Body motion/Cycles, timeline playback controls; Primer tokens light/dark, Octicon SVGs only, no typed glyphs or emoji, above the fold at 1440 x 900; six new headless screenshots (`assets/showcase/v18-*.png`) and three live captures (`assets/showcase/v18-live-*.png`).
- [x] Live window check: real `muslin-editor` window under Xvfb + xdotool on `k11fifbu5e` opened the pattern dialog, typed the DXF path, clicked Import, changed L1 fabric, dragged L0 pressure to 2.00x, selected Walk cycle, and clicked speed 2.0x/loop/play.
- [x] Tests, fmt, clippy `-D warnings`, full workspace suite, docs and version 1.8.0, tag `v1.8.0`, GitHub Release with all nine assets verified.

Decisions D-98 to D-103 are recorded in [DECISIONS.md](DECISIONS.md); release notes are in [releases/v1.8.0.md](releases/v1.8.0.md).

## v1.9.0 - Grading, dart and pleat editing, motion import, and pattern export (shipped 2026-12-22)

Closed the four v1.8.0 gaps: grading with sizes XS-XXL, full dart and pleat manipulation with live updates, BVH/ASCII FBX motion capture import with retime and blend, and SVG/DXF pattern export with round-trip. MCP has 58 tools.

- [x] Grading: `GradeSize` XS, S, M, L, XL, XXL; real measurement table (bust, waist, hip, shoulder, back length); per-size grading rules; `grade_pattern` for every size and `grade_nest`; each size saves and exports to `.muslin`, SVG, and DXF; Grading panel shows the table and graded nest. Measured on `k11fifbu5e`: M -> XXL 4.440 ms, six-size nest 5.544 ms (release CLI, 10-run median).
- [x] Dart and pleat editing: place, move, rotate, resize, delete darts; add, space (explicit pitch), fold (knife side and box), move, resize, delete pleats; live 2D and 3D update; survive save/load and SVG/DXF export. CLI, MCP, and editor controls with undo.
- [x] Motion import: real BVH and ASCII FBX animation parsing; retime (speed, start, duration, sample FPS) onto the generated rig; blend two clips by weight; existing timeline transport plays/scrubs the selected clip; samples `examples/motion/walk.bvh` and `wave.fbx`. Measured on `k11fifbu5e`: BVH 2.652 ms, FBX 3.229 ms, retime 2.902 ms, blend 4.057 ms, retarget 14.596 ms (release CLI, 10-run median).
- [x] Closed v1.8.0 open rows: grading, full dart/pleat manipulation, motion-capture import, and pattern SVG/DXF export now work; README, CHANGELOG, MATRIX, docs updated.
- [x] Full-quality UI: Grading, Dart and pleat, and Motion capture Primer panels light/dark, Octicon SVGs only, no typed glyphs or emoji; six new 1440 x 900 screenshots (`assets/showcase/v19-*.png`).
- [x] Tests, fmt, clippy `-D warnings`, full workspace suite (226 passed), docs and version 1.9.0, tag `v1.9.0`, GitHub Release with all nine assets verified.

Decisions D-104 to D-108 are recorded in [DECISIONS.md](DECISIONS.md); release notes are in [releases/v1.9.0.md](releases/v1.9.0.md).

## v2.0.0 - Offline AI workflow, target-edge retopology, seam-aware UV overlap check, and baked fabric textures (shipped 2026-12-22)

Closes the headline offline AI workflow end to end and upgrades retopology, UV validation, textures, and the editor. MCP has 64 tools. Main CI stays on `macos-15-intel`; the `v1.9.0` tag was not moved.

- [x] Offline AI workflow: `generate.rs` (`GenerateOptions`, `GeneratedDesign`, `WorkflowStep`, `WorkflowMetric`, `generate_from_prompt`, `generate_from_spec`, `generate_from_sketch`, `generate_from_draft`) turns a prompt, spec, or clean sketch into pattern pieces, seams, fitted avatar drape, target-edge quad retopo, seam-aware UV with overlap check, baked fabric texture, and textured OBJ/FBX/glTF/GLB. Fully local and deterministic procedural generator driven by parsed intents (garment type, sleeve length, neckline, fit, length, fabric); no cloud API, API key, or runtime model download. Not a neural model; limits in [AI.md](AI.md).
- [x] Sketch front/back sheets: clean SVG/PNG sheets with two closed contours trace left-to-right as `front` and `back` with side seams and sewing; single contour keeps mirrored back. `SketchTrace` adds `front_back_sheet` and `piece_count`; sample `examples/sketch-front-back.svg`.
- [x] Target-edge quad-dominant retopology: `retopologize_with_edge_length`, `retopo_obj_string_with_edge_length`, `write_retopo_obj_with_edge_length`; `RetopoMesh` adds `target_edge_mm` and `mean_edge_mm`. Seam-preserving uniform remesh plus linear Catmull-Clark quads, deterministic, quad-only on tested scenes, with UVs/normals; target edge is a goal (mean can land below it). Existing non-target behavior unchanged.
- [x] Seam-aware UV overlap check: `UvOverlapReport` and `uv_overlap_report` using real triangle separating-axis tests per island; panel and T-shirt layouts overlap-free for seam-aware and shelf; shifted-island detector test proves it catches overlap. No overlapping islands on tested scenes.
- [x] Baked fabric-paint textures from the UV layout: `FabricPattern {Plain, Stripes, Checks, DenimTwill}`, `FabricPaint`, `BakedTexture`, `bake_fabric_texture`, `bake_fabric_texture_with_layout`, `write_texture_png`, `textured_retopo_obj_string`, `write_textured_retopo_obj`, deterministic built-in PNG encoder. Textured OBJ+MTL `map_Kd` (`export_obj_with_texture`, `write_obj_with_texture`), ASCII FBX texture block (`export_fbx_with_texture`), glTF/GLB embedded PNG `baseColorTexture` (`export_gltf_string_with_texture`, `export_glb_bytes_with_texture`, `write_gltf_with_texture`, `write_glb_with_texture`). Legacy exports unchanged.
- [x] CLI: `generate` (prompt or `--spec`) and `generate-sketch` (SVG/PNG, `--target-mm`, `--no-back`), with `--retopo-edge`, `--uv-mode`, `--texture-pattern`, `--texture-color`, `--texture-accent`, `--texture-size`, simulation/fit flags, `--out-dir`, `--force`, `--json`; writes 14 files including textured OBJ/FBX/glTF/GLB, retopo OBJ/MTL/PNG, texture PNG, and `report.json`.
- [x] MCP six new tools (64 total): `generate_garment`, `generate_from_sketch`, `retopologize_mesh`, `unwrap_uv`, `bake_fabric_texture`, `export_textured_mesh`; generation stores pattern, result, retopo, UV, and texture for exports/renders; `get_state` reports availability.
- [x] AI Studio UI and real 3D retopo preview: `--mode ai` workspace with prompt/sketch, retopo edge, fit retries, UV method, texture pattern/size/colours, Generate garment, pipeline rows, Export (11 files); eight steps each with real previews (pattern + seams, 3D sim, cyan wgpu quad-edge retopo overlay, actual UV atlas + overlap badge, actual baked texture, export listing). Normal Studio adds a retopo overlay toggle. Primer tokens light/dark, existing Octicon SVGs only, no typed glyphs or emoji, no stubs. Demo states `generate`, `generate-*`; four 1440 x 900 screenshots `assets/showcase/v20-ai-{light,dark}.png`, `v20-retopo-{light,dark}.png`.
- [x] Tests, fmt, clippy: core `v20_generate` (7), `v20_mesh` (5); CLI `v20_cli` (4); MCP protocol 22 (v2 tests included); app test; full workspace **246 passed, 0 failed**; `cargo fmt --all -- --check` and `cargo clippy --workspace --all-targets --locked -- -D warnings` pass.
- [x] Measured on `k11fifbu5e` (release CLI 2.0.0, 2 logical CPUs, AMD Ryzen 7 3800X, linux x86_64): prompt default 5,399.2 ms wall median (3 runs; 3,942 quads, mean edge 19.54 mm vs 25 target, 4 UV islands overlap-free, 1024 PNG 3,147,060 bytes); prompt lean 787.5 ms (10 runs; 4,575 quads, mean 18.66 mm, 512 PNG 787,072 bytes); sketch front+back lean 110.8 ms (10 runs; 2 pieces, 1,290 quads, mean 24.17 mm, 2 islands overlap-free, 512 PNG 787,072 bytes); sketch default 688.2 ms (3 runs; 1,386 quads, mean 22.12 mm, 1024 PNG 3,147,060 bytes). Fixed scenes: `tshirt_avatar_60` 178.1, `layered_outfit_avatar_40` 141.0, `ensemble_trims_avatar_60` 600.1, `stack_three_layer_flat_60` 61.3, `pressure_layers_1/2/3` 72.8 / 147.2 / 220.2, `motion_still/walk/turn_45` 53.1 / 52.7 / 53.8 ms; four v1.7 reference hashes unchanged; no solver change and no speedup claimed. Reports: `docs/benchmarks/v2.0.0-workflows.json`/`.md`, `docs/benchmarks/v2.0.0.json`/`.md`.
- [x] Docs and release: README, CHANGELOG, ROADMAP, MATRIX, AI, CLI, MCP, EXPORT, PERFORMANCE, DECISIONS, SPEC, examples README, package scripts, `docs/releases/v2.0.0.md`; version 2.0.0, annotated tag `v2.0.0`, GitHub Release with Linux x86_64, macOS arm64, Windows x86_64 archives, source archive, per-file `.sha256`, combined checksums, verified with `sha256sum -c`.

Decisions D-109+ are recorded in [DECISIONS.md](DECISIONS.md); release notes are in [releases/v2.0.0.md](releases/v2.0.0.md).

## Beyond 60% - Toward parity

- [x] Advanced garment construction and block libraries: v1.5.0 adds bodice, sleeve, and skirt blocks in XS-XL (inserted as editable pieces with darts and seams) and knife/box pleats with repeat count; v1.9.0 adds six-size grading (XS-XXL measurement table, rules, nests), full dart move/rotate/resize/delete editing, and pleat spacing/fold editing. Offsets and curved internal shapes remain open.
- [x] Trim, buttons, zippers, piping, and hardware: v1.5.0 ships 3D buttons (disc, shank, thread), zippers (tape, teeth, slider), and rounded piping attached to seams or internal lines, following the cloth, in UI/CLI/MCP/exports; v1.7.0 adds rigid trim bodies with collision/friction/cloth push-out and per-tooth zipper opening.
- [x] Rigging, animation caching, and garment animation export: v1.6.0 generates a 13-joint skeleton, skin weights, and solver-baked walk/turn clips and exports them to glTF/GLB (validated with Khronos glTF-Validator); v1.7.0 adds joint editing, IK handles, clip retargeting, and valid rig/GLB export from the editor and CLI/MCP; v1.9.0 adds real BVH/ASCII FBX motion clip import, retime, rig retarget, and two-clip blend.
- [x] Arbitrary seam sewing: v1.7.0 `sew_seams`/`unsew_seams`/`list_sewing` sew and unsew any seam pair on any pieces (editor, CLI, MCP), including same-piece seams, and relations survive drape.
- [ ] Collaboration, cloud, and plugin surfaces.
- [x] Manual UV seam/packing editor and field-aligned edge-loop retopology: v2.1.0 adds hand-picked UV seams in 3D and atlas, island move/rotate/scale/repack with live overlap and undo/redo, plus field-aligned edge-loop retopo reporting quad ratio, loop count, boundary edges, surface distance, and field alignment (target-edge mode kept).
- [ ] Neural or learned pattern/image generation and photographic texture painting (v2.0.0 uses deterministic procedural generation and procedural atlas paint).
- [x] Industry interchange and pipeline integrations: v1.8.0 imports SVG/DXF patterns; v1.9.0 adds SVG/DXF pattern export with darts and pleats, and BVH/ASCII FBX motion-capture import with retime and blend; v2.1.0 adds pattern notches and per-piece/per-edge seam allowance, drawn in 2D, exported to SVG/DXF, and carried into the sewn simulation. Binary FBX, SVG/DXF re-import of notch/seam-allowance metadata, and full DCC pipeline integrations remain open.
- [x] Measured solver performance work on named machines (v1.4.0: before/after table on host `bmbp3lu6s4`; v1.8.0: compact spatial-hash self-collision on `k11fifbu5e`); further optimisation remains open.

## v2.1.0 - Manual UV, edge loops and seam allowance (2026-12-23, shipped)

- [x] Manual UV seam picking by hand in the 3D viewport and 2D atlas, mark/unmark; island list with per-island move/rotate/scale and repack; live overlap badge; undo/redo; saved in the pattern document (`uv_edit`). CLI `uv-edit` and 10 MCP `uv_*` tools.
- [x] Field-aligned edge-loop retopology following the surface curvature field; reports quad ratio, loop count, boundary edges, surface distance, and field alignment on fixed scenes; target-edge mode kept. CLI `retopologize --mode`, `generate --retopo-mode`; MCP `retopologize_mesh` mode/relax.
- [x] Pattern notches (single/double/V) and per-piece/per-edge seam allowance, shown in the 2D pattern, written to SVG/DXF export, and carried into the sewn simulation. CLI `add-notch`/`set-notch`/`remove-notch`/`list-notches`/`set-seam-allowance`/`list-seam-allowances`; six MCP tools.
- [x] UI at full quality with Primer light/dark tokens, Octicon SVGs only, no typed glyphs/emoji, no half panels; six new 1440x900 screenshots (`v21-*`).
- [x] Docs and release: README, CHANGELOG, ROADMAP, MATRIX, DECISIONS (D-115+), SPEC, CLI, MCP, EXPORT, AI, PERFORMANCE, `docs/releases/v2.1.0.md`, benchmark JSON/MD on VM `w8f40yayit`; annotated tag `v2.1.0`, GitHub Release with Linux x86_64, macOS arm64, Windows x86_64 archives, source archive, per-file `.sha256`, combined checksums verified with `sha256sum -c`.
- [ ] Open after v2.1.0: pattern SVG/DXF import of notch/seam-allowance metadata; signed/notarised macOS builds; binary FBX; full DCC integrations; collaboration/cloud/plugins; neural or photographic generation.

## Cross-cutting work

- [x] Benchmark harness for repeatable solver and mesher measurements with machine metadata: v1.6.0 `muslin bench` with fixed scenes, JSON/Markdown output, hostname, CPU count/model, and determinism hashes.
- [x] Memory-use measurements alongside timing measurements: v1.6.0 reports peak RSS (`/proc/self/status` VmHWM) next to wall and CPU time.
- [ ] Signed/notarised macOS builds and installer polish for Linux/Windows.
- [x] Keep CI, release archives, docs, MCP schemas, and examples in sync with every release.
- [x] Keep MCP/CLI tool descriptions, schemas, and docs generated from or checked against the code.

## Browser application (shipped web build 2.7.0-web.5; see evidence below)

The native desktop application remains the primary full-capability product. A continuously updated browser version is also a product goal, not merely a marketing page or static demo.

Shipped 2026-12-26: <https://opencodepers.github.io/muslin/>, tag `web-v2.7.0-web.5`, source in `web/` and `crates/muslin-web/`. The page runs the repository's `muslin-core` 2.4.0 as WebAssembly (local release 1,745,014 bytes; live Pages 1,744,438 bytes, commit `e1b320a`, tag `web-v2.7.0-web.5`): six built-in templates, the pattern editor (outline points, grading, pieces including a blank polygon piece, darts with add/remove/intake/rotate/move/transfer, pleats resize/add/remove, notches, seam lines, seam allowances, sewing relations, trims incl. button/zipper/piping with a material from the 20 core fabric presets and kind-specific controls — button: buttonhole link and Fasten/Unfasten; zipper: open fraction and a starting `openFraction` on add; piping: common fields only; buttonholes and fastening, zipper opening, pin groups, tacks; edit and remove existing trims, buttonholes, pins and tacks in place through `set_trim`, `set_buttonhole`, `set_pin`, `set_tack`; 8-step undo; draggable ring handles in the 2D pattern view: a trim handle drag changes its start along the attached edge and its offset from it through `set_trim`, a buttonhole handle drag changes its centre through `set_buttonhole`, one edit and one undo step per drag, preview mesh follows the pointer), trims and buttonholes drawn in the 2D pattern view from the core's trim meshes (`tm_attachments`) and in the 3D drape view from the simulated meshes, a UV seam and packing editor (`muslin_core::uv_edit`, stored in `Pattern::uv_edit`; its layout is carried into OBJ final pose and animation frames, glTF and GLB exports, including per-corner seam cuts and island transforms), `.muslin` open/save, share links with no backend (URL fragment: pattern links `#pattern=v1z…`/`v1p…` carry template id + edits and rebuild without auto-running; run links `#run=v2z…`/`v2p…` carry the pattern + every solver setting (steps, fabric preset, mesh spacing, substeps, constraint iterations, wind speed, avatar placement, self-collision), open straight into a run in the Web Worker showing the result, and match the same controls set by hand; legacy `#run=v1…` links still open with page/template defaults; deflate-raw + base64url with plain fallback, 8,000-character whole-URL cap enforced before copy for both links with the length shown and a measured per-contributor breakdown when over (pattern edits, largest edit, each run setting against its cheapest tested value), Copy presses naming by name what the current document leaves out (simulated mesh/drape with counts, manual UV edits with counts, redo history, opened .muslin pattern, view, camera, theme, panel state), a single-setting cap warning shown in the Solver settings panel and Run link section before a change when one setting value alone would cross the cap and a measured no-risk statement otherwise (short link 256 / 8,000 chars, max single-setting add 4 chars; tuned 7,683-character rename gives 8,000 chars and steps = 20 gives 8,002, 2 over), mesh computed not carried, not manual UV; patterns from `.muslin` files have no link; malformed/out-of-range/unsupported-version links refused with an error), the real PBD cloth solver in a Web Worker, a WebGL 2 3D drape view and a 2D pattern view with WebGL 1 fallback, and OBJ/glTF/GLB/SVG/simulation JSON/pattern JSON/PNG export. Proof: `web/scripts/check-web.mjs` (156/156 checks in headless Chromium, including every editor control, edits to existing trims/buttonholes/pins/tacks, 2D/3D trim and buttonhole drawing, the UV editor, manual-UV export parsing, a `.muslin` round trip with seam allowance, blank piece, edited trim/buttonhole/pin/tack and UV edit, worker drape of the opened file, and the share links (pattern link 436 / 8,000 chars and v2 run link 535 / 8,000 chars with 40 steps / denim / 35 mm / 2 substeps / 6 iterations / 3.5 m/s wind / avatar off / self-collision on for a 7-edit pattern, fresh-page and pasted rebuild, run link auto-runs 40 steps / 1,195 particles / 2,080 triangles in 1,338 ms and equals the hand-set run (834 ms), `#run=v2p` plain fallback with all settings, legacy `#run=v1p` link opens with defaults, malformed/out-of-range/`v3` errors, over-cap refusal before copy for both links with the contributor breakdown, the named not-carried list at copy press, the single-setting cap warning before a change, undo); see `web/checks/report.json` and the screenshots in `web/checks/`), `crates/muslin-core/tests/v23_uv_export.rs` (final pose, glTF, GLB and OBJ animation frames), the `web` job in `ci.yml`, the Pages workflow, and `docs/releases/web-2.7.0-web.3.md` (small wasm change: +343 bytes vs 2.7.0-web.2) and `docs/releases/web-2.7.0-web.4.md` (web JS/CSS only, wasm unchanged; check 152/152) and `docs/releases/web-2.7.0-web.5.md` (wasm + web: +961 bytes; check 156/156). The 2D and 3D views paint trims in the flat base colour of the chosen fabric preset; no texture or sheen is drawn and very light presets can look near-white. Not at parity: trim texture/sheen/roughness shading, dragging trim or buttonhole handles in the 3D view, changing trim spacing/size/angle or buttonhole angle/length by dragging (they stay numeric fields), rotation handles, multi-select drag, editing a line-target tack as a line, manual UV combined with decimation/remesh (core refuses it), the wgpu studio renderer, textures and fabric paint, avatar import, animation/timeline, FBX and textured OBJ/glTF export, validation reports, library management, AI workflows, MCP server and CLI. The UI caps steps at 300 and spacing at 20 mm; undo history is in memory only. Hardware GPU, Firefox, Safari, iOS and a physical phone are untested.

- [x] Establish a real browser application with its own documented build and deployment pipeline. (proof: `web/README.md`, `web/scripts/build-web.mjs`, `.github/workflows/pages.yml` deploying `web/dist`; live at <https://opencodepers.github.io/muslin/>)
- [ ] Keep the browser build continuously updated from approved changes to this repository; use preview deployments for testing and a stable release channel for users. (partial: Pages rebuilds on every push to main that touches `web/`, the WASM crates or the lockfile; no separate preview deployment channel yet)
- [x] Show the browser app's version/build identifier and make release status clear. (proof: header pill `2.7.0-web.5 · <commit>`, status line with solver version, pattern, steps, wall time, particles/triangles, renderer and limits, Status dialog with what works, what is missing and what is not tested)
- [x] Support browser-native project creation, editing, saving, import and export wherever the underlying feature can run safely in a browser. (proof: built-in pattern creation from the six templates, outline-point and grading edits with 8-step undo/redo, real simulation runs on the edited pattern, and OBJ/glTF/GLB/SVG/simulation JSON/pattern JSON/PNG export asserted in `check-web.mjs`; `.muslin` open is not in the browser build because the presets are read-only there)
- [x] Use WebAssembly and WebGPU where they are supported and appropriate; provide a clear fallback or explain the limitation when a browser lacks a required capability. (proof: Rust/WASM core in `crates/muslin-web`; WebGL 2 drape view and Canvas 2D pattern view with a WebGL 1 fallback; missing WebGL shows a message; no WebGPU renderer on the web side, stated in the Status dialog)
- [x] Keep browser work local-first. Do not make an account, subscription, paid service or cloud storage mandatory. (proof: static site, no network calls at runtime; `check-web.mjs` runs against the local static server)
- [x] Add browser-specific automated tests and smoke tests, including project round-trips and representative workflows. (proof: `web/scripts/check-web.mjs`: 152 checks covering 2D trim/buttonhole handle drags (centre, start/offset, one edit, undo/redo), template rebuilds, all editor controls, undo/redo, edited-pattern simulation, grading, `.muslin` save/reload/open, Web Worker vs main-thread timing, real solver runs with step-count and timing assertions, summary values, 3D and 2D views, every export, 1440 and 390 px, dark and light, WebGL 1, console errors)
- [x] Track browser support and limitations explicitly. Do not mark a feature complete merely because the desktop implementation exists; verify it in the browser build. (proof: `web/README.md` "What works" / "What is missing against the desktop app", the in-app Status dialog, the Limits section of `docs/releases/web-2.4.0-web.1.md`)
- [x] Preserve the native desktop application and its existing workflows. Browser limitations must not silently reduce desktop functionality. (proof: desktop crates and app unchanged; `muslin-core` untouched; only new workspace member `crates/muslin-web` and `web/` were added)
- [x] Do not claim desktop/browser feature parity until each relevant workflow has been tested in both environments. (proof: limits are listed in the app, README and release notes; no parity is claimed; hardware GPU, Firefox, Safari, iOS and physical phones are untested)

### New gaps found by the browser build

- [x] Pattern editing in the browser (2.1.0-web.3): outline points (move/split/remove), grading, pleats (resize width/depth), full darts (add/set intake/remove), notches, seam lines and pieces (rename/duplicate/remove) through `muslin_core::edit` and `markings`; `.muslin` open and save through `Pattern::from_json`; check `web/scripts/check-web.mjs` 59/59 and `docs/releases/web-2.1.0-web.3.md`.
- [x] Seam allowance (piece and edge), sewing relations, pleat add/remove, dart rotate/move/transfer, a blank polygon piece and the UV seam/packing editor (2.2.0-web.1): `edit::add_blank_piece` added to `muslin-core` 2.2.0; `tm_edit` ops and `tm_uv`; check 79/79; `docs/releases/web-2.1.0-web.3.md` and `docs/releases/web-2.2.0-web.1.md`.
- [x] Manual UV edits in exports (2.3.0-web.1): `ObjOptions::uv_edit` / `GltfOptions::uv_edit`, `decimate::expand_layout_vertices`, `tm_export` uses `Pattern::uv_edit`; OBJ, glTF and GLB checked against the UV document in `crates/muslin-core/tests/v23_uv_export.rs` and the browser check (3,573 cloth corner UVs).
- [x] Trim, buttonhole, pin and tack editing in the browser (2.3.0-web.1): `add_trim`/`remove_trim`/`fasten_button`/`set_zipper_open`, `add_buttonhole`/`remove_buttonhole`, `edit::add_pin`/`remove_pin`, `add_tack`/`remove_tack` plus UI; `.muslin` round trip and drape checked.
- [x] Edit existing attachments and draw them (2.4.0-web.1): `edit::set_pin`, `edit::set_buttonhole`, `export_obj_frame_with_options`, `tm_edit` ops `set_trim`/`set_buttonhole`/`set_pin`/`set_tack`, `tm_attachments`, 2D core trim meshes and 3D simulated trim/buttonhole overlays; check 105/105 and `docs/releases/web-2.4.0-web.1.md`.
- [x] Share link with no backend (2.5.0-web.1): `web/src/share.js` versioned URL-fragment payload (`v1z`/`v1p`), template id + edit ops, 8,000-character cap with pre-copy refusal and no truncation, fresh-page and pasted-link rebuild, malformed/unsupported-version errors; check 120/120 and `docs/releases/web-2.5.0-web.1.md`.
- [x] Run share links (2.6.0-web.1): `#run=v1z`/`v1p` links carry the pattern plus run settings (steps, fabric preset), open straight into a drape in the Web Worker and show the result; `#pattern=` links rebuild without auto-running; the mesh is computed, not carried; same 8,000-character cap with pre-click refusal for both links; check 133/133 and `docs/releases/web-2.6.0-web.1.md`.
- [x] Share panel names not-carried parts, cap breakdown and early single-setting warning (2.7.0-web.2): pressing Copy link or Copy run link lists by name what the current document leaves out (simulated mesh/drape with step/particle/triangle counts, manual UV edits with manual seam and island transform counts, redo history, opened .muslin pattern, view, camera, theme, panel state); over-cap warnings list every contributor and measured char cost (pattern edits vs no edits, largest edit, each run setting vs its cheapest tested value); the Solver settings panel and Run link section warn before a change if one setting value alone crosses the 8,000-character cap, or state the measured maximum any one setting adds (short link 256 / 8,000 chars, max add 4 chars; tuned 7,683-character rename link 8,000, steps = 20 gives 8,002, 2 over); check 142/142 and `docs/releases/web-2.7.0-web.2.md`.
- [x] Full-settings run links (2.7.0-web.1): `#run=v2z`/`v2p` links carry the pattern plus all eight solver settings (steps, fabric preset, spacing, substeps, iterations, wind, avatar, self-collision), restore them in the controls, auto-run, and match the hand-set result; legacy `#run=v1` links still open with defaults; 8,000-character cap with pre-click refusal; check 136/136 and `docs/releases/web-2.7.0-web.1.md`.
- [ ] Still open on the shared-file path: a share link cannot carry a pattern opened from a `.muslin` file, the simulated mesh/drape, manual UV edits or the last simulation result (a run link computes the mesh here from the carried solver settings); no server-side short links or link history.
- [x] Trim fabric material picker and kind-specific trim controls (2.7.0-web.3): Add trim and Edit selected trim forms have a Material picker of the 20 `muslin_core` fabric presets; the material is validated and stored by the core, saved in `.muslin`, restored on reload, reported in `status().pattern.trims`, `status().simTrims` and the `tm_simulate` trim JSON, and used as the trim material in glTF/GLB export (check GLB materials include `fabric_leather` and `fabric_nylon`). Kind-specific controls appear only for the matching kind (button: Buttonhole link, Fasten, Unfasten; zipper: Zipper open and Set zipper open; piping: common fields only); the Add trim form shows the zipper open field only for zipper and sends a starting `openFraction` through `add_trim` (test: 0.35). The 2D/3D views still colour trims by kind, not material (stated in the Status dialog, `web/README.md` and the limits line). Before/after on the same machine: local wasm 1,743,710 -> 1,744,053 bytes (+343); same 7-edit ensemble pattern link 415 -> 436 chars, run link 512 -> 535, plain run link 1,062 -> 1,098, legacy v1 link 932 -> 968; check 142/142 -> 147/147; `docs/releases/web-2.7.0-web.3.md`.
- [x] Draggable trim and buttonhole handles in the 2D pattern view (2.7.0-web.4): every trim and buttonhole has a ring handle at the centre of its 2D mesh; pointer down within 16 CSS px starts a drag and selects the item in the Pattern panel, the preview mesh follows the pointer, and release sends one `set_trim` / `set_buttonhole` edit (one undo step). A trim drag projects the pointer onto the trim's attachment edge (seam segments or internal line, core left-normal sign) and sets start (clamped to 0..edge length) and offset from the edge; spacing, size, angle and the edge stay. A buttonhole drag moves its centre; angle and length stay. Undo/redo restore each drag. Limits: preview is a rigid translate (the core recomputes placement on release, so on a curved edge the handle can land slightly away from the preview); no rotation handles, no multi-select drag, no 3D dragging; start clamped; `trim-1` (button) and `buttonhole-1` are dragged in the check, zipper and piping share the code path. Check: 5 new checks, 147/147 -> 152/152 (`web/checks/report.json`: buttonhole (31, 12) -> (106.1, -38.1) mm, error 0.017/0.022 mm; trim start 4.0 -> 70.8 mm, offset 1.5 -> -27.7 mm; one edit each). Also fixed `sameUvPairs` to a tolerance-aware multiset compare (OBJ was correct). Wasm unchanged 1,744,053 bytes local; share links unchanged; layout 1440/1440 and 390/390; `docs/releases/web-2.7.0-web.4.md`. Live after deploy (commit `a19db71`, tag `web-v2.7.0-web.4`, Pages wasm 1,743,477 bytes, SHA-256 e7c1d337…ede2a6 unchanged): header `2.7.0-web.4 · a19db71`, WebGL 2, opening drape 60 steps / 196 particles / 312 triangles, 8 handles on the default ensemble (3 trims, 5 buttonholes), scrollWidth 1440/1440 and 390/390, zero console errors; live drags moved `placket-hole-1` (-200, 55) → (-137.4, 17.4) mm for a 30, 18 px drag and `front-buttons` offset 0 → -54.3 mm for a 26, 12 px drag, each one edit. Design system `opencodepers-ui` was not yet published (404 on 2026-12-26), so not adopted.
- [x] Trim material shading in the 2D and 3D views (2.7.0-web.5): `tm_attachments` trim records carry `material` and `color` (linear RGB from `FabricKind::material().base_color`), `tm_simulate` trim records carry `color`; the 2D view fills each trim mesh in the sRGB form of that preset colour and the 3D view uploads the linear colour through the existing cloth shader, replacing the old per-kind colours. Buttons leather, zipper denim and piping silk differ in both views; edited trims leather and nylon follow. Check: 4 new checks, 152/152 -> 156/156: 3D materials denim/leather/silk/nylon match preset linear RGB; 2D rgb leather (132, 111, 97), denim (121, 147, 175), silk (221, 149, 162), nylon (111, 129, 144), canvas pixels within 24 leather 65, denim 441, nylon 855, old kind colours 0/0/0; glTF and GLB `baseColorFactor` leather [0.23, 0.16, 0.12, 1], nylon [0.16, 0.22, 0.28, 1], silk [0.72, 0.30, 0.36, 1], denim [0.19, 0.29, 0.43, 1], `trim_thread` [0.86, 0.84, 0.76, 1], `trim-1` body `fabric_leather`, `trim-2` body `fabric_nylon`. Rust test `v24_trim_material`: all 20 presets in range and distinct; glTF/GLB trim bodies bound to their preset material. Local wasm 1,744,053 -> 1,745,014 bytes (+961); workspace tests 269 -> 271. Limits: flat base colour only (no texture, sheen, roughness or metallic in the web views; glTF/GLB keep full PBR factors); no invented colours — all 20 presets have a core base colour, organza (0.92, 0.88, 0.92) and tulle (0.90, 0.86, 0.92) differ by about 0.02 and chiffon/organza/tulle/linen/canvas/fleece/cotton poplin are pale and can look near-white; the 0.94 alpha fill and dark triangle strokes shift 2D pixels (counted within 24), the narrow silk piping on the edited test pattern has no counted pixels at that zoom so silk is checked by recorded rgb and 3D colour; buttonholes stay red and thread/teeth keep the accent. Share links unchanged 436/535/1,098/968; layout 1440/1440 and 390/390. Live verification at 1440 and 390 px (headless Chromium, SwiftShader): build 2.7.0-web.5 / `e1b320a`, Pages wasm 1,744,438 bytes, SHA-256 4346b24f…193a95; dialog and limits text updated; 8 ring handles; 2D trim rgb denim (121, 147, 175), leather (132, 111, 97), silk (221, 149, 162); pixels within 24 desktop denim 705 / leather 100 / silk 244, phone denim 461 / leather 6 / silk 166; old kind colours 0; 3D trim bodies denim, leather, silk with linear preset colours, buttonholes red; no sideways scroll, 0 console errors. `opencodepers-ui` still 404, not adopted.
- [ ] Still open in browser pattern editing: trim texture/sheen/roughness shading, dragging handles in 3D, rotation handles and multi-select drag, editing a line-target tack as a line, and manual UV edit combined with decimation/remesh (core refuses it).
- [x] Run the solver in a Web Worker (2.1.0-web.3): `web/src/sim-worker.js` runs `sim::simulate` off the main thread and returns the result to the page; T-shirt 40 steps main thread 17.9 ms / 0 frames vs worker 21.3 ms / 7 frames, identical result.
- [ ] Wasm threads for the solver (needs nightly + build-std and COOP/COEP hosting; GitHub Pages cannot set those headers).
- [x] Bring the UV seam/packing editor into the browser (2.2.0-web.1): `tm_uv` over `UvEditDocument`; canvas seam picking, island move/rotate/scale, repack, undo/redo, save in `.muslin` and restore after reload; export use of the manual edit stays open.
- [ ] Bring fabric swatches and texture preview, avatar import, animation/timeline playback and validation reports into the browser where they can run safely.
- [ ] Add browser export/import coverage for FBX, textured OBJ/MTL/PNG and textured glTF/GLB with baked fabric.
- [ ] Add a hardware-GPU, Firefox, Safari and iOS Safari browser test result to the check evidence; the current evidence is headless Chromium with SwiftShader only.

### Agent instructions

Treat this file as the canonical roadmap for this repository. Update the existing sections and checkboxes in place; do not create a competing roadmap or copy this roadmap into another file. Preserve the current release history, evidence requirements, known limitations and project-specific scope. Never mark work as done without implementation and verification evidence. Browser work is planned until the relevant checkbox is checked with proof. Do not infer that a browser version already exists from this roadmap entry.
