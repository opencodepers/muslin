<p align="center">
  <img src="assets/brand/social-preview.jpg" alt="Muslin: open-source 3D clothing design and cloth simulation" width="100%">
</p>

<h1 align="center">Muslin</h1>

<p align="center"><strong>Free, open-source 3D clothing design and cloth simulation.</strong><br>
An MIT-licensed alternative to Marvelous Designer and CLO 3D, built in Rust with wgpu.</p>

<p align="center">
  <a href="https://github.com/opencodepers/muslin/actions/workflows/ci.yml"><img src="https://img.shields.io/github/actions/workflow/status/opencodepers/muslin/ci.yml?branch=main&style=flat-square&label=ci&labelColor=0E1013&color=D6A35C" alt="CI status"></a>
  <a href="LICENSE"><img src="https://img.shields.io/badge/license-MIT-D6A35C?style=flat-square&labelColor=0E1013" alt="MIT license"></a>
  <a href="https://github.com/opencodepers/muslin/releases/tag/v0.1.0"><img src="https://img.shields.io/badge/version-v0.1.0-D6A35C?style=flat-square&labelColor=0E1013" alt="Version v0.1.0"></a>
  <img src="https://img.shields.io/badge/rust-1.100.1%20tested-D6A35C?style=flat-square&labelColor=0E1013" alt="Tested with Rust 1.100.1">
</p>

> **v0.1.0 is a headless foundation.** There is no GUI yet. Pattern files, a real cloth solver, OBJ export, a software SVG preview, batch scripts, and an MCP server work today. The 2D pattern window, avatar mannequin, PBR viewport, retopology, and AI workflow come later. See [docs/ROADMAP.md](docs/ROADMAP.md).

![Software preview of the two-panel drape](docs/assets/drape-preview.webp)

*Actual CLI output from `examples/two-panel-drape.muslin`: two 300 x 500 mm panels sewn along a centre seam, pinned along their top edges, simulated for 1.50 s. The WebP is a rendering of the SVG preview written by `muslin simulate ... --preview`; the CLI itself outputs SVG. It is not a GUI screenshot, because v0.1.0 has no GUI.*

## What works in v0.1.0

- **Pattern data model** (`muslin-core`): pieces with closed line/cubic Bezier outlines, named seam lines made from outline segments, internal guide/dart/grain lines, sewing relations with direction reversal, pin groups, validation, and a `.muslin` JSON file format in millimetres.
- **Templates**: `drape` (two sewn panels) and `panel` (one pinned panel). `new` writes a ready-to-simulate pattern.
- **Cloth meshing**: resampled Bezier outlines, interior lattice points, constrained Delaunay triangulation, triangle-edge stretch constraints, opposite-vertex bend constraints, and zero-length stitch constraints generated from sewing relations.
- **Cloth solver**: position-based dynamics with stretch, bend, stitch constraints, gravity, drag, hard pins, ground collision, and ground friction. No GPU or system libraries are needed. Runs are deterministic for the same input and build target.
- **CLI** (`muslin`): `new`, `open`, `simulate`, `export`, `render`, `batch`, and `mcp`. It can create a pattern, run a draping simulation headlessly, and write OBJ, SVG, result JSON, and a summary report.
- **Built-in MCP server**: newline-delimited JSON-RPC 2.0 over stdio with 10 tools to query state, create/open/save/read patterns, add panels and sewing relations, run the simulation, export OBJ, and render an SVG preview. See [docs/MCP.md](docs/MCP.md).
- **Docs and examples**: technical spec, CLI reference, MCP guide, roadmap, changelog, performance log, brand guide, and runnable examples.
- **CI and release automation**: tests and lints on Linux, macOS, and Windows; tagged releases build native archives and SHA-256 checksums.

## What v0.1.0 does not include

- No GUI, 2D pattern editor window, or 3D viewport. `wgpu` is the plan for the renderer; no `wgpu` dependency ships in v0.1.0.
- No avatar or mannequin, no body sizes or poses, and no collision against a body. Cloth collides with the ground plane only.
- No self-collision, layering, wind, pressure, or calibrated fabric presets. Cloth is one layer per piece; pieces can pass through themselves when they fold.
- No interactive seam mapping, tacks, or pleats. Sewing is stored in the file and turned into stitch constraints.
- Internal lines (guides, darts, grain lines) are stored and validated, but they do not cut cloth or drive the solver yet.
- No retopology, UV unwrap, FBX, or glTF export. OBJ and SVG only.
- No AI workflow, no sketch-to-pattern conversion, and no full clothing templates yet.
- Not yet a 60% clone of Marvelous Designer. v0.1.0 is the tested foundation for that path.

## Quick start

Requirements: a stable Rust toolchain. The build was tested with `rustc 1.100.1`. You do not need a GPU, windowing libraries, or other system packages.

```sh
git clone https://github.com/opencodepers/muslin.git
cd muslin
cargo build --release --locked -p muslin-cli
./target/release/muslin --version
```

The built binary is `target/release/muslin` (`muslin.exe` on Windows). Release archives for v0.1.0 are on the [Releases page](https://github.com/opencodepers/muslin/releases/tag/v0.1.0).

### Create, drape, and export

```sh
# 1. Create a pattern file
./target/release/muslin new drape.muslin --name "My first drape"

# 2. Inspect it
./target/release/muslin open drape.muslin

# 3. Run a short headless drape and write every output
./target/release/muslin simulate drape.muslin --steps 180 --spacing 25 \
  --save-result drape.sim.json \
  --summary drape.summary.json \
  --obj drape.obj \
  --preview drape.svg

# 4. Export from the saved result (reproduces the same OBJ)
./target/release/muslin export drape.sim.json --obj drape-export.obj

# 5. Render a software SVG preview from the saved result
./target/release/muslin render drape.sim.json --svg drape-render.svg --width 1200 --height 800
```

Run the committed example batch from the repository root:

```sh
./target/release/muslin batch examples/batch.muslin-script
# Outputs: examples/out/drape.sim.json, drape.summary.json, drape.obj, drape.svg, ...
```

For a shot of the default command output:

```text
Simulated 'Two-panel muslin drape': 546 particles, 960 triangles, 45.0 g fabric
Time: 180 steps x 2 substeps x 8 iterations = 1.50 s simulated
Constraints: 1504 stretch, 1372 bend, 21 stitch | pinned particles: 26
Ground contact: 260 particles | mean drop: 16.7 cm | Y range: 0.000..0.220 m
Stretch error: max 0.833% / mean 0.100% | stitch gap: max 0.000 mm / mean 0.000 mm
Final max speed: 0.054 m/s | kinetic energy: 0.0000 J
```

Full command and batch reference: [docs/CLI.md](docs/CLI.md).

## Built-in MCP server

`muslin mcp` starts a Model Context Protocol server on stdin/stdout. `--load <pattern.muslin>` preloads a pattern. Example client config:

```json
{
  "mcpServers": {
    "muslin": {
      "command": "/absolute/path/to/muslin",
      "args": ["mcp", "--load", "/absolute/path/to/pattern.muslin"]
    }
  }
}
```

Tools: `get_state`, `create_pattern`, `open_pattern`, `save_pattern`, `get_pattern`, `add_panel`, `add_sewing`, `run_simulation`, `export_obj`, `render_preview`.

The server supports protocol versions `2025-06-18`, `2025-03-26`, and `2024-11-05` (newline-delimited JSON-RPC 2.0, one message per line). See [docs/MCP.md](docs/MCP.md) for tool schemas, error behavior, and examples.

## Measured on this machine

These are local numbers from one small demo, not a benchmark or a cross-machine claim. Measured on **2026-12-17** on a **Freebuff cloud VM, host `w9cpnext4o`** (Ubuntu 24.04.5, Linux 7.0.0-38-generic x86_64): an AMD Ryzen 7 3800X with **2 exposed vCPUs**, **3.8 GiB RAM**, Rust 1.100.1, release build with thin LTO and one codegen unit.

Workload: `examples/two-panel-drape.muslin`, 180 steps, 25 mm spacing, 1.50 s simulated, writing JSON result + OBJ + SVG + summary. Five sequential runs, timings from the CLI's own `std::time::Instant`:

| Measurement | Result |
| --- | --- |
| Solver time, 5 runs | median **125.3 ms**; range 124.7–130.0 ms |
| Whole command (solver + result JSON + OBJ + SVG), 5 runs | median **127.1 ms**; range 126.6–131.8 ms |
| Mesh and constraints | 546 particles, 960 triangles, 1504 stretch + 1372 bend + 21 stitch constraints |
| Final quality | max stretch error 0.833%, mean 0.100%; max stitch gap 0.000 mm; 260 ground-contact particles |
| Determinism | all five result JSON files were byte-identical (SHA-256 prefix `9fa65e664e4606b5`) |

The timings exclude writing the summary file itself. No CPU pinning was used. This was measured in the cloud VM, not on desktop hardware, and it says nothing about larger garments, memory use, or GUI performance. Full raw runs and commands: [docs/PERFORMANCE.md](docs/PERFORMANCE.md).

## How it fits together

```text
crates/muslin-core   pattern model, validation, templates, meshing, solver, OBJ + SVG export
crates/muslin-mcp    stdio MCP server (JSON-RPC 2.0), state, 10 tools, protocol tests
crates/muslin-cli    muslin binary: new, open, simulate, export, render, batch, mcp
docs/                SPEC, CLI, MCP, ROADMAP, CHANGELOG, DECISIONS, BRAND, PERFORMANCE
examples/            ready-to-run pattern files, batch script, MCP config, quickstart
assets/brand/        Meridian brand mark, wordmark, social preview
scripts/             release packaging helpers
```

Dependencies are deliberately small: `serde`/`serde_json` for files, `spade` for constrained Delaunay triangulation, `thiserror` in core, `clap` and `anyhow` in the CLI. There is no async runtime and no graphics stack yet.

### Pattern file at a glance

`.muslin` files are pretty-printed JSON in millimetres, with `schema_version: 1`:

```json
{
  "schema_version": 1,
  "name": "Two-panel muslin drape",
  "units": "mm",
  "pieces": [
    {
      "id": "front",
      "name": "Front panel",
      "outline": {
        "start": [-300.0, 0.0],
        "segments": [
          { "id": "bottom", "kind": "line", "to": [0.0, 0.0] },
          { "id": "right", "kind": "line", "to": [0.0, 500.0] }
        ],
        "closed": true
      },
      "seam_lines": [
        { "id": "right", "name": "Right side", "segment_ids": ["right"] }
      ]
    }
  ],
  "sewing": [
    {
      "id": "centre-seam",
      "name": "Centre seam",
      "a": { "piece": "front", "seam": "right" },
      "b": { "piece": "back", "seam": "left" },
      "reverse_b": true
    }
  ],
  "pins": [
    { "id": "pin-front-top", "piece": "front", "target": { "kind": "seam", "seam": "top" } }
  ]
}
```

The snippet is abridged. The full schema, validation rules, mesh algorithm, and solver equations are in [docs/SPEC.md](docs/SPEC.md).

## Roadmap

- **Done, v0.1.0**: foundation, core solver, CLI, MCP server, docs, CI, release pipeline.
- **Next, v0.2**: wgpu application shell and 2D pattern editor (draw/edit Bezier outlines, internal lines, darts).
- **v0.3**: sewing UI, tacks, pleats, avatar mannequin with sizes and poses, body collision.
- **v0.4**: self-collision, layering, fabric presets, wind/pressure, solver hardening.
- **v0.5**: wgpu PBR viewport, lighting, camera, timeline playback.
- **v0.6**: retopology, UVs, FBX/glTF export and import.
- **v0.7+**: AI sketch/text-to-pattern workflow and MCP/CLI coverage for every feature, toward the 60% core-loop target and beyond.

Tick boxes and exit criteria are in [docs/ROADMAP.md](docs/ROADMAP.md).

## Decisions, brand, and status

Cudic was offline during this first piece, so product and engineering choices were made locally and recorded in [docs/DECISIONS.md](docs/DECISIONS.md). The Meridian design file referenced in the brief was not present on the build machine; the fallback dark studio palette, logo mark, and usage rules are in [docs/BRAND.md](docs/BRAND.md).

- Changes: [docs/CHANGELOG.md](docs/CHANGELOG.md)
- Contributing: [CONTRIBUTING.md](CONTRIBUTING.md)
- License: [MIT](LICENSE), copyright 2026 Cudic (opencodepers)
