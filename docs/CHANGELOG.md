# Changelog

All notable changes to Muslin are documented here. The format follows [Keep a Changelog](https://keepachangelog.com/en/1.1.0/) and the project uses [Semantic Versioning](https://semver.org/).

## [Unreleased]

Nothing yet. See [ROADMAP.md](ROADMAP.md) for planned releases.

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

[Unreleased]: https://github.com/opencodepers/muslin/compare/v0.1.0...HEAD
[0.1.0]: https://github.com/opencodepers/muslin/releases/tag/v0.1.0
