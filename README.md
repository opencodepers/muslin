<p align="center">
  <img src="assets/showcase/layered-studio.png" alt="Muslin editor: 2D pattern studio and 3D avatar viewport with the layered outfit scene" width="100%">
</p>

<h1 align="center">Muslin</h1>

<p align="center"><strong>Free, open-source 3D clothing design and cloth simulation.</strong><br>
An MIT-licensed alternative to Marvelous Designer and CLO 3D, built in Rust with wgpu.</p>

<p align="center">
  <a href="https://github.com/opencodepers/muslin/actions/workflows/ci.yml"><img src="https://img.shields.io/github/actions/workflow/status/opencodepers/muslin/ci.yml?branch=main&style=flat-square&label=ci&labelColor=0E1013&color=D6A35C" alt="CI status"></a>
  <a href="LICENSE"><img src="https://img.shields.io/badge/license-MIT-D6A35C?style=flat-square&labelColor=0E1013" alt="MIT license"></a>
  <a href="https://github.com/opencodepers/muslin/releases/tag/v0.3.0"><img src="https://img.shields.io/badge/version-v0.3.0-D6A35C?style=flat-square&labelColor=0E1013" alt="Version v0.3.0"></a>
  <img src="https://img.shields.io/badge/rust-1.100.1%20tested-D6A35C?style=flat-square&labelColor=0E1013" alt="Tested with Rust 1.100.1">
</p>

> **v0.3.0 is the solver-depth and export release.** The solver now has spatial-hash self-collision with cloth-to-cloth friction, layer ordering, eight fabric presets, wind and gusts, pressure inflation/deflation, tacks, pleats, and internal lines and darts that drive the cloth. The avatar has S/M/L size presets with a measurement readout and A-pose, T-pose, arms-down, and sitting poses. Exports now include glTF 2.0, GLB (with UVs, per-piece colors, and baked morph-target animation), OBJ per frame, a documented JSON animation cache, and a quad retopology OBJ with a UV layout. The editor exposes fabrics, wind, pressure, layers, tacks, pleats, and body presets, and the CLI/MCP gaps from v0.2.0 are closed.

## Showcase

These are real images from the v0.3.0 app and renderer, not mockups. All UI images come from the app's own headless screenshot path (`muslin-editor --screenshot ...`), which runs the real egui UI through an offscreen wgpu target on this machine's software Vulkan adapter (llvmpipe). No display server was available in the cloud VM, so the window was not captured from a live desktop session.

![Layered outfit in the editor](assets/showcase/layered-studio.png)

*Studio view of the layered outfit example (`examples/layered.muslin`): 8 pieces, four layers, 12 mapped seams, 6 pleats, 4 tacks, cotton poplin, 4 m/s wind, 2 m/s gust, 25 Pa pressure on the jacket pieces, rendered after 90 headless steps. The right inspector shows the pieces with their layer numbers, the 12 seams, and the new Physics controls.*

![Layered outfit rendered from the simulation](assets/showcase/layered-outfit.png)

*Real wgpu render of the same layered simulation from a saved result (`muslin render-3d layered.sim.json --png layered-outfit.png --width 1200 --height 1500 --yaw 26 --pitch 8`). Tan jacket (layer 2) sits outside the shirt and pleated skirt (layer 1); the collar band is layer 3. Rendered on llvmpipe software Vulkan.*

![T-shirt on the avatar in the v0.3.0 editor](assets/showcase/editor-studio.png)

*T-shirt example in the v0.3.0 editor; the built-in T-shirt still opens and simulates on the avatar with self-collision enabled by default.*

![3D viewport of the T-shirt](assets/showcase/editor-3d.png)

*3D view mode: avatar mannequin, shaded cloth, orbit camera, and timeline. Real app UI rendered through the headless screenshot path.*

![2D pattern view](assets/showcase/editor-2d.png)

*2D pattern view: T-shirt pieces with Bezier outlines, seam lines, grain lines, darts, seam mapping, and the inspector.*

![T-shirt on the avatar, rendered from the simulation](assets/showcase/tshirt-avatar.png)

*Real wgpu render from the saved v0.3.0 T-shirt simulation (`muslin render-3d ... --yaw 24 --pitch 7 --distance 3.55`), 1200 x 1500, on llvmpipe software Vulkan.*

![T-shirt side view](assets/showcase/tshirt-side.png)

*Side view of the same simulated T-shirt on the avatar (`--yaw=-65`).*

## What works in v0.3.0

- **Solver depth** (`muslin-core`):
  - Spatial-hash self-collision with a deterministic 27-cell neighbour lookup. It excludes 1-ring neighbours, seam-adjacent pairs, stitch pairs, tack pairs, and pieces joined by sewing. Layer order is respected: the outer layer moves 15% and the inner layer 85% of a correction, with target separation `margin + thickness + layer_gap * layer_difference`.
  - Cloth-to-cloth tangential friction in self-collision contacts, so an outer layer rests on an inner layer instead of sliding down it.
  - Layer order on every piece (`layer`, higher is outer). The `layered` template stacks collar (3), jacket (2), skirt (1), shirt (0).
  - Eight fabric presets: cotton poplin, denim, silk, knit jersey, wool, leather, organza, neoprene. Values and measured/tuned status are documented in [docs/FABRIC.md](docs/FABRIC.md).
  - Constant wind plus sinusoidal gusts with a 3D direction (`--wind-speed`, `--wind-direction x,y,z`, `--wind-gust`, `--wind-gust-hz`), using quadratic drag.
  - Pressure (`--pressure` Pa, positive inflates, negative deflates) along cloth normals from the torso axis on the avatar or +Y in flat layouts, optional piece filter (`--pressure-pieces`).
  - Tacks pin a point on one piece to a point or a line segment on another piece; pleats fold cloth along a line with a width and depth.
  - Internal lines and darts drive the solver: darts become fold/crease constraints, guides become crease lines, grainlines set the shear bias orientation.
  - Avatar S/M/L size presets with height/chest/waist/hip readout in the editor and four poses: A-pose, T-pose, arms down, sitting. The collision body and visible mannequin use the same size and pose.
  - Stretch, bend, shear, crease, stitch, and tack constraints are solved with substeps and constraint iterations.
- **Exports** (`muslin-core::gltf`, `retopo`, `export`):
  - glTF 2.0 (`.gltf`, embedded base64 buffer) and binary `.glb` with positions, normals, per-piece vertex colors, UVs when pattern positions are available, and baked morph-target animation with STEP weight animation when frames were captured.
  - OBJ per frame (`--obj-frames DIR`, files `cloth_0000.obj`, ...) and a documented JSON animation cache (`muslin-animation-cache` v1, metres, Y up, frames/triangles/pieces/fps).
  - Retopology OBJ (`--obj-retopo`): pairs adjacent triangles into quads where possible, keeps leftover triangles, computes smooth normals, and packs per-piece shelf UVs from the pattern positions into one atlas. Limits are documented in [docs/SPEC.md](docs/SPEC.md) and [docs/DECISIONS.md](docs/DECISIONS.md#d-29-retopology-and-uv-limits).
  - All formats are wired into `simulate`, `export`, `batch`, and MCP (`export_mesh`).
- **CLI and MCP parity**:
  - CLI commands `remove-piece`, `remove-seam`, `remove-internal-line`, `set-layer`, `add-tack`, `remove-tack`, `add-pleat`, `remove-pleat`.
  - `batch` supports `avatar=true`, all new solver options, glTF/GLB/retopo/frame/cache exports, `render3d`, and `export ... format=obj|retopo|gltf|glb`.
  - MCP now has 13 tools (new `export_mesh`); `run_simulation` accepts fabric, self-collision, layer gap, wind, pressure, body size, body pose, and `frame_stride`; `edit_piece` supports `set_layer`, `remove_piece`, `add_tack`, `remove_tack`, `add_pleat`, `remove_pleat`.
- **Desktop app** (`muslin-editor`):
  - Meridian dark studio UI with Lucide icons only (no emoji or glyph icons).
  - New template button for the layered outfit on the avatar.
  - Inspector exposes fabric preset, wind speed, gust speed, wind direction azimuth, pressure, "pressure on selected piece only", layer gap, body size S/M/L, body pose (A-pose, T-pose, arms down, sitting), and avatar measurements.
  - Piece list shows each piece's layer; layer can be changed; pieces can be removed.
  - Layers/tacks/pleats section lists tacks and pleats, with add and remove actions through modal forms.
  - Playback uses captured simulation frames; the worker-thread simulation and timeline are unchanged from v0.2.0.
  - Headless screenshot flags expose the physics settings too: `--fabric`, `--wind-speed`, `--wind-gust`, `--wind-direction`, `--pressure`, `--pressure-pieces`, `--body-size`, `--body-pose`, `--no-self-collision`, `--layer-gap`, `--steps`.
- **Showcase scene**: `examples/layered.muslin` (layered outfit with pleated skirt, jacket pressure, wind, collar, tacks) plus the preserved T-shirt example, rendered into `assets/showcase/`.
- **Tests**: new unit tests for fabric presets, self-collision and layers, pressure, wind/gust, tacks, pleats/darts/internal lines, avatar sizes/poses, frames, retopology, glTF/GLB, animation cache, OBJ frames, edit actions; new CLI and MCP integration tests for the v0.3.0 features and export formats.

## What the UI cannot do in v0.3.0

Say it plainly; use the CLI or MCP for these:

- **The app exports only triangle OBJ** through its Export modal. glTF, GLB, retopo OBJ, OBJ frame sequences, and the animation cache are CLI/MCP only (`muslin export`, `muslin simulate --gltf/--glb/--obj-retopo/--obj-frames/--animation-cache`, MCP `export_mesh`).
- **Wind direction in the app is an azimuth slider** (0–360° around Y) with no vertical wind component and no numeric x/y/z vector entry. Gust frequency is not in the UI (default 0.8 Hz applies); use CLI/MCP for these.
- **One fabric preset per simulation.** Per-piece material override is not in the UI or CLI; a single preset applies to the whole pattern.
- **Pressure piece selection is limited** to "all pieces" or "selected piece only" in the UI. Arbitrary multi-piece lists (`--pressure-pieces`) are CLI/MCP only.
- **Avatar sizes are presets S/M/L only**, with a measurement readout; there are no editable custom measurements or height input, and no pose blending or custom poses beyond the four presets.
- **No layer reordering by drag**; change a piece's layer with the numeric control. Tacks and pleats are entered as coordinates in modal forms, not dragged in the 2D view.
- **No seam-length mismatch hints**, no multi-select, copy/paste, rulers, snapping, or dirty-state prompt in the 2D editor (same as v0.2.0).
- **Retopology is automatic only**: no interactive retopo editing, no decimation, no unwrap tool, and no UV packing controls.
- **Live window interaction was not manually tested** in the cloud VM because there is no display server. The UI was built and verified through the headless screenshot path with the real app code; windowed interaction still needs manual QA on a desktop.
- Not yet a 60% clone of Marvelous Designer.

## Quick start

Requirements: a stable Rust toolchain (tested with `rustc 1.100.1`). The core, CLI, and MCP server need no GPU or display. The editor and `render-3d` need a Vulkan-capable graphics stack; on Linux without a GPU, install Mesa's lavapipe (`mesa-vulkan-drivers`) and the Vulkan loader (`libvulkan1`). A desktop session also needs the usual X11 or Wayland libraries.

```sh
git clone https://github.com/opencodepers/muslin.git
cd muslin
cargo build --release --locked -p muslin-cli -p muslin-app
./target/release/muslin --version
./target/release/muslin-editor --help
```

Release archives for v0.3.0 are on the [Releases page](https://github.com/opencodepers/muslin/releases/tag/v0.3.0). They contain `muslin`, `muslin-editor`, `README.md`, `LICENSE`, `examples/tshirt.muslin`, and `examples/layered.muslin`.

### Layered outfit showcase from the CLI

```sh
# Simulate the layered outfit with wind, jacket pressure, and frames, and write every export
./target/release/muslin simulate examples/layered.muslin --avatar \
  --steps 90 --spacing 35 --substeps 2 --iterations 8 \
  --fabric cotton-poplin --wind-speed 4 --wind-direction 1,0,0.2 \
  --pressure 25 --pressure-pieces jacket_front,jacket_back \
  --body-size m --body-pose a-pose --frames 15 \
  --save-result layered.sim.json --summary layered.summary.json \
  --obj-retopo layered.retopo.obj --gltf layered.gltf --glb layered.glb \
  --obj-frames frames --animation-cache layered.cache.json

# Render the wgpu viewport headlessly (no display server)
./target/release/muslin render-3d layered.sim.json --png layered.png \
  --width 1200 --height 1500 --yaw 26 --pitch 8

# Re-export any format later from the saved result
./target/release/muslin export layered.sim.json --glb layered.glb \
  --obj-retopo layered.retopo.obj --obj-frames-dir frames \
  --animation-cache layered.cache.json
```

### T-shirt on the avatar from the CLI

```sh
./target/release/muslin new tshirt.muslin --template tshirt
./target/release/muslin simulate tshirt.muslin --avatar --steps 240 --spacing 25 \
  --iterations 12 --save-result tshirt.sim.json --obj tshirt.obj
./target/release/muslin render-3d tshirt.sim.json --png tshirt.png \
  --width 1200 --height 1500 --yaw 24 --pitch 7 --distance 3.55
```

### Open the desktop app

```sh
./target/release/muslin-editor
./target/release/muslin-editor examples/layered.muslin
```

Headless screenshot path (no display server needed; runs the real UI code through offscreen wgpu):

```sh
./target/release/muslin-editor --screenshot editor.png --width 1600 --height 1000 --mode studio
./target/release/muslin-editor --pattern examples/layered.muslin \
  --screenshot layered.png --width 1600 --height 1000 --mode studio --steps 90 \
  --fabric cotton-poplin --wind-speed 4 --wind-gust 2 --wind-direction 78 \
  --pressure 25 --pressure-pieces jacket_front,jacket_back --body-size m --body-pose a-pose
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

Tools (13): `get_state`, `create_pattern`, `open_pattern`, `save_pattern`, `get_pattern`, `add_panel`, `edit_piece`, `add_sewing`, `run_simulation`, `export_obj`, `export_mesh`, `render_preview`, `render_viewport`.

The server supports protocol versions `2025-06-18`, `2025-03-26`, and `2024-11-05` (newline-delimited JSON-RPC 2.0, one message per line). See [docs/MCP.md](docs/MCP.md) for tool schemas, error behavior, and examples.

## Measured on this machine

These are local numbers from small demos, not a benchmark or a cross-machine claim. Measured on **2026-12-17** on a **Freebuff cloud VM, host `w9cpnext4o`** (Ubuntu 24.04.5, Linux 7.0.0-38-generic x86_64): an AMD Ryzen 7 3800X with **2 exposed vCPUs**, **3.8 GiB RAM**, Rust 1.100.1. The v0.3.0 numbers below use the **release profile** (`lto = "thin"`, `codegen-units = 1`, `strip = true`) and **llvmpipe (LLVM 17.0.6, 256 bits) software Vulkan** because no GPU is exposed.

| Measurement (v0.3.0, release profile) | Result |
| --- | --- |
| T-shirt avatar simulation, 240 steps, 25 mm spacing, 12 iterations, 2 substeps, 3 runs | 2041 / 1771 / 2128 ms |
| Layered showcase simulation + all exports, 90 steps, 35 mm, 2 substeps, 8 iterations, 3 runs | 596 / 577 / 570 ms |
| `render-3d` 1200 x 1500 layered PNG on llvmpipe, 3 runs | 107 / 108 / 120 ms |
| `render-3d` 1200 x 1500 T-shirt PNG on llvmpipe, 3 runs | 111 / 108 / 101 ms |
| `muslin-editor --screenshot` 1600 x 1000 studio T-shirt (includes 240-step headless simulation), 3 runs | 2077 / 2087 / 1959 ms |
| `muslin-editor --screenshot` 1600 x 1000 studio layered with physics flags and `--steps 90`, 3 runs | 1706 / 1682 / 1709 ms |
| T-shirt result (v0.3.0) | 1410 particles, 2518 triangles, 115.0 g; 3924 stretch, 1441 shear, 3628 bend, 14 fold, 106 stitch; stitch gap max 1.217 mm / mean 0.078 mm; stretch mean 1.006% / max 74.690%; final max speed 0.042 m/s |
| Layered showcase result | 1644 particles, 2830 triangles, 251.1 g; 4466 stretch, 1631 shear, 4022 bend, 112 fold, 102 stitch, 4 tack; stitch gap max 0.598 mm / mean 0.022 mm; stretch mean 2.288% / max 46.856%; final max speed 0.759 m/s |
| Determinism | three T-shirt result JSON files byte-identical (SHA-256 `6f712e005fa201ebee34533ccf4f240359485db7f73de6b557c9facd744d00ae`); three layered showcase result files byte-identical (SHA-256 `d9518736336451fb17b5a3e04c1d1ca616cacb585d22cb8a89f323dce7e5d245`) |

The T-shirt stretch max is a local artifact on short sleeve-cap edges (see [DECISIONS.md](docs/DECISIONS.md#d-22-stretch-metric-caveat-for-the-t-shirt)); the layered max is also a local short-edge artifact while the mean is 2.288%. v0.2.0 dev-profile numbers are kept in [docs/PERFORMANCE.md](docs/PERFORMANCE.md) for comparison; do not compare release and dev timings as a speedup.

## How it fits together

```text
crates/muslin-core   pattern model, validation, templates (drape, panel, tshirt, layered), avatar sizes/poses, fabrics, meshing, solver, OBJ/SVG/glTF/GLB/retopo/animation-cache export
crates/muslin-render wgpu 3D viewport renderer (avatar, cloth, floor, camera, PNG readback)
crates/muslin-app    muslin-editor binary: egui UI, 2D pattern canvas, 3D viewport, worker simulation, timeline, physics inspector
crates/muslin-mcp    stdio MCP server (JSON-RPC 2.0), state, 13 tools, protocol tests
crates/muslin-cli    muslin binary: new, open, simulate, export, render, render-3d, pattern edits, batch, mcp
docs/                SPEC, CLI, MCP, FABRIC, ROADMAP, CHANGELOG, DECISIONS, BRAND, PERFORMANCE
examples/            ready-to-run pattern files (tshirt.muslin, layered.muslin, drape, panel), batch script, MCP config, quickstart
assets/showcase/     real app screenshots and wgpu viewport renders
scripts/             release packaging helpers
```

Dependencies are deliberately small: `serde`/`serde_json` for files, `spade` for constrained Delaunay triangulation, `thiserror` in core, `clap` and `anyhow` in the CLI, `wgpu` 24 + `png` + `pollster` in the renderer, and `eframe`/`egui` 0.31 in the app. glTF/GLB and retopology are written by project code without new crates. There is no async runtime.

### Pattern file at a glance

`.muslin` files are pretty-printed JSON in millimetres, with `schema_version: 1`. New fields are optional with defaults, so v0.1/v0.2 files still load:

```json
{
  "schema_version": 1,
  "name": "Layered outfit",
  "units": "mm",
  "pieces": [
    {
      "id": "shirt_front",
      "name": "Shirt front",
      "layer": 0,
      "outline": { "start": [-480.0, 0.0], "segments": ["..."], "closed": true },
      "seam_lines": ["..."],
      "internal_lines": ["..."]
    }
  ],
  "sewing": ["..."],
  "pins": [],
  "tacks": [
    {
      "id": "tack-skirt-front-waist",
      "name": "Skirt front waist tack",
      "piece_a": "skirt_front",
      "at_a": [-240.0, 450.0],
      "target": { "kind": "line", "piece": "shirt_front", "start": [-420.0, 430.0], "end": [-60.0, 430.0] }
    }
  ],
  "pleats": [
    {
      "id": "skirt-front-pleat-1",
      "name": "Skirt front pleat 1",
      "piece": "skirt_front",
      "start": [-390.0, -120.0],
      "end": [-390.0, 430.0],
      "width_mm": 64.0,
      "depth_mm": 28.0
    }
  ]
}
```

The snippet is abridged. The full schema, validation rules, mesh algorithm, solver equations, export formats, and v0.3.0 additions are in [docs/SPEC.md](docs/SPEC.md).

## Roadmap

- **Done, v0.1.0**: foundation, core solver, CLI, MCP server, docs, CI, release pipeline.
- **Done, v0.2.0**: desktop app, 2D pattern editor, 3D wgpu viewport, avatar mannequin and body collision, T-shirt example, sewing UI, timeline playback, headless 3D PNG rendering, real showcase images.
- **Done, v0.3.0**: self-collision, cloth-to-cloth friction, layering, fabric presets, wind/gusts, pressure, tacks, pleats, solver-driven internal lines/darts, avatar S/M/L sizes and poses, glTF/GLB/OBJ frames/animation cache/retopo+UV export, CLI/MCP parity and gap fixes, layered showcase, headless UI for the new physics.
- **Next, v0.4**: interactive seam-length mismatch hints, custom avatar measurements/poses, per-piece fabric overrides, drag-editing tacks/pleats, UI export for the new formats, deeper solver hardening and comparison against XPBD.
- **v0.5+**: material previews, selection overlays, orthographic toggle, FBX/import support, AI sketch/text-to-pattern workflow, toward the 60% core-loop target.

Tick boxes and exit criteria are in [docs/ROADMAP.md](docs/ROADMAP.md).

## Decisions, brand, and status

Cudic was offline during v0.1.0, v0.2.0, and v0.3.0, so product and engineering choices were made locally and recorded in [docs/DECISIONS.md](docs/DECISIONS.md). The Meridian v1.1 design system and Lucide-only icon rule are reconciled in [docs/BRAND.md](docs/BRAND.md).

- Changes: [docs/CHANGELOG.md](docs/CHANGELOG.md)
- Fabric values and honesty: [docs/FABRIC.md](docs/FABRIC.md)
- Contributing: [CONTRIBUTING.md](CONTRIBUTING.md)
- License: [MIT](LICENSE), copyright 2026 Cudic (opencodepers)
