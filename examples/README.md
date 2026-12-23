# Muslin examples

These files work with the v2.0.0 binaries (`muslin` and `muslin-editor`). Run commands from the repository root.

| File | What it is |
| --- | --- |
| `tshirt.muslin` | Four-piece T-shirt (front, back, two sleeves) with ten sewing relations. Simulate with `--avatar` to drape it on the mannequin. |
| `layered.muslin` | Layered outfit for the avatar: shirt (layer 0), pleated skirt (layer 1), shortened jacket (layer 2), collar (layer 3); 8 pieces, 12 sewing relations, 6 pleats, 4 tacks. Used by the v0.3.0 showcase with wind and jacket pressure. |
| `two-panel-drape.muslin` | Two 300 x 500 mm panels sewn along a centre seam. Both top edges are pinned; gravity makes the sewn sheet hang, fold, and pool on the ground. |
| `single-panel.muslin` | One 300 x 400 mm rectangular panel pinned along its top edge. |
| `sketch-dress.svg` | Sample SVG sketch: one closed dress silhouette path on a white background. `muslin sketch examples/sketch-dress.svg` traces it into a two-piece draft. |
| `sketch-dress.png` | Sample PNG sketch: 300 x 500 dark filled dress silhouette on white. Used by the trace and pipeline tests. |
| `sketch-front-back.svg` | Clean 600 x 500 sheet with two closed contours (front and back). `muslin generate-sketch examples/sketch-front-back.svg` traces two sewn pieces and runs the full v2.0.0 pipeline. |
| `pleated-skirt.spec.json` | Structured `GarmentSpec` example for `muslin design --spec` / `muslin design-to-mesh --spec` / MCP `design_from_spec`; matches the prompt `"pleated midi skirt in denim"`. |
| `pleated-skirt.muslin` | Accepted two-piece, eight-pleat midi skirt pattern generated from `pleated-skirt.spec.json`; used by the regression pack. |
| `regression/` | Eight regression scene files (`.scene.json`) plus a README; run `muslin regression --dir examples/regression --runs 2`. |
| `batch.muslin-script` | A full batch: open, simulate, export OBJ, render SVG, print status. |
| `mcp-client-config.json` | Template for an MCP client that starts `muslin mcp --load ...`. Replace the absolute paths. |
| `quickstart.sh` | Shell script that runs the basic create, simulate, export, and render flow into `examples/out/quickstart/`. |

## Run the v0.5.0 regression pack and solver hardening

```sh
# Eight scenes, two runs each; checks deterministic hashes and stability bounds.
./target/release/muslin regression --dir examples/regression --runs 2

# Custom avatar measurements, pose blend, per-piece fabrics, implicit pressure.
./target/release/muslin simulate examples/tshirt.muslin --avatar --fabric organza \
  --steps 40 --spacing 35 --iterations 8 --pressure 6000 --pressure-mode implicit \
  --height-cm 182 --chest-cm 104 --waist-cm 88 --hip-cm 106 \
  --pose-blend a-pose:t-pose:0.45 --summary examples/out/measurements.json
./target/release/muslin simulate examples/layered.muslin --avatar --steps 30 --spacing 40 \
  --fabric wool --piece-fabric shirt_front=silk --piece-fabric shirt_back=silk \
  --piece-fabric skirt_front=denim --piece-fabric skirt_back=denim
```

Headless editor depth demos (real UI through offscreen wgpu; no display server):

```sh
./target/release/muslin-editor --pattern examples/tshirt.muslin --mode 2d \
  --ui-demo mismatch --steps 10 --screenshot examples/out/seam-mismatch.png
./target/release/muslin-editor --pattern examples/tshirt.muslin --mode studio \
  --ui-demo measurements --height-cm 182 --chest-cm 104 --waist-cm 88 --hip-cm 106 \
  --pose-blend a-pose:t-pose:0.45 --steps 20 --screenshot examples/out/measurements.png
./target/release/muslin-editor --pattern examples/tshirt.muslin --mode 3d \
  --ui-demo export-dialog --steps 20 --screenshot examples/out/export-dialog.png
./target/release/muslin-editor --pattern examples/layered.muslin --mode 2d \
  --ui-demo tack-drag --steps 4 --screenshot examples/out/tack-drag.png
./target/release/muslin-editor --pattern examples/layered.muslin --mode 2d \
  --ui-demo pleat-drag --steps 4 --screenshot examples/out/pleat-drag.png

# Headless export from the editor for any supported format.
./target/release/muslin-editor --pattern examples/tshirt.muslin --mode 2d --steps 8 \
  --export-format glb --export-out examples/out/editor.glb \
  --screenshot examples/out/editor-export.png
```

## 3D studio from the CLI (v0.6.0)

```sh
# Simulate the T-shirt, then render a clean studio showcase image.
./target/release/muslin simulate examples/tshirt.muslin --avatar --steps 120 \
  --spacing 30 --iterations 10 --fabric denim --save-result examples/out/tshirt.sim.json
./target/release/muslin render-3d examples/out/tshirt.sim.json --png examples/out/studio-clean.png \
  --width 900 --height 900 --camera-preset three-quarter --lighting studio \
  --background clean --floor-style plain --fabric denim

# Material preview, all overlays, orthographic fit, and a 12-frame turntable.
./target/release/muslin render-3d examples/out/tshirt.sim.json --png examples/out/material-leather.png \
  --width 700 --height 700 --camera-preset three-quarter --distance 2.1 --target-y 1.15 \
  --lighting studio --background clean --floor-style plain --fabric leather
./target/release/muslin render-3d examples/out/tshirt.sim.json --png examples/out/overlays.png \
  --width 900 --height 900 --camera-preset front --overlay all --selected-piece 0
./target/release/muslin render-3d examples/out/tshirt.sim.json --png examples/out/ortho.png \
  --camera-preset side --ortho --fit --lighting neutral --background neutral --floor-style plain
./target/release/muslin render-3d examples/out/tshirt.sim.json --png examples/out/turn.png \
  --width 700 --height 700 --camera-preset three-quarter --lighting studio \
  --background neutral --floor-style grid --turntable 12 --turntable-dir examples/out/turn --turntable-prefix frame

# Headless editor studio state with all overlays and the Studio inspector visible.
./target/release/muslin-editor --pattern examples/tshirt.muslin --mode studio \
  --ui-demo studio-overlays --steps 30 --fabric denim --screenshot examples/out/studio-panel.png
```

## Generate a full garment offline (v2.0.0)

`muslin generate` and `muslin generate-sketch` run the complete offline workflow: pattern pieces, seams, avatar fit simulation, target-edge quad retopology, seam-aware UV unwrap with overlap check, baked fabric-paint texture (plain, stripes, checks, denim twill), and textured OBJ/MTL/PNG, retopo OBJ/MTL/PNG, FBX, glTF, and GLB exports. No network, API key, or runtime model is used; the generator is deterministic and procedural, not neural. See [docs/AI.md](../docs/AI.md) for limits.

```sh
# Prompt in, full garment and 14 output files out.
./target/release/muslin generate "long sleeve wrap dress, relaxed fit, knee length, denim" \
  --texture-pattern denim_twill --out-dir examples/out/dress-generate

# Structured spec.
./target/release/muslin generate --spec examples/pleated-skirt.spec.json \
  --out-dir examples/out/skirt-generate

# Front+back sketch sheet (two closed contours), checks texture.
./target/release/muslin generate-sketch examples/sketch-front-back.svg \
  --texture-pattern checks --out-dir examples/out/sheet-generate

# Open the editor AI Studio, or capture the headless UI state with a step preview.
./target/release/muslin-editor --mode ai
./target/release/muslin-editor --screenshot examples/out/ai-studio.png \
  --mode ai --ui-demo generate --theme light --width 1440 --height 900
```

Each run writes 14 files to `--out-dir` (default `muslin-generate`): `pattern.muslin`, `preview.svg`, `texture.png`, `model.obj`, `model.mtl`, `model_texture.png`, `retopo.obj`, `retopo.mtl`, `retopo_texture.png`, `model.glb`, `model.gltf`, `model.fbx`, `muslin_fabric_texture.png`, and `report.json`. The report lists the eight workflow steps (`input`, `pattern`, `sew`, `simulate`, `retopo`, `uv`, `texture`, `export`), fit data, retopo edge stats, UV islands and overlap check, texture metadata, timings, and output paths.

## Design from a prompt, sketch, or spec (v0.4.0)

These run offline with no API keys. The design assistant is deterministic and rule-based (not a neural model); see [docs/AI.md](../docs/AI.md) for what it understands and its limits.

```sh
# Preview what the prompt parser understood; writes nothing.
./target/release/muslin design "pleated midi skirt in denim"

# Save the validated draft as a pattern, then simulate it however you like.
./target/release/muslin design "pleated midi skirt in denim" -o examples/out/skirt.muslin --accept

# Trace the shipped sketches; preview first, then accept.
./target/release/muslin sketch examples/sketch-dress.png
./target/release/muslin sketch examples/sketch-dress.svg -o examples/out/dress.muslin --accept

# Use a structured garment spec instead of plain text.
./target/release/muslin design --spec examples/pleated-skirt.spec.json -o examples/out/spec-skirt.muslin --accept

# Propose seams on an existing pattern (preview; add --apply to write).
./target/release/muslin sewing-proposal examples/out/skirt.muslin

# One-command flow: prompt/sketch/spec -> pattern -> sew -> avatar fit loop ->
# retopo + UVs -> glTF/GLB/OBJ. Without --accept it only previews.
./target/release/muslin design-to-mesh "pleated midi skirt in denim" --out-dir examples/out/skirt-flow --accept
./target/release/muslin design-to-mesh --sketch examples/sketch-dress.png --out-dir examples/out/dress-flow --accept
./target/release/muslin design-to-mesh --spec examples/pleated-skirt.spec.json --out-dir examples/out/spec-flow --accept

# Render a real viewport PNG from the selected simulation result.
./target/release/muslin render-3d examples/out/skirt-flow/result.json \
  --png examples/out/skirt-flow-render.png --width 1200 --height 1500 --yaw 24 --pitch 8
```

The accepted flow writes `pattern.muslin`, `result.json`, `report.json`, `preview.svg`, `mesh.obj`, `mesh-retopo.obj`, `mesh.gltf`, and `mesh.glb` (plus `animation.json` with `--frames N`). `report.json` records every fit iteration with ease, length, fit score, strain, penetration, collision pairs, coverage, adjustment reason, and selection.

### How to make a sketch

Draw one closed dark garment silhouette on a plain white background, filling most of the canvas, with no text, hatching, dimension lines, or separate pieces. One `<path>` in SVG or a 300 x 500 (or larger) PNG works best. Use `--target-mm` to change the 560 mm longest side and `--no-back` to skip the mirrored back. The shipped samples are `sketch-dress.svg` (single closed SVG path) and `sketch-dress.png` (300 x 500 filled silhouette, 946 bytes). Full guide: [docs/AI.md](../docs/AI.md#how-to-make-a-sketch-that-traces-well).

### In the desktop app

The right inspector starts with **Design assistant**: enter a prompt and/or sketch path, press **Generate draft**, review the understanding and seam report, then **Accept and simulate**, **Edit first**, or **Discard**. Headless screenshot of the review state (no simulation):

```sh
cargo build --release --locked -p muslin-app
./target/release/muslin-editor --screenshot examples/out/design-draft.png --width 1600 --height 1000 \
  --mode 2d --design-prompt "pleated midi skirt in denim"
./target/release/muslin-editor --screenshot examples/out/sketch-draft.png --width 1600 --height 1000 \
  --mode 2d --design-sketch examples/sketch-dress.png
```

## Open the T-shirt in the desktop app

```sh
cargo build --release --locked -p muslin-app
./target/release/muslin-editor examples/tshirt.muslin
```

The app opens with the T-shirt on the avatar and runs the simulation in a worker thread. Headless screenshot (no display server needed):

```sh
./target/release/muslin-editor --screenshot tshirt-editor.png --width 1600 --height 1000 --mode studio
```

## Simulate the layered showcase from the CLI

```sh
./target/release/muslin simulate examples/layered.muslin --avatar \
  --steps 90 --spacing 35 --substeps 2 --iterations 8 \
  --fabric cotton-poplin --wind-speed 4 --wind-direction 1,0,0.2 \
  --pressure 25 --pressure-pieces jacket_front,jacket_back \
  --body-size m --body-pose a-pose --frames 15 \
  --save-result examples/out/layered.sim.json --gltf examples/out/layered.gltf \
  --glb examples/out/layered.glb --obj-retopo examples/out/layered.retopo.obj \
  --obj-frames examples/out/frames --animation-cache examples/out/layered.cache.json
./target/release/muslin render-3d examples/out/layered.sim.json \
  --png examples/out/layered.png --width 1200 --height 1500 --yaw 26 --pitch 8
```

## Simulate and render the T-shirt from the CLI

```sh
cargo build --release --locked -p muslin-cli
./target/release/muslin simulate examples/tshirt.muslin --avatar \
  --steps 240 --spacing 25 --iterations 12 \
  --save-result examples/out/tshirt.sim.json --obj examples/out/tshirt.obj
./target/release/muslin render-3d examples/out/tshirt.sim.json \
  --png examples/out/tshirt.png --width 1200 --height 1500 --yaw 24 --pitch 7 --distance 3.55
```

`render-3d` needs a Vulkan-capable adapter. On Linux without a GPU, install `mesa-vulkan-drivers` and `libvulkan1` (lavapipe). The command works without a display server.

## Run the batch example

```sh
cargo build --release --locked -p muslin-cli
./target/release/muslin batch examples/batch.muslin-script
```

Outputs are written to `examples/out/` (ignored by git):

- `drape.sim.json` - full simulation result, accepted by `muslin export`, `muslin render`, and `muslin render-3d`
- `drape.summary.json` - metrics, sewing stats, output paths, and local wall-clock timings
- `drape.obj` and `drape-export.obj` - the same cloth mesh exported directly and from the saved result
- `drape.svg` and `drape-render.svg` - the same software SVG preview rendered directly and from the saved result

## Run the create-to-render flow

```sh
muslin new out.muslin --name "My drape"
muslin open out.muslin
muslin simulate out.muslin --steps 180 --spacing 25 \
  --save-result out.sim.json --summary out.summary.json --obj out.obj --preview out.svg
muslin export out.sim.json --obj out-export.obj
muslin render out.sim.json --svg out-render.svg --width 1200 --height 800
```

`--steps`, `--spacing`, and the other numeric options are optional; the values above are the defaults.

## Edit a pattern from the CLI

```sh
muslin new edited.muslin --template tshirt
muslin add-piece edited.muslin --id pocket --width 120 --height 140 --x=-600 --y 0
muslin set-point edited.muslin --piece pocket --segment right --field to --x=-580 --y 140
muslin add-point edited.muslin --piece pocket --segment bottom --t 0.5
muslin set-segment edited.muslin --piece pocket --segment top --kind cubic
muslin add-internal-line edited.muslin --piece pocket --id dart1 --kind dart \
  --x1=-540 --y1 20 --x2=-540 --y2 120
muslin add-seam edited.muslin --piece pocket --id top2 --segment top
muslin add-sewing edited.muslin --id pocket-sew --piece-a pocket --seam-a top2 \
  --piece-b front --seam-b side_left --reverse-b
```

Negative numeric values use the `--flag=-value` form. See [docs/CLI.md](../docs/CLI.md) for all commands.

## Try the MCP server

Start the server over stdio (do not expect a banner on stdout):

```sh
./target/release/muslin mcp --load examples/tshirt.muslin
```

Point an MCP client at the absolute path of the binary and pass `["mcp", "--load", "<pattern>"]`.
See [docs/MCP.md](../docs/MCP.md) for the tool reference and a full client config.

## v1.4.0 avatar examples and fabric library

| File | Purpose |
| --- | --- |
| `avatar-body.obj` | Outward-wound OBJ body used for `--avatar-obj`, MCP `avatar_obj`, and tests. |
| `avatar-static.gltf` | Static glTF body with an embedded data-URI buffer for `--avatar-gltf`. |
| `avatar-rigged.glb` | Rigged and animated GLB body with a 2 s `sway` clip for `--avatar-animation` and timeline drape. |

```sh
./target/release/muslin new /tmp/stack.muslin --template stack --force
./target/release/muslin fabric list --search wool
./target/release/muslin fabric show velvet --json
./target/release/muslin simulate examples/tshirt.muslin --avatar-obj examples/avatar-body.obj \
  --steps 40 --spacing 45 --save-result examples/out/avatar-obj.json
./target/release/muslin simulate examples/tshirt.muslin --avatar-gltf examples/avatar-rigged.glb \
  --avatar-animation sway --steps 40 --spacing 45 --save-result examples/out/animated.json
```

Imported avatar triangles must have outward winding (normals point out). Multi-layer collision uses piece `layer` numbers; the `stack` template keeps matched footprints for reliable particle collision.

## v1.5.0 trim, blocks, and ensemble examples

```sh
# Block-based shirt and pleated skirt with zipper, buttons, piping, and waist tacks
./target/release/muslin new /tmp/ensemble.muslin --template ensemble --force
./target/release/muslin list-trims /tmp/ensemble.muslin
./target/release/muslin add-trim /tmp/ensemble.muslin --id hem-piping --kind piping \
  --piece shirt_front --seam hem --spacing 10 --size 7 --material silk
./target/release/muslin move-trim /tmp/ensemble.muslin --id hem-piping --offset 4 --start 10
./target/release/muslin remove-trim /tmp/ensemble.muslin --id hem-piping
# Browse and insert blocks as editable pieces
./target/release/muslin blocks list --kind bodice
./target/release/muslin blocks show --kind skirt --size m
./target/release/muslin add-block /tmp/ensemble.muslin --kind sleeve --size m --x 1500 --y 0
# Knife and box pleats with repeat count
./target/release/muslin add-pleat /tmp/ensemble.muslin --id extra-box --piece skirt_front \
  --start=-275,180 --end=-275,-100 --width 40 --depth 16 --kind box --count 2
# Simulate with trim-aware OBJ/GLB export
./target/release/muslin simulate /tmp/ensemble.muslin --avatar --steps 140 --spacing 24 \
  --save-result /tmp/ensemble.sim.json --obj /tmp/ensemble.obj --glb /tmp/ensemble.glb
```

`--template ensemble` uses the size-M bodice and skirt blocks, box and knife pleats, a centre-front zipper, four leather buttons, silk neckline piping, and two waist tacks. Negative values use the `--flag=-value` form.

## v1.9.0 grading and motion examples

```sh
# Grade the ensemble pattern to XXL and build a six-size graded nest
./target/release/muslin grade table
./target/release/muslin new /tmp/base.muslin --template ensemble --force
./target/release/muslin grade apply /tmp/base.muslin --base m --size xxl --output /tmp/xxl.muslin
./target/release/muslin grade nest /tmp/base.muslin --base m --output /tmp/nest.muslin
# Export a pattern to SVG and DXF (darts and pleats included)
./target/release/muslin export-pattern /tmp/base.muslin --output /tmp/base.svg
./target/release/muslin export-pattern /tmp/base.muslin --output /tmp/base.dxf
# Motion capture: import, retime, blend, and retarget onto a result rig
./target/release/muslin import-motion examples/motion/walk.bvh --speed 1.25 --fps 30
./target/release/muslin retime-motion examples/motion/walk.bvh --speed 1.5 --output /tmp/walk.json
./target/release/muslin blend-motion examples/motion/walk.bvh examples/motion/wave.fbx --weight 0.5 --output /tmp/blend.json
./target/release/muslin simulate examples/tshirt.muslin --avatar --steps 20 --spacing 40 --rig-animation --save-result /tmp/result.json
./target/release/muslin retarget-motion examples/motion/walk.bvh --rig-result /tmp/result.json --rig-output /tmp/result_rig.json --clip-name walk_bvh
```
