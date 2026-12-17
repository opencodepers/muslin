# Changelog

All notable changes to Muslin are documented here. The format follows [Keep a Changelog](https://keepachangelog.com/en/1.1.0/) and the project uses [Semantic Versioning](https://semver.org/).

## [Unreleased]

See [ROADMAP.md](ROADMAP.md) for planned work after v0.4.0 (next planned slot is v0.5.0: solver hardening and editor depth).

## [0.4.0] - 2026-12-17

Offline AI design workflow release: prompt, structured spec, or SVG/PNG sketch to validated pattern, sewing plan, avatar fit simulation with critique and retries, retopo/UV, and glTF/GLB/OBJ export in one flow. It is a deterministic, rule-based design assistant with no network, API keys, or neural model.

### Added

- `muslin-core::design`: deterministic prompt grammar with synonyms and assumptions for garment type (T-shirt, shirt, dress A-line/fitted, skirt straight/A-line/pleated, trousers, hoodie, jacket, coat), length, fit, sleeves, neckline, collar, pleats, fabric, and colour; field-by-field understanding; rejection of prompts without a garment; structured `GarmentSpec` sanitisation; parametric blocks for every family; `DesignDraft` review model.
- `muslin-core::sketch`: SVG path/shape parsing and PNG decoding (built-in inflate, threshold + Sobel fallback, boundary contour following), simplification, Catmull-Rom cubic Bezier fitting, closed outline, mirrored back piece with matching seam chains; `SketchOptions`, `SketchTrace`.
- `muslin-core::sewing`: label/side/length seam proposal with armhole-cap, side, shoulder, underarm, outseam and leg-tube matching, tolerance, `mismatches`, `unpaired`, open-edge reporting, reverse handling, and `apply_sewing_plan`.
- `muslin-core::fit`: fit critique with cloth strain (mean/max), body penetration count/share/depth, body gap mean/min, same-piece collision-pair proxy, silhouette coverage, stitch gap, ground contact, 0-100 fit score, `fit_ok`, and notes.
- `muslin-core::patch`: `repair_and_validate` validation and repair gate used by every draft and iteration.
- `muslin-core::pipeline`: `run_pipeline` baseline-plus-retries fit loop (default max 2, max 4), ease/length adjustments with reasons, best-iteration retention, full `FitReport`, optional frames; `DesignFlowOptions` defaults (110 steps, 30 mm, 2 substeps, 8 iterations, avatar).
- CLI commands `muslin design`, `muslin sketch`, `muslin sewing-proposal`, and `muslin design-to-mesh`; preview by default and explicit `--accept` / `--apply`; `--spec` structured input; `design-to-mesh --accept` writes `pattern.muslin`, `result.json`, `report.json`, `preview.svg`, `mesh.obj`, `mesh-retopo.obj`, `mesh.gltf`, `mesh.glb`, plus `animation.json` with `--frames`.
- MCP tools `design_from_prompt`, `design_from_spec`, `design_from_sketch`, `review_design`, `accept_design`, `propose_sewing`, `simulate_design` (20 tools total); draft state stays separate from the active pattern until accepted; edits after accept are iterated with `spec = null`.
- Editor Design assistant inspector panel: prompt and sketch path fields, Generate draft, draft badge, understanding fields, piece/seam/pleat summary, proposed seam pairs and mismatches, Accept and simulate, Edit first, Discard; version pill v0.4.0. Headless screenshot flags `--design-prompt` and `--design-sketch`.
- Examples `examples/sketch-dress.svg`, `examples/sketch-dress.png`, `examples/pleated-skirt.spec.json`; tested prompt and sketch flows.
- Real showcase images `assets/showcase/design-prompt-draft.png`, `design-prompt-render.png`, `design-sketch-draft.png`, `design-sketch-render.png`.
- Tests: prompt parsing for all garments and attributes, prompt rejection, validation/repair for every garment and bad specs, sketch tracing for SVG and PNG, sewing proposal/mismatches, full prompt and sketch pipeline determinism; CLI integration for design preview/accept/reject, sketch, sewing proposal, spec, full prompt/sketch/spec flows and overwrite protection; MCP flow for draft review/accept/simulate/exports, structured spec, sketch, and error cases.
- Docs: `docs/AI.md` (what it does and cannot do, data handling, offline path, grammar, spec enum values, sketch drawing guide, fit rules, tested examples); `docs/releases/v0.4.0.md`; updated README, ROADMAP (AI moved to v0.4.0, remaining sections renumbered), CLI, MCP, SPEC, PERFORMANCE, DECISIONS (D-34..D-40).

### Changed

- Workspace and crate versions are 0.4.0; `Cargo.lock` updated.
- `muslin-core::design::GarmentSpec::describe` avoids duplicate "pleated" wording for pleated garments (`8-pleat midi skirt ...`).
- `SimConfig` avatar wrap places `leg_left` / `leg_right` pieces around the leg capsules and anchors `skirt*` pieces at the waist.
- `build_candidate` in the pipeline preserves the draft's custom pattern name across iterations.
- `FitSimConfig` records body size/pose as stable ids (`m`, `a_pose`) instead of Debug names.
- App version pill and CLI/MCP server version are 0.4.0; binary archives also include the sketch and spec examples.
- Roadmap reorder: old v0.4.0 solver hardening/editor depth -> v0.5.0, old v0.5.0 3D studio -> v0.6.0, old v0.6.0 retopo/UV/export -> v0.7.0; explained in DECISIONS D-34.

### Known limitations

- The design assistant is a rule-based grammar and parametric block generator, not a neural model or LLM; unusual prose is rejected or falls back to defaults with ignored words listed.
- Generated garments are simple parametric blocks, not tailored production patterns (no darts, grading, lining, closures, or pockets).
- Sketch tracing is geometric only: one closed shape, plain background for PNG, no sleeves/seams/darts/multiple pieces interpreted; back piece is a mirror.
- Sewing matching relies on seam naming conventions and is greedy, not globally optimal.
- Fit critique/retry is a transparent heuristic over solver metrics; it only changes ease and length, and the score thresholds are not a tailoring standard. The tested pleated skirt ends at 74.3/100 because mean strain is 2.14% against a 2% target, while the sketch dress keeps its baseline at 80.75/100.
- Retopology is triangle pairing plus shelf UVs; glTF has no materials/textures; colour is recorded in the report, not painted on the mesh.
- Windowed editor interaction (including the new Design panel buttons) was not manually tested in the cloud VM; verification used headless screenshots and tests.
- macOS release binaries are unsigned and unnotarised; old solver-hardening items remain planned for v0.5.0.


## [0.3.0] - 2026-12-17

Solver-depth and export release: layered cloth physics, fabric presets, wind/pressure, tacks/pleats, avatar presets, real glTF/GLB/retopo/animation exports, editor physics controls, and a new layered showcase.

### Added

- Spatial-hash cloth self-collision with deterministic 27-cell lookup, FNV-1a hasher, 1-ring/seam/stitch/tack/joined-piece exclusions, layer-priority separation, and tangential cloth-to-cloth friction.
- Per-piece `layer` order (default 0); target separation `margin + thickness + layer_gap * min(|layer diff|, 8)`.
- Eight fabric presets (`cotton-poplin`, `denim`, `silk`, `knit-jersey`, `wool`, `leather`, `organza`, `neoprene`) with `docs/FABRIC.md` documenting every value and marking reference vs tuned-by-eye status.
- Shear constraints on bias edges from grainline orientation; crease/fold constraints from darts, guides, and pleats; internal lines and darts now drive the solver.
- Wind with 3D direction and sinusoidal gusts (`wind_speed_m_s`, `wind_direction`, `wind_gust_m_s`, `wind_gust_hz`, `wind_drag_coefficient`) and pressure (`pressure_pa`, `pressure_pieces`) with torso-axis orientation on the avatar.
- Tacks (point-to-point and point-to-line between pieces) and pleats (start/end line, width, depth) in the pattern schema, validation, editing API, solver, CLI, MCP, and editor.
- Avatar body size presets S/M/L with height and chest/waist/hip readout, and poses A-pose, T-pose, arms down, sitting; mannequin, collider, wrap, and renderer share the resolved spec.
- Simulation frames and `pattern_positions_mm` stored in results (`--frames`, MCP `frame_stride`).
- glTF 2.0 and GLB export with positions, normals, per-piece vertex colors, UVs, baked morph-target animation with STEP weights, and embedded/GLB buffers (dependency-free writer).
- Retopology pass: deterministic triangle pairing into quads plus leftover triangles, smooth normals, and a shelf-packed per-piece UV atlas; `--obj-retopo`.
- OBJ per frame (`--obj-frames DIR`) and documented JSON animation cache `muslin-animation-cache` v1 (`--animation-cache`).
- `layered` template: 8 pieces, layers 0..3 (shirt, pleated skirt, shortened jacket, collar), 12 sewing relations, 6 pleats, 4 tacks; `examples/layered.muslin`.
- CLI commands `remove-piece`, `remove-seam`, `remove-internal-line`, `set-layer`, `add-tack`, `remove-tack`, `add-pleat`, `remove-pleat`; `simulate` flags for all physics and export options; `export` supports every output format with `--no-animation`, `--no-uvs`, `--no-colors`.
- Batch supports `avatar`, all solver options, export output options, `render3d`, and `export ... format=obj|retopo|gltf|glb`.
- MCP now exposes 13 tools with new `export_mesh`; `run_simulation` accepts fabric, self-collision, layer gap, wind, pressure, body size/pose, and `frame_stride`; `edit_piece` supports `set_layer`, `remove_piece`, `add_tack`, `remove_tack`, `add_pleat`, `remove_pleat`; `create_pattern` accepts `layered`.
- Editor: layered template button, fabric/wind/gust/azimuth/pressure/layer-gap physics inspector, body size/pose presets with measurement readout, piece layer display/control, layers/tacks/pleats section with add and remove, Add tack and Add pleat modals; v0.3.0 version pill.
- Headless screenshot flags `--fabric`, `--wind-speed`, `--wind-gust`, `--wind-direction`, `--pressure`, `--pressure-pieces`, `--body-size`, `--body-pose`, `--no-self-collision`, `--layer-gap`, `--steps`.
- Showcase images regenerated with v0.3.0 plus new `layered-studio.png` and `layered-outfit.png`.
- Unit tests for fabric presets, self-collision/layers, pressure, wind/gust, tacks, pleats/darts/internal lines, avatar sizes/poses, frames, retopology, glTF/GLB, animation cache, OBJ frames, and edit operations; CLI/MCP integration tests for v0.3.0 workflows.
- Docs: `docs/FABRIC.md`, `docs/releases/v0.3.0.md`, updated SPEC, CLI, MCP, PERFORMANCE, DECISIONS (D-25..D-33), ROADMAP, README.

### Changed

- Workspace version is 0.3.0. Result schema remains `1` with defaulted new fields; pattern schema remains `1` with defaulted `layer`, `tacks`, and `pleats`.
- `render-3d` and `render_viewport` use the avatar size and pose stored in the saved result config.
- Layered template top layers now use the sleeveless T-shirt body block so they hang from the mannequin shoulders; the jacket is shortened toward the shoulder line.
- `muslin --help` mentions `muslin-editor` and its physics/screenshot options.
- v0.2.0 dev-profile performance numbers are kept for history; v0.3.0 measurements use the release profile and are not presented as a speedup.

### Known limitations

- Windowed app interaction still was not manually tested on a display in the cloud VM; UI verification used the headless screenshot path and tests.
- App exports only triangle OBJ; glTF/GLB/retopo/frames/cache are CLI/MCP only. App wind is azimuth-only, one fabric per simulation, pressure all-or-selected-piece, S/M/L and four poses only, tacks/pleats entered by coordinates.
- Fabric presets are tuned starting points; density and thickness are typical commercial reference values, not lab-measured.
- Pressure high values on very light/low-stretch fabric can destabilise the explicit step (documented).
- Retopology pairs triangles only; no decimation, smoothing, or seam-aware UV unwrap. glTF has no materials/textures and no Alembic export.
- Max stretch error is a local short-edge artifact on seams/caps; check the mean.
- macOS release binaries are not signed or notarised.

## [0.2.0] - 2026-12-17

First desktop release: native Rust + wgpu editor, avatar cloth simulation, T-shirt example, headless 3D rendering, and extended CLI/MCP tools.

### Added

- `muslin-editor` desktop app (`muslin-app` crate) built with `eframe`/`egui` 0.31.1 and wgpu 24: dark Meridian v1.1 studio UI, bundled Inter and JetBrains Mono fonts, and Lucide icons parsed from inline SVG (no glyph or emoji icons).
- 2D pattern view: draw and edit pieces, line and cubic Bezier outlines, seam lines, darts, grain lines, and internal guide lines; select and drag points, add/remove points, convert segments, zoom/pan, undo/redo, add rectangular pieces, and add sewing relations.
- 3D viewport (`muslin-render` crate): avatar mannequin, cloth mesh, PBR-ish fabric shading, studio floor and grid, orbit camera, and offscreen RGBA8 rendering with PNG readback.
- Worker-thread simulation in the app with progress frames, cancellation, and timeline playback (play/pause, frame step, scrub).
- Avatar mannequin and body collision in `muslin-core` (`avatar` module, `SimConfig::avatar`), torso wrap, arm placement, and 5 mm inflated collision body.
- Built-in `tshirt` template: four pieces (`front`, `back`, `sleeve_right`, `sleeve_left`) and ten sewing relations; the app opens with it and simulates it on the avatar automatically. Added `examples/tshirt.muslin`.
- Pattern editing API in `muslin-core::edit` and CLI commands `add-piece`, `rename-piece`, `set-point`, `add-point`, `remove-point`, `set-segment`, `add-seam`, `add-internal-line`, and `add-sewing`.
- CLI `new --template tshirt`, `simulate --avatar`, and `render-3d` (headless wgpu PNG with camera and avatar/floor toggles).
- MCP tools `edit_piece` and `render_viewport`; `create_pattern` accepts `tshirt`; `run_simulation` accepts `avatar`. The server now exposes 12 tools.
- Simulation frames for timeline playback (`simulate_with_frames`).
- Headless app screenshot path (`muslin-editor --screenshot ... --mode studio|3d|2d`) that runs the real UI through offscreen `egui_wgpu` rendering without a display server.
- Real showcase images in `assets/showcase/`: `editor-studio.png`, `editor-3d.png`, `editor-2d.png`, `tshirt-avatar.png`, `tshirt-side.png`.
- Tests for the new CLI commands, avatar simulation, `edit_piece`, `render_viewport`, and T-shirt workflow.
- Meridian v1.1 brand reconciliation in `docs/BRAND.md` and `crates/muslin-app/src/theme.rs`.
- CI installs Mesa lavapipe on Ubuntu and runs a headless 3D render and screenshot smoke test; release workflow builds and packages both `muslin` and `muslin-editor`.

### Changed

- Workspace version is 0.2.0; workspace members are `muslin-core`, `muslin-mcp`, `muslin-cli`, `muslin-render`, and `muslin-app`.
- `set_outline_point` now keeps a closed outline valid when its closing vertex is moved.
- SVG preview footer now reads `HEADLESS RENDER / v<version>` instead of `NO GUI IN v0.1.0`.
- Release archives now include `muslin`, `muslin-editor`, `README.md`, `LICENSE`, and `examples/tshirt.muslin`.
- README and docs updated for the desktop app, avatar, T-shirt, new CLI/MCP tools, and measured v0.2.0 performance.

### Known limitations

- The windowed app was verified through its headless screenshot path on software Vulkan (llvmpipe); live window interaction was not manually tested on a display in the cloud VM.
- No self-collision, layering, wind, pressure, calibrated fabric presets, body sizes/poses, tacks, or pleats.
- Internal lines, darts, and grain lines are editable and drawn but do not cut cloth or drive the solver.
- T-shirt max stretch error is 65.968% on short sleeve-cap edges (mean 0.938%); see `docs/DECISIONS.md` D-22.
- CLI lacks `remove-seam`, `remove-internal-line`, and piece deletion; batch lacks `avatar` and `render3d`.
- No retopology, UV unwrap, FBX/glTF, or AI workflow.
- macOS release binaries are not signed or notarised.

## [0.1.0] - 2026-12-17

First public release: a headless foundation. There is no GUI in this version.

### Added

- Cargo workspace with `muslin-core` (library), `muslin-mcp` (library), and `muslin-cli` (binary `muslin`), all version 0.1.0.
- Pattern data model: pieces, closed line/cubic Bezier outlines, seam lines made from contiguous outline segments, internal lines (guide, dart, grain line), sewing relations with `reverse_b`, pin groups (seam or nearest point), and strict validation.
- `.muslin` JSON schema version 1 in millimetres, pretty-printed with stable ordering and strict field checks.
- Built-in templates: `drape` (two 300 x 500 mm panels sewn along a centre seam, pinned along both top edges) and `panel` (one 300 x 400 mm panel pinned along its top edge).
- Cloth meshing: adaptive cubic flattening, boundary arc-length resampling, interior lattice points, constrained Delaunay triangulation via `spade` 2.15, stretch edge extraction, opposite-vertex bend pairs, zero-rest stitch pairs from sewing relations, area checks, and pin mapping.
- Deterministic position-based cloth solver: stretch, bend, stitch, gravity, drag, hard pins, ground plane collision, and tangential ground friction. No GPU or system libraries required.
- Simulation result JSON (schema version 1) with final positions, triangles, piece ranges, sewing reports, config, and deterministic metrics (ground contact, bounds, mean drop, stretch error, stitch gap, max speed, kinetic energy).
- Wavefront OBJ export with metres, Y up, area-weighted vertex normals, and one group per piece.
- Headless software SVG preview with orthographic projection, two-sided flat shading, floor grid, dark studio background, and labels. Clearly not a GUI screenshot or PBR renderer.
- `muslin` CLI: `new`, `open`, `simulate`, `export`, `render`, `batch`, and `mcp`, with helpful errors and nonzero exit codes on failure.
- Batch script runner with quoted tokens, comments, seven commands, and stop-on-first-error reporting.
- Built-in MCP server over newline-delimited JSON-RPC 2.0 on stdio. Supports protocol versions `2025-06-18`, `2025-03-26`, and `2024-11-05`; implements `initialize`, `ping`, `tools/list`, and `tools/call`.
- Ten MCP tools: `get_state`, `create_pattern`, `open_pattern`, `save_pattern`, `get_pattern`, `add_panel`, `add_sewing`, `run_simulation`, `export_obj`, `render_preview`. Editing after a simulation marks it stale; exports report staleness.
- Tests across the workspace: core pattern, geometry, meshing, solver, export, determinism; MCP protocol, tool flow, errors, stdio stream; CLI end-to-end pipeline, batch, deterministic result files, and a real MCP subprocess session.
- Documentation: README, [SPEC](SPEC.md), [CLI](CLI.md), [MCP](MCP.md), [ROADMAP](ROADMAP.md), [DECISIONS](DECISIONS.md), [BRAND](BRAND.md), [PERFORMANCE](PERFORMANCE.md), and [CONTRIBUTING](../CONTRIBUTING.md).
- Meridian fallback brand assets: cloth-on-rail mark, wordmark, and a 1280 x 640 social preview card in dark studio colors. No emoji or glyph icons.
- Examples: committed `.muslin` drape and panel files, a batch script, an MCP client config template, and a quickstart shell script.
- CI workflow: formatting and clippy on Ubuntu; tests and CLI smoke tests on Ubuntu, macOS, and Windows.
- Release workflow: builds native archives for Linux (`linux-x86_64`), macOS (runner architecture in the name), and Windows (`windows-x86_64`), attaches per-archive `.sha256` files, and attaches a combined `SHA256SUMS.txt`.
- Measured local performance log for the release build on the named build VM.

### Known limitations

- No GUI, 2D pattern editor, 3D viewport, avatar, or mannequin.
- No self-collision, body collision, layering, wind, pressure, shear constraint, or calibrated fabric presets.
- No seam-mapping UI, tacks, or pleats. Internal lines are data-only.
- OBJ only (no UVs or materials); SVG preview only (no PNG tool, no PBR).
- No FBX/glTF, retopology, UV unwrap, or AI workflow.
- Solver is PBD with distance constraints, not a validated engineering cloth model.
- Cross-platform determinism is tested behaviorally, not as bit-identical floating-point output across CPU architectures.

[Unreleased]: https://github.com/opencodepers/muslin/compare/v0.3.0...HEAD
[0.3.0]: https://github.com/opencodepers/muslin/releases/tag/v0.3.0
[0.2.0]: https://github.com/opencodepers/muslin/releases/tag/v0.2.0
[0.1.0]: https://github.com/opencodepers/muslin/releases/tag/v0.1.0
