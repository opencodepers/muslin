<p align="center">
  <img src="assets/showcase/editor-studio.png" alt="Muslin editor: 2D pattern studio and 3D avatar viewport with the T-shirt example" width="100%">
</p>

<h1 align="center">Muslin</h1>

<p align="center"><strong>Free, open-source 3D clothing design and cloth simulation.</strong><br>
An MIT-licensed alternative to Marvelous Designer and CLO 3D, built in Rust with wgpu.</p>

<p align="center">
  <a href="https://github.com/opencodepers/muslin/actions/workflows/ci.yml"><img src="https://img.shields.io/github/actions/workflow/status/opencodepers/muslin/ci.yml?branch=main&style=flat-square&label=ci&labelColor=0E1013&color=D6A35C" alt="CI status"></a>
  <a href="LICENSE"><img src="https://img.shields.io/badge/license-MIT-D6A35C?style=flat-square&labelColor=0E1013" alt="MIT license"></a>
  <a href="https://github.com/opencodepers/muslin/releases/tag/v0.2.0"><img src="https://img.shields.io/badge/version-v0.2.0-D6A35C?style=flat-square&labelColor=0E1013" alt="Version v0.2.0"></a>
  <img src="https://img.shields.io/badge/rust-1.100.1%20tested-D6A35C?style=flat-square&labelColor=0E1013" alt="Tested with Rust 1.100.1">
</p>

> **v0.2.0 is the first desktop release.** `muslin-editor` is a native Rust + wgpu app with a 2D pattern studio, a 3D avatar viewport, live cloth simulation in a worker thread, seam sewing, and timeline playback. The built-in T-shirt example sews four pattern pieces and drapes them on the mannequin. The CLI and MCP server gained pattern editing, avatar simulation, headless 3D PNG rendering, and OBJ export.

## Showcase

These are real images from the v0.2.0 app and renderer, not mockups:

![Muslin editor studio view](assets/showcase/editor-studio.png)

*Studio view of `muslin-editor` with the built-in T-shirt example after simulation. This image comes from the app's own headless screenshot path (`muslin-editor --screenshot ... --mode studio`), which runs the real egui UI through an offscreen wgpu target on this machine's software Vulkan adapter (llvmpipe). No display server was available in the cloud VM, so the window was not captured from a live desktop session.*

![3D viewport of the T-shirt on the avatar](assets/showcase/editor-3d.png)

*3D view mode of the same app: avatar mannequin, shaded cloth, orbit camera, and timeline. Real app UI rendered through the headless screenshot path.*

![2D pattern view](assets/showcase/editor-2d.png)

*2D pattern view: four T-shirt pieces with Bezier outlines, seam lines, grain lines, darts, selected vertex, and the sewing list.*

![T-shirt on the avatar, rendered from the simulation](assets/showcase/tshirt-avatar.png)

*Real wgpu render from the saved T-shirt simulation (`muslin render-3d ... --yaw 24 --pitch 7 --distance 3.55`), 1200 x 1500, on llvmpipe software Vulkan.*

![T-shirt side view](assets/showcase/tshirt-side.png)

*Side view of the same simulated T-shirt on the avatar (`--yaw=-65`).*

## What works in v0.2.0

- **Desktop app** (`muslin-editor`, crate `muslin-app`): native window via `eframe`/`egui` 0.31 with wgpu 24. Dark Meridian studio UI, Lucide icons drawn from inline SVG, Inter and JetBrains Mono fonts bundled in the app.
- **2D pattern view**: draw and edit pieces, line and cubic Bezier outlines, seam lines, darts, grain lines, and internal guide lines; select and drag points, add and remove points, convert segments, zoom and pan, undo and redo, add rectangular pieces, and add sewing relations.
- **3D viewport**: simple avatar mannequin, cloth garment solved by the existing core solver in a worker thread so the UI stays responsive, orbit camera, PBR-ish fabric shading, studio floor and grid, and timeline playback with play/pause, frame step, and scrubbing.
- **Sewing and avatar**: seam lines map between pieces; the built-in T-shirt template has four pieces (`front`, `back`, `sleeve_right`, `sleeve_left`) and ten sewing relations. The garment wraps around the mannequin, collides with the body, and drapes on the avatar.
- **Working example**: the app opens with the T-shirt on the avatar and runs the simulation automatically. `examples/tshirt.muslin` is the same pattern for the CLI.
- **Headless 3D rendering**: `muslin render-3d` and MCP `render_viewport` render the same viewport renderer to PNG without a display server. wgpu works on software Vulkan (lavapipe) as well as real GPUs.
- **CLI extensions**: `new --template tshirt`, `simulate --avatar`, `render-3d`, and pattern editing commands (`add-piece`, `rename-piece`, `set-point`, `add-point`, `remove-point`, `set-segment`, `add-seam`, `add-internal-line`, `add-sewing`). Existing `new`, `open`, `simulate`, `export`, `render`, `batch`, and `mcp` still work.
- **MCP extensions**: 12 tools now, adding `edit_piece` and `render_viewport`; `create_pattern` accepts `tshirt`; `run_simulation` accepts `avatar`.
- **Core additions**: avatar mannequin and collision, T-shirt template, pattern editing API, and simulation frames for timeline playback.
- **Docs and showcase**: updated CLI, MCP, spec, brand, decisions, roadmap, changelog, performance log, and real showcase images in `assets/showcase/`.

## What v0.2.0 does not include

- No self-collision, layering, wind, pressure, or calibrated fabric presets. Cloth is one layer per piece and can pass through itself when it folds.
- No body sizes, measurement presets, or pose controls. The avatar is one neutral mannequin.
- No tacks or pleats. Internal lines (guides, darts, grain lines) are stored, drawn, and editable, but they do not cut cloth or drive the solver yet.
- No multi-select, copy/paste, rulers, snapping, or dirty-state prompt in the 2D editor. Undo/redo, point editing, piece creation, and sewing mapping are implemented.
- No retopology, UV unwrap, FBX, or glTF export. OBJ and SVG/PNG only.
- No AI workflow or sketch-to-pattern conversion.
- The app window was not manually exercised on a real display in the cloud VM; the UI was verified through its headless screenshot path. See [docs/DECISIONS.md](docs/DECISIONS.md).
- Not yet a 60% clone of Marvelous Designer. v0.2.0 is the tested desktop foundation for that path.

## Quick start

Requirements: a stable Rust toolchain (tested with `rustc 1.100.1`). The core, CLI, and MCP server need no GPU or display. The editor and `render-3d` need a Vulkan-capable graphics stack; on Linux without a GPU, install Mesa's lavapipe (`mesa-vulkan-drivers`) and the Vulkan loader (`libvulkan1`). A desktop session also needs the usual X11 or Wayland libraries.

```sh
git clone https://github.com/opencodepers/muslin.git
cd muslin
cargo build --release --locked -p muslin-cli -p muslin-app
./target/release/muslin --version
./target/release/muslin-editor --help
```

Release archives for v0.2.0 are on the [Releases page](https://github.com/opencodepers/muslin/releases/tag/v0.2.0). They contain `muslin`, `muslin-editor`, `README.md`, `LICENSE`, and `examples/tshirt.muslin`.

### Open the desktop app

```sh
./target/release/muslin-editor
# or open a specific pattern
./target/release/muslin-editor examples/tshirt.muslin
```

The app starts with the T-shirt example and runs the avatar simulation in a worker thread. Use the top bar to switch between Studio, 3D, and 2D views, run the simulation, undo/redo, and open/save patterns. The left rail holds the 2D tools; the right inspector lists pieces, sewing relations, and simulation metrics.

Headless screenshot path (no display server needed; runs the real UI code through offscreen wgpu):

```sh
./target/release/muslin-editor --screenshot editor.png --width 1600 --height 1000 --mode studio
# modes: studio | 3d | 2d; optional --frame last|mid|first, --yaw, --pitch, --distance, --pattern
```

### T-shirt on the avatar from the CLI

```sh
# 1. Create the T-shirt pattern
./target/release/muslin new tshirt.muslin --template tshirt

# 2. Simulate on the avatar and save the result + OBJ
./target/release/muslin simulate tshirt.muslin --avatar --steps 240 --spacing 25 \
  --iterations 12 --save-result tshirt.sim.json --obj tshirt.obj

# 3. Render the 3D viewport headlessly to PNG (no display server)
./target/release/muslin render-3d tshirt.sim.json --png tshirt.png \
  --width 1200 --height 1500 --yaw 24 --pitch 7 --distance 3.55
```

### Create, drape, and export (v0.1 workflow still works)

```sh
./target/release/muslin new drape.muslin --name "My first drape"
./target/release/muslin open drape.muslin
./target/release/muslin simulate drape.muslin --steps 180 --spacing 25 \
  --save-result drape.sim.json --summary drape.summary.json --obj drape.obj --preview drape.svg
./target/release/muslin export drape.sim.json --obj drape-export.obj
./target/release/muslin render drape.sim.json --svg drape-render.svg --width 1200 --height 800
```

Run the committed example batch from the repository root:

```sh
./target/release/muslin batch examples/batch.muslin-script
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

Tools (12): `get_state`, `create_pattern`, `open_pattern`, `save_pattern`, `get_pattern`, `add_panel`, `edit_piece`, `add_sewing`, `run_simulation`, `export_obj`, `render_preview`, `render_viewport`.

The server supports protocol versions `2025-06-18`, `2025-03-26`, and `2024-11-05` (newline-delimited JSON-RPC 2.0, one message per line). See [docs/MCP.md](docs/MCP.md) for tool schemas, error behavior, and examples.

## Measured on this machine

These are local numbers from small demos, not a benchmark or a cross-machine claim. Measured on **2026-12-17** on a **Freebuff cloud VM, host `w9cpnext4o`** (Ubuntu 24.04.5, Linux 7.0.0-38-generic x86_64): an AMD Ryzen 7 3800X with **2 exposed vCPUs**, **3.8 GiB RAM**, Rust 1.100.1. The v0.2.0 graphics numbers use **llvmpipe (LLVM 17.0.6, 256 bits) software Vulkan** because no GPU is exposed; the v0.2.0 timings below are from the **dev profile** (`debug = 0`, unoptimized).

| Measurement (v0.2.0, dev profile) | Result |
| --- | --- |
| T-shirt avatar simulation, 240 steps, 25 mm spacing, 12 iterations, 3 runs | 6376 / 6654 / 6828 ms |
| `render-3d` 1200 x 1500 PNG on llvmpipe, 3 runs | 354 / 368 / 316 ms |
| `muslin-editor --screenshot` 1600 x 1000 studio (includes synchronous 240-step simulation), 3 runs | 6856 / 6958 / 7557 ms |
| T-shirt result | 1410 particles, 2518 triangles, 115.0 g; stitch gap max 0.650 mm / mean 0.031 mm; stretch mean 0.938% / max 65.968% |
| Determinism | all three T-shirt result JSON files byte-identical (SHA-256 `a0e67a4f9ea3fe043640577fd9396d44a08ed82e5d3d8c69eb2fc0b7baaa2891`) |

The v0.1.0 release-build drape numbers are kept in [docs/PERFORMANCE.md](docs/PERFORMANCE.md): median solver time 125.3 ms on the same VM. Full raw runs and commands: [docs/PERFORMANCE.md](docs/PERFORMANCE.md).

## How it fits together

```text
crates/muslin-core   pattern model, validation, templates (drape, panel, tshirt), avatar, meshing, solver, OBJ + SVG export
crates/muslin-render wgpu 3D viewport renderer (avatar, cloth, floor, camera, PNG readback)
crates/muslin-app    muslin-editor binary: egui UI, 2D pattern canvas, 3D viewport, worker simulation, timeline
crates/muslin-mcp    stdio MCP server (JSON-RPC 2.0), state, 12 tools, protocol tests
crates/muslin-cli    muslin binary: new, open, simulate, export, render, render-3d, pattern edits, batch, mcp
docs/                SPEC, CLI, MCP, ROADMAP, CHANGELOG, DECISIONS, BRAND, PERFORMANCE
examples/            ready-to-run pattern files (including tshirt.muslin), batch script, MCP config, quickstart
assets/showcase/     real app screenshots and wgpu viewport renders
assets/brand/        legacy v0.1 brand assets (see docs/BRAND.md)
scripts/             release packaging helpers
```

Dependencies are deliberately small: `serde`/`serde_json` for files, `spade` for constrained Delaunay triangulation, `thiserror` in core, `clap` and `anyhow` in the CLI, `wgpu` 24 + `png` + `pollster` in the renderer, and `eframe`/`egui` 0.31 in the app. There is no async runtime.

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

The snippet is abridged. The full schema, validation rules, mesh algorithm, solver equations, and v0.2.0 additions are in [docs/SPEC.md](docs/SPEC.md).

## Roadmap

- **Done, v0.1.0**: foundation, core solver, CLI, MCP server, docs, CI, release pipeline.
- **Done, v0.2.0**: desktop app (`muslin-editor`), 2D pattern editor, 3D wgpu viewport, avatar mannequin and body collision, T-shirt example, sewing UI, timeline playback, headless 3D PNG rendering, CLI/MCP extensions, real showcase images.
- **Next, v0.3**: tacks, pleats, body sizes and poses, darts as cloth features, interactive seam-length mismatch hints.
- **v0.4**: self-collision, layering, fabric presets, wind/pressure, solver hardening.
- **v0.5**: deeper 3D studio: material previews, selection overlays, orthographic toggle, more timeline controls.
- **v0.6**: retopology, UVs, FBX/glTF export and import.
- **v0.7+**: AI sketch/text-to-pattern workflow and MCP/CLI coverage for every feature, toward the 60% core-loop target and beyond.

Tick boxes and exit criteria are in [docs/ROADMAP.md](docs/ROADMAP.md).

## Decisions, brand, and status

Cudic was offline during v0.1.0 and v0.2.0, so product and engineering choices were made locally and recorded in [docs/DECISIONS.md](docs/DECISIONS.md). The Meridian v1.1 design system (`DESIGN.md`) was available for v0.2.0; the app tokens, mark, typography, and Lucide-only icon rule are reconciled with it in [docs/BRAND.md](docs/BRAND.md).

- Changes: [docs/CHANGELOG.md](docs/CHANGELOG.md)
- Contributing: [CONTRIBUTING.md](CONTRIBUTING.md)
- License: [MIT](LICENSE), copyright 2026 Cudic (opencodepers)
