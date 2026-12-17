# Changelog

All notable changes to Muslin are recorded here. The format follows Keep a Changelog, and versions use Semantic Versioning. Dates are UTC.

## [Unreleased]

Nothing yet.

## [0.1.0] - 2026-12-17

First public release. A headless foundation: pattern files, a tested cloth solver, a CLI, an MCP server, docs, and release automation. There is no GUI in this version.

### Added

- Cargo workspace under `opencodepers/muslin` with three crates: `muslin-core` (library), `muslin-mcp` (library), `muslin-cli` (binary `muslin`). Rust 2021, `unsafe_code = "forbid"`, version 0.1.0.
- Pattern data model (`muslin-core`):
  - `.muslin` JSON files with `schema_version: 1` and units `mm`, pretty-printed with strict deserialization.
  - Pattern pieces with closed outlines made of line and cubic Bezier segments, each with a stable id.
  - Named seam lines as contiguous chains of outline segments.
  - Internal lines of kind `guide`, `dart`, or `grainline` (stored and validated; not simulated yet).
  - Sewing relations between seams on two pieces, with `reverse_b` to flip the second seam's direction.
  - Pin groups that pin a whole seam line or the nearest particle to a pattern-space point.
  - Strict validation: ids, names, schema/units, finiteness, zero-length segments, closure, polygon simplicity and area, seam continuity, references, duplicate ids, and unknown fields.
  - Pattern summary with counts, area, and bounds.
- Templates (`muslin-core::templates`): `drape` (two 300 x 500 mm panels sewn up the centre with `reverse_b` and both top edges pinned) and `panel` (one 300 x 400 mm pinned panel).
- Cloth meshing (`muslin-core::mesh`):
  - Cubic Bezier flattening with recursive de Casteljau subdivision and a flatness test.
  - Arc-length boundary resampling with at least one boundary particle per segment.
  - Interior lattice points at `spacing_mm`, kept at least 0.4 spacing from boundary edges, with a 4,000,000 point guard.
  - Constrained Delaunay triangulation with `spade` 2.15, centroid-inside filtering, orientation normalization, and an area/usage check.
  - Unique-edge stretch constraints, opposite-vertex bend constraints across shared edges, and stitch constraints from proportional seam sampling.
- Cloth solver (`muslin-core::sim`):
  - Deterministic position-based dynamics with Gauss-Seidel distance projections.
  - Stretch, bend, and stitch constraint lists in fixed order.
  - Gravity, linear drag, hard pins (infinite mass), ground plane collision at `ground_y_m`, and tangential ground friction on velocity reconstruction.
  - Derived piece masses from area and areal density.
  - Configurable `SimConfig` with strict validation and documented defaults: 180 steps, dt 1/120 s, 2 substeps, 8 iterations, 25 mm spacing, 0.2 mm flatten tolerance, 0.22 m drop height, 9.81 m/s gravity, 0.35 friction, 0.8 /s drag, 150 g/m2 density, 1.0 stretch, 0.15 bend.
  - `SimulationResult` JSON with schema version, muslin version, pattern name, config, per-piece ranges, sewing reports, summary, positions in metres, and triangle indices.
  - Deterministic summary metrics: bounds, ground contacts, mean drop, stretch error, stitch gap, max speed, kinetic energy, counts, area, mass.
- Exports (`muslin-core::export`):
  - Wavefront OBJ with positions, smooth vertex normals, `g <piece>` groups, and triangle faces; deterministic output.
  - Headless SVG preview: orthographic camera, two-sided flat shading with specular highlight, piece palette, floor grid, back-to-front triangle order, labels that state it is a software preview with no GUI.
  - OBJ and SVG read from a saved result are byte-identical to those written directly by the simulation.
- CLI (`muslin`):
  - `new`, `open` (text or `--json`), `simulate` (all solver options plus result, summary, OBJ, and preview outputs), `export` (OBJ from result), `render` (SVG from result), `batch`, and `mcp`.
  - Batch runner with comments, quoting, `key=value` options, `new`, `open`, `save`, `simulate`, `export`, `render`, and `status`; stops on the first failing line with the line number and cause.
  - Overwrite protection for `new` unless `--force` is passed.
  - Human-readable errors on stderr and non-zero exit codes.
- Built-in MCP server (`muslin mcp`):
  - Newline-delimited JSON-RPC 2.0 over stdio; protocol versions `2025-06-18`, `2025-03-26`, and `2024-11-05`; `initialize`, `ping`, `tools/list`, `tools/call`.
  - Tools: `get_state`, `create_pattern`, `open_pattern`, `save_pattern`, `get_pattern`, `add_panel`, `add_sewing`, `run_simulation`, `export_obj`, `render_preview`.
  - JSON Schema inputs with `additionalProperties: false`; text plus structured tool results; tool errors as `isError` with readable text; protocol errors with standard JSON-RPC codes.
  - Staleness tracking when a pattern is edited after a simulation.
  - `--load` preloads a pattern before serving; startup errors go to stderr only.
- Documentation:
  - `README.md` with an honest scope statement, quick start, CLI and MCP examples, measured numbers with the machine named, and roadmap summary.
  - `docs/SPEC.md`, `docs/CLI.md`, `docs/MCP.md`, `docs/ROADMAP.md`, `docs/CHANGELOG.md`, `docs/DECISIONS.md`, `docs/BRAND.md`, `docs/PERFORMANCE.md`, and `CONTRIBUTING.md`.
  - `examples/`: `two-panel-drape.muslin`, `single-panel.muslin`, `batch.muslin-script`, `mcp-client-config.json`, `quickstart.sh`, and `examples/README.md`.
- Brand and presentation:
  - `assets/brand/muslin-mark.svg`, `muslin-wordmark.svg`, `social-preview.svg`, and a rendered `social-preview.jpg`; `docs/assets/drape-preview.webp` rendered from the real SVG preview.
  - Meridian fallback palette and usage rules in `docs/BRAND.md`; explicit note that the canonical Meridian file was unavailable on the build machine.
- CI and release automation:
  - `.github/workflows/ci.yml`: format, clippy with warnings denied, and tests on Ubuntu, macOS, and Windows.
  - `.github/workflows/release.yml`: on published release or manual dispatch, builds release binaries on Linux, macOS, and Windows, packages archives with README and LICENSE, writes per-archive `.sha256` files and a combined `SHA256SUMS.txt`, and uploads them to the release.
  - `scripts/package-unix.sh` and `scripts/package-windows.ps1` packaging helpers, with Unix packaging dry-run tested locally.
- Measured release baseline (Freebuff cloud VM host `w9cpnext4o`, 2 exposed vCPUs of an AMD Ryzen 7 3800X, 3.8 GiB RAM, Ubuntu 24.04.5, Rust 1.100.1, 2026-12-17): 180-step two-panel drape at 25 mm spacing, 546 particles, 960 triangles; solver median 125.3 ms and whole command median 127.1 ms over five runs; five result JSON files byte-identical. Details in `docs/PERFORMANCE.md`.

### Changed

- Nothing yet; this is the first release.

### Fixed

- Nothing yet; this is the first release.

### Known limitations

- No GUI, no `wgpu` code, no avatar, no body collision, no self-collision, no layering, no wind/pressure, no fabric presets, no UVs/FBX/glTF, no AI workflow.
- Internal lines, darts, and grain lines are data-only.
- PBD stretch error is measurable under load; see `docs/SPEC.md`.
- macOS and Windows release binaries are built by GitHub Actions and are not locally tested on those platforms.

[Unreleased]: https://github.com/opencodepers/muslin/compare/v0.1.0...HEAD
[0.1.0]: https://github.com/opencodepers/muslin/releases/tag/v0.1.0
