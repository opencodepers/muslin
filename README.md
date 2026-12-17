<p align="center">
  <img src="assets/showcase/design-prompt-draft.png" alt="Muslin editor: Design assistant draft preview of a pleated midi skirt in denim" width="100%">
</p>

<h1 align="center">Muslin</h1>

<p align="center"><strong>Free, open-source 3D clothing design and cloth simulation.</strong><br>
An MIT-licensed alternative to Marvelous Designer and CLO 3D, built in Rust with wgpu.</p>

<p align="center">
  <a href="https://github.com/opencodepers/muslin/actions/workflows/ci.yml"><img src="https://img.shields.io/github/actions/workflow/status/opencodepers/muslin/ci.yml?branch=main&style=flat-square&label=ci&labelColor=0E1013&color=D6A35C" alt="CI status"></a>
  <a href="LICENSE"><img src="https://img.shields.io/badge/license-MIT-D6A35C?style=flat-square&labelColor=0E1013" alt="MIT license"></a>
  <a href="https://github.com/opencodepers/muslin/releases/tag/v0.4.0"><img src="https://img.shields.io/badge/version-v0.4.0-D6A35C?style=flat-square&labelColor=0E1013" alt="Version v0.4.0"></a>
  <img src="https://img.shields.io/badge/rust-1.100.1%20tested-D6A35C?style=flat-square&labelColor=0E1013" alt="Tested with Rust 1.100.1">
</p>

> **v0.4.0 is the AI design workflow release.** Turn a prompt, a structured spec, or an SVG/PNG sketch into validated pattern pieces, weld them with a proposed sewing plan, simulate on the avatar, critique the fit and retry automatically, retopologise with UVs, and export glTF, GLB, and OBJ in one flow. It is an **offline, deterministic design assistant** — a rule-based grammar plus parametric block templates, not a neural network. There is no network, no API key, and no cost per run. CLI, MCP (20 tools), and the editor's new Design assistant panel share the same core code. All v0.3.0 solver, export, and editor features remain.
## Showcase

These are real images from the v0.4.0 app and renderer, not mockups. UI images come from the app's headless screenshot path (`muslin-editor --screenshot ...`), which runs the real egui UI through an offscreen wgpu target on this machine's software Vulkan adapter (llvmpipe). 3D renders come from `muslin render-3d` on the real simulated results. No display server was available in the cloud VM, so the window was not captured from a live desktop session.

### Prompt to pattern to mesh

![Design assistant draft preview for a pleated midi skirt](assets/showcase/design-prompt-draft.png)

*Unaccepted draft preview of `"pleated midi skirt in denim"` in the editor (`muslin-editor --screenshot ... --mode 2d --design-prompt "pleated midi skirt in denim"`). The inspector shows what was understood (garment, length, fit, sleeves, neckline, collar, pleats, fabric, colour), the piece/pleat/seam summary, and the proposed sewing plan; `DESIGN DRAFT` marks that nothing is simulated until **Accept and simulate**. The draft is 8 pleats, two pieces, two equal-length side seams.*

![Simulated pleated skirt on the avatar](assets/showcase/design-prompt-render.png)

*Real wgpu render of the simulated prompt skirt from the accepted flow (`muslin render-3d .../result.json --png design-prompt-render.png --width 1200 --height 1500 --yaw 24 --pitch 8`), 1200 x 1500 on llvmpipe. The default fit loop ran baseline plus two retries (ease 148 -> 160 -> 172 mm); iteration 1 was kept at 74.3/100 (mean strain 2.14% against a 2% heuristic target), with zero body penetration and 100% coverage. The skirt sits at the calves and pools on the floor at 110 steps — a simple parametric block, not a tailored skirt.*

### Sketch to pattern to mesh

![Traced sketch draft in the editor](assets/showcase/design-sketch-draft.png)

*Draft preview of `examples/sketch-dress.png` (`--mode 2d --design-sketch examples/sketch-dress.png`). The PNG silhouette traced to 7 cubic Bezier curves scaled to 291 x 560 mm, with a mirrored back piece and two equal-length side seams proposed; the front and back pieces are shown before acceptance.*

![Simulated sketch dress on the avatar](assets/showcase/design-sketch-render.png)

*Real wgpu render of the simulated sketch dress on the avatar from the accepted sketch flow, 1200 x 1500 on llvmpipe. The baseline scored 80.75/100 (mean strain 0.60%, coverage 95.8%, fit within target) and beat both 2%-longer retries (79.99). The mirrored outline wraps from the shoulders as a simple poncho-like block; tracing is geometric and does not draft a fitted dress.*

### Preserved v0.3.0 scenes

![Layered outfit in the editor](assets/showcase/layered-studio.png)

*Studio view of the layered outfit example (`examples/layered.muslin`): 8 pieces, four layers, 12 mapped seams, 6 pleats, 4 tacks, cotton poplin, 4 m/s wind, 2 m/s gust, 25 Pa pressure on the jacket pieces, rendered after 90 headless steps.*

![Layered outfit rendered from the simulation](assets/showcase/layered-outfit.png)

*Real wgpu render of the same layered simulation from a saved result (`muslin render-3d layered.sim.json --png layered-outfit.png --width 1200 --height 1500 --yaw 26 --pitch 8`), on llvmpipe software Vulkan.*

![T-shirt on the avatar in the editor](assets/showcase/editor-studio.png)

*T-shirt example in the editor; the built-in T-shirt still opens and simulates on the avatar.*

![3D viewport of the T-shirt](assets/showcase/editor-3d.png)

*3D view mode: avatar mannequin, shaded cloth, orbit camera, and timeline.*

![2D pattern view](assets/showcase/editor-2d.png)

*2D pattern view: T-shirt pieces with Bezier outlines, seam lines, grain lines, darts, seam mapping, and the inspector.*

![T-shirt on the avatar, rendered from the simulation](assets/showcase/tshirt-avatar.png)

*Real wgpu render from the saved T-shirt simulation (`--yaw 24 --pitch 7 --distance 3.55`), 1200 x 1500, on llvmpipe software Vulkan.*

![T-shirt side view](assets/showcase/tshirt-side.png)

*Side view of the same simulated T-shirt on the avatar (`--yaw=-65`).*

## What works in v0.4.0

- **Design assistant** (`muslin-core::design`, `sketch`, `sewing`, `fit`, `patch`, `pipeline`):
  - **Prompt to pattern:** deterministic grammar with synonyms for garment type (T-shirt, shirt, dress A-line/fitted, skirt straight/A-line/pleated, trousers, hoodie, jacket, coat), length, fit, sleeves, neckline, collar, pleats, fabric, and colour. It prints what it understood (prompt/inferred/spec per field), assumptions, and unrecognised words; prompts without a supported garment are rejected. Structured garment specs can be passed instead through CLI `--spec` or MCP `design_from_spec`.
  - **Sketch to pattern:** SVG paths/shapes and PNG rasters (built-in decoder, threshold + Sobel edge detection, contour following, simplification, cubic Bezier fitting) become a closed validated piece scaled to 560 mm by default, with a mirrored back piece and sewing proposal. Samples: `examples/sketch-dress.svg` and `examples/sketch-dress.png`. How to draw one: [docs/AI.md](docs/AI.md).
  - **Review gate and sewing plan:** label/side/length seam matching with armhole-cap, side, shoulder, underarm, outseam and leg-tube rules, a length-mismatch report, unpaired seams and open edges listed separately. CLI previews by default and requires `--accept`/`--apply`; the editor shows a Design assistant draft panel with **Accept and simulate**, **Edit first**, and **Discard**; MCP keeps drafts separate until `accept_design`.
  - **Validation and repair:** every draft, accepted pattern, and iteration candidate runs core validation; invalid pieces or references are dropped and recorded, never emitted.
  - **Simulate, critique, retry:** measures cloth strain (mean/max), body penetration and gap, same-piece collision pairs, stitch gap, ground contact, and silhouette coverage; scores 0-100; adjusts ease (0..420 mm) and length scale (0.75..1.35) with a recorded reason; default 2 retries (max 4), keeps the best score (ties keep the earlier run), and records every iteration. Fit scoring is a transparent heuristic, not a tailoring standard.
  - **End to end:** `muslin design-to-mesh` / MCP `simulate_design` + `export_mesh` / the editor panel produce validated pattern, simulation, report, SVG preview, triangle OBJ, retopo OBJ with UVs, glTF, and GLB (plus animation cache with frames).
- **CLI, MCP, and editor parity:** `muslin design`, `muslin sketch`, `muslin sewing-proposal`, `muslin design-to-mesh`; 20 MCP tools (7 new design tools); editor Design assistant panel and headless `--design-prompt` / `--design-sketch` screenshot flags.
- **All v0.3.0 features remain:** spatial-hash self-collision with layer ordering and cloth friction, eight fabric presets, wind/gusts, pressure, tacks, pleats, solver-driven internal lines/darts, avatar S/M/L and four poses, glTF/GLB/OBJ-frame/animation-cache/retopo+UV exports, layered showcase, and the physics inspector.
- **Docs and examples:** [docs/AI.md](docs/AI.md) covers what the assistant does and cannot do, the grammar and spec values, sketch drawing, fit rules, data handling (nothing leaves the machine), and the offline/no-AI path; [examples/README.md](examples/README.md) documents prompt, sketch, and spec runs; four new showcase renders are in `assets/showcase/`.
- **Tests:** prompt parsing for all garments/attributes, prompt rejection, validation/repair, SVG/PNG sketch tracing, sewing proposal and mismatches, full prompt and sketch pipelines with determinism, CLI preview/accept/reject/spec/sketch/full-flow tests, MCP draft/review/accept/simulate/export tests.

## What the assistant and UI cannot do in v0.4.0

Say it plainly; use the CLI or MCP for what the UI lacks, and edit drafts before relying on them:

- **It is not a neural model or LLM.** It is a rule-based grammar plus parametric blocks; arbitrary prose is rejected or falls back to defaults with ignored words listed. It cannot invent new garment types.
- **The generated blocks are simple garment studies**, not tailored production patterns: no darts, grading, lining, closures, pockets, or fitted sleeve shaping. The prompt skirt pools at the floor and the sketch dress wraps as a simple poncho-like block (see the showcase images).
- **Sketch tracing is geometric and single-contour.** It does not interpret sleeves, darts, seams, pockets, or multiple pieces; PNG needs a plain background and one dark silhouette/outline; the back piece is a mirror.
- **Sewing matching is a greedy label/side/length heuristic.** Arbitrary seam names are reported as unpaired, not guessed.
- **Fit critique is a heuristic.** The score weights and thresholds are not validated fit standards, the loop changes only ease and length, and the collision metric is a particle-pair proxy. On the tested prompt skirt it stops at 74.3/100 because mean strain is 2.14% against a 2% target.
- **Only the existing exports are in the app.** The app modal exports triangle OBJ; glTF, GLB, retopo, frame sequences, and animation cache are CLI/MCP only. The Design panel reviews a draft and relies on the canvas tools after **Edit first** for edits; there are no form editors for parsed spec fields.
- **Wind direction in the app is an azimuth slider**; one fabric per simulation; pressure is all or selected piece; S/M/L and four poses only; tacks/pleats are entered by coordinates; no seam-length mismatch hints on manual seams, no multi-select, copy/paste, rulers, snapping, or dirty-state prompt.
- **Retopology is automatic pairing plus shelf-packed UVs**, not seam-aware unwrap or decimation; glTF has no materials/textures; colour is recorded in the pattern/report name, not painted on the mesh.
- **Live window interaction was not manually tested** in the cloud VM because there is no display server, including the new Design assistant buttons. UI verification used the headless screenshot path with the real app code and tests.
- Not yet a 60% clone of Marvelous Designer; solver hardening and editor depth are planned for v0.5.0.

## Quick start

Requirements: a stable Rust toolchain (tested with `rustc 1.100.1`). The core, CLI, and MCP server need no GPU or display. The editor and `render-3d` need a Vulkan-capable graphics stack; on Linux without a GPU, install Mesa's lavapipe (`mesa-vulkan-drivers`) and the Vulkan loader (`libvulkan1`). A desktop session also needs the usual X11 or Wayland libraries.

```sh
git clone https://github.com/opencodepers/muslin.git
cd muslin
cargo build --release --locked -p muslin-cli -p muslin-app
./target/release/muslin --version
./target/release/muslin-editor --help
```

Release archives for v0.4.0 are on the [Releases page](https://github.com/opencodepers/muslin/releases/tag/v0.4.0). They contain `muslin`, `muslin-editor`, `README.md`, `LICENSE`, `examples/tshirt.muslin`, `examples/layered.muslin`, `examples/sketch-dress.svg`, `examples/sketch-dress.png`, and `examples/pleated-skirt.spec.json`.

### Design from a prompt or sketch (v0.4.0)

```sh
# Preview what the offline design assistant understood; nothing is written.
./target/release/muslin design "pleated midi skirt in denim"

# Full flow with the default fit loop: prompt -> validated pattern -> sewing ->
# avatar simulation -> critique/retry -> retopo + UVs -> glTF/GLB/OBJ.
./target/release/muslin design-to-mesh "pleated midi skirt in denim" --out-dir skirt-flow --accept

# Same flow from the shipped PNG sketch or structured spec.
./target/release/muslin design-to-mesh --sketch examples/sketch-dress.png --out-dir dress-flow --accept
./target/release/muslin design-to-mesh --spec examples/pleated-skirt.spec.json --out-dir spec-flow --accept

# Review a draft manually and accept it as a pattern.
./target/release/muslin sketch examples/sketch-dress.svg -o dress.muslin --accept
./target/release/muslin sewing-proposal dress.muslin
```

Outputs land in the `--out-dir`: `pattern.muslin`, `result.json`, `report.json`, `preview.svg`, `mesh.obj`, `mesh-retopo.obj`, `mesh.gltf`, `mesh.glb` (and `animation.json` with `--frames`). No network or API key is used. See [docs/AI.md](docs/AI.md) for what it does and cannot do.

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
./target/release/muslin-editor --screenshot design-draft.png --width 1600 --height 1000 --mode 2d \
  --design-prompt "pleated midi skirt in denim"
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

Tools (20): `get_state`, `create_pattern`, `open_pattern`, `save_pattern`, `get_pattern`, `add_panel`, `edit_piece`, `add_sewing`, `run_simulation`, `export_obj`, `export_mesh`, `render_preview`, `render_viewport`, `design_from_prompt`, `design_from_spec`, `design_from_sketch`, `review_design`, `accept_design`, `propose_sewing`, `simulate_design`.

The server supports protocol versions `2025-06-18`, `2025-03-26`, and `2024-11-05` (newline-delimited JSON-RPC 2.0, one message per line). See [docs/MCP.md](docs/MCP.md) for tool schemas, error behavior, and examples.

## Measured on this machine

These are local numbers from small demos, not a benchmark or a cross-machine claim. Measured on **2026-12-17** on a **Freebuff cloud VM, host `w9cpnext4o`** (Ubuntu 24.04.5, Linux 7.0.0-38-generic x86_64): an AMD Ryzen 7 3800X with **2 exposed vCPUs**, **3.8 GiB RAM**, Rust 1.100.1. The v0.4.0 numbers use the **release profile** (`lto = "thin"`, `codegen-units = 1`, `strip = true`) and **llvmpipe (LLVM 17.0.6, 256 bits) software Vulkan** because no GPU is exposed.

| Measurement (v0.4.0, release profile) | Result |
| --- | --- |
| `design-to-mesh "pleated midi skirt in denim" --accept` (defaults: 3 runs, 7 files), 3 runs | 1484 / 1430 / 1488 ms |
| `design-to-mesh --sketch examples/sketch-dress.png --accept` (defaults: 3 runs, 7 files), 3 runs | 414 / 431 / 414 ms |
| `muslin-editor --screenshot ... --mode 2d --design-prompt ...` 1600 x 1000, 3 runs | 68 / 67 / 68 ms |
| `render-3d` prompt skirt result 1200 x 1500 PNG on llvmpipe, 3 runs | 74 / 71 / 71 ms |
| Prompt skirt fit loop (defaults) | iteration 0: 74.25; iteration 1: 74.32 (selected, ease 160 mm); iteration 2: 74.32 (rejected tie); `fit_ok` false (mean strain 2.14% > 2%) |
| Prompt skirt result | 1188 particles, 2184 triangles, 2 pieces, 8 pleats, 2 sewing relations; penetration 0, collisions 0, coverage 100%, mean strain 2.14% / max 42.78%, stitch gap max 0.0 mm |
| Sketch dress fit loop (defaults) | baseline 80.75 (selected, `fit_ok` true); retries length x1.02 score 79.99 and are rejected |
| Sketch dress result | 342 particles, 566 triangles; mean strain 0.60% / max 20.52%, penetration 0, collisions 0, coverage 95.8% |
| Determinism | 3 prompt runs byte-identical (`result.json` SHA-256 `948b9a36...f7bef03f`, `mesh.glb` `9dc87b06...1baf2ce`); 3 sketch runs byte-identical (`result.json` `22d35ad5...6e6ececa8`, `mesh.glb` `d00136c4...2c1886f`) |
| Existing v0.3 scenes | still pass and are unchanged; see [docs/PERFORMANCE.md](docs/PERFORMANCE.md) for v0.3.0 and older numbers |

The fit loop is a deterministic heuristic, not a tailoring standard; see [DECISIONS.md](docs/DECISIONS.md#d-39-fit-critique-and-retry-is-a-transparent-heuristic-over-solver-metrics-not-a-tailoring-standard). Full logs, output sizes, report timings, and older measurements are in [docs/PERFORMANCE.md](docs/PERFORMANCE.md).

## How it fits together

```text
crates/muslin-core   pattern model, validation, templates, design assistant (prompt/sketch/sewing/fit/pipeline), avatar sizes/poses, fabrics, meshing, solver, OBJ/SVG/glTF/GLB/retopo/animation-cache export
crates/muslin-render wgpu 3D viewport renderer (avatar, cloth, floor, camera, PNG readback)
crates/muslin-app    muslin-editor binary: egui UI, 2D pattern canvas, 3D viewport, worker simulation, timeline, physics + design assistant inspector
crates/muslin-mcp    stdio MCP server (JSON-RPC 2.0), state, 20 tools, protocol tests
crates/muslin-cli    muslin binary: new, open, design, sketch, sewing-proposal, design-to-mesh, simulate, export, render, render-3d, pattern edits, batch, mcp
docs/                SPEC, AI, CLI, MCP, FABRIC, ROADMAP, CHANGELOG, DECISIONS, BRAND, PERFORMANCE
examples/            ready-to-run pattern files (tshirt, layered, drape, panel), sample sketches (sketch-dress.svg/png), pleated-skirt.spec.json, batch script, MCP config, quickstart
assets/showcase/     real app screenshots and wgpu viewport renders, including v0.4 design draft/render pairs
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

The snippet is abridged. The full schema, validation rules, mesh algorithm, solver equations, export formats, and v0.3.0/v0.4.0 additions are in [docs/SPEC.md](docs/SPEC.md).

## Roadmap

- **Done, v0.1.0**: foundation, core solver, CLI, MCP server, docs, CI, release pipeline.
- **Done, v0.2.0**: desktop app, 2D pattern editor, 3D wgpu viewport, avatar mannequin and body collision, T-shirt example, sewing UI, timeline playback, headless 3D PNG rendering, real showcase images.
- **Done, v0.3.0**: self-collision, cloth-to-cloth friction, layering, fabric presets, wind/gusts, pressure, tacks, pleats, solver-driven internal lines/darts, avatar S/M/L sizes and poses, glTF/GLB/OBJ frames/animation cache/retopo+UV export, CLI/MCP parity, layered showcase, headless UI for the new physics.
- **Done, v0.4.0**: offline deterministic AI design workflow pulled forward from the old v0.7.0 slot — prompt/spec/sketch to validated pattern, automatic sewing proposal with mismatch report, editor Design assistant review panel, fit critique and ease/length retry loop with recorded iterations, one-command flow to retopo/UV and glTF/GLB/OBJ, 7 new MCP tools, `docs/AI.md`, sample sketch/spec, real showcase renders.
- **Next, v0.5.0** (renumbered from old v0.4.0): solver hardening and editor depth — interactive seam-length mismatch hints, custom avatar measurements/poses, per-piece fabric overrides, drag-editing tacks/pleats, UI export for new formats, regression scene pack and XPBD comparison.
- **v0.6.0** (was v0.5.0): material previews, selection overlays, orthographic toggle.
- **v0.7.0** (was v0.6.0): seam-aware UV unwrap, FBX/import support, toward the 60% core-loop target.

Tick boxes and exit criteria are in [docs/ROADMAP.md](docs/ROADMAP.md). The AI reorder is explained in [docs/DECISIONS.md](docs/DECISIONS.md#d-34-v040-pulls-the-ai-workflow-forward-and-renumbers-the-roadmap).

## Decisions, brand, and status

Cudic was offline during v0.1.0 through v0.4.0, so product and engineering choices were made locally and recorded in [docs/DECISIONS.md](docs/DECISIONS.md). The Meridian v1.1 design system and Lucide-only icon rule are reconciled in [docs/BRAND.md](docs/BRAND.md).

- Changes: [docs/CHANGELOG.md](docs/CHANGELOG.md)
- Design assistant, offline path, and limits: [docs/AI.md](docs/AI.md)
- Fabric values and honesty: [docs/FABRIC.md](docs/FABRIC.md)
- Contributing: [CONTRIBUTING.md](CONTRIBUTING.md)
- License: [MIT](LICENSE), copyright 2026 Cudic (opencodepers)
