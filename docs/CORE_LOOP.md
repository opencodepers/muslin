# Core loop verification (v1.0.0)

This page records the end-to-end core loop run for v1.0.0. The loop drafts a garment, edits curves, seams, internal lines, pieces, layers, tacks, pleats, and sewing, validates it, saves it to the pattern library, opens it again, sets avatar measurements and pose, simulates, reviews fit, retopologises and decimates, renders, and exports — without editing JSON by hand.

It is covered in three ways:

1. **Automated test:** `crates/muslin-cli/tests/cli.rs::v10_core_loop_without_json_edits_works` runs the CLI, batch, and MCP stdio paths and asserts the outputs.
2. **Script:** `scripts/core-loop.sh` runs the same loop with the release binaries and the headless editor, and writes all outputs to a folder.
3. **Headless editor screenshots:** `muslin-editor --screenshot ... --ui-demo validation|library|save-as|dirty` renders the real egui UI through offscreen wgpu on llvmpipe.

Windowed interaction (live mouse dragging, keyboard shortcuts, clicking modal buttons) was **not** tested: the cloud VM has no display server. The UI logic behind those controls is covered by Rust tests and the headless screenshots.

## Run it

```sh
cargo build --release --locked -p muslin-cli -p muslin-app
./scripts/core-loop.sh /tmp/muslin-core-loop
```

The script needs a Vulkan-capable adapter for `render-3d` and the editor screenshots. On this VM it used Mesa lavapipe (`llvmpipe (LLVM 17.0.6, 256 bits) (Vulkan, Cpu)`).

## What the script does

1. `muslin new tshirt.muslin --template tshirt --name "Core loop tee"`
2. Edits the front bottom segment to a cubic curve and moves both handles; adds and removes a point; adds and removes a guide internal line; adds and removes a seam line; adds a pocket piece, sets its layer, adds and removes a tack, removes the piece; adds and removes a pleat; adds and removes a sewing relation; runs `validate`.
3. Saves the pattern to the library (`library save`), lists it, and opens it again (`library open`).
4. Simulates with custom avatar measurements (172/92/74/98 cm), an A-pose to T-pose blend at 0.2, denim front and knit-jersey back, 10 Pa implicit pressure, PBD solver, and writes result JSON, OBJ, FBX, GLB, mesh report, and SVG preview.
5. Exports retopo OBJ with `--decimate 150` and a mesh report.
6. Renders a 640 x 800 studio PNG.
7. Runs the same edits, validation, library save/list, avatar simulation, and render through a batch script (`batch`).
8. Renders the headless editor in 2D, validation, library, save-as, dirty-prompt, and studio states.

## Recorded output (release binaries, 2026-12-18)

Selected lines from the run; paths shortened to `...`.

```text
== 1. Draft a T-shirt from the built-in template ==
$ muslin new tshirt.muslin --template tshirt --name "Core loop tee"
Created tshirt.muslin from template 'tshirt'
Pattern: Core loop tee (mm)
Pieces: 4 | seam lines: 20 | internal lines: 6 | sewing: 10 | pin groups: 0 | tacks: 0 | pleats: 0
Flattened area: 0.7668 m^2

== 2. Edit curves, points, internal lines, seams, pieces, tacks, pleats, sewing ==
$ muslin set-segment tshirt.muslin --piece front --segment bottom --kind cubic
Set segment 'bottom' on piece 'front' to Cubic
$ muslin set-point tshirt.muslin --piece front --segment bottom --field c1 --x=-320 --y 40
Moved point on piece 'front'
$ muslin set-point tshirt.muslin --piece front --segment bottom --field c2 --x=-160 --y 40
Moved point on piece 'front'
$ muslin add-point tshirt.muslin --piece front --segment side_right --t 0.5
Added point on piece 'front' segment 'side_right' as 'side_right_1'
$ muslin remove-point tshirt.muslin --piece front --segment side_right_1
Removed point at end of segment 'side_right_1' on piece 'front'
$ muslin add-internal-line tshirt.muslin --piece front --id chest-guide --x1=-400 --y1 300 --x2=-80 --y2 300 --kind guide
Added internal line 'chest-guide' on piece 'front'
$ muslin remove-internal-line tshirt.muslin --piece front --line chest-guide
Removed internal line 'chest-guide' from piece 'front'
$ muslin add-seam tshirt.muslin --piece front --id bottom-seam --segment bottom
Added seam 'bottom-seam' on piece 'front'
$ muslin remove-seam tshirt.muslin --piece front --seam bottom-seam
Removed seam 'bottom-seam' from piece 'front'
$ muslin add-piece tshirt.muslin --id pocket --name "Chest pocket" --width 120 --height 140 --x=-700 --y 0
Added piece 'pocket'
$ muslin set-layer tshirt.muslin --piece pocket --layer 1
Set piece 'pocket' to layer 1
$ muslin add-tack tshirt.muslin --id pocket-tack --piece pocket --at=-640,70 --target-piece front --target-point=-640,70
Added tack 'pocket-tack'
$ muslin remove-tack tshirt.muslin --id pocket-tack
Removed tack 'pocket-tack'
$ muslin remove-piece tshirt.muslin --piece pocket
Removed piece 'pocket'
$ muslin add-pleat tshirt.muslin --id test-pleat --piece front --start=-400,100 --end=-400,300 --width 40 --depth 10
Added pleat 'test-pleat'
$ muslin remove-pleat tshirt.muslin --id test-pleat
Removed pleat 'test-pleat'
$ muslin add-sewing tshirt.muslin --id extra --piece-a front --seam-a shoulder_right --piece-b back --seam-b shoulder_right
Added sewing 'extra': front.shoulder_right -> back.shoulder_right
$ muslin remove-sewing tshirt.muslin --id extra
Removed sewing 'extra'
$ muslin validate tshirt.muslin
Valid pattern: tshirt.muslin

== 3. Save to the pattern library and open it again ==
$ muslin library save tshirt.muslin --dir .../library --name "Core loop tee"
Saved library pattern 'Core loop tee' to .../library/core-loop-tee.muslin (15107 bytes)
$ muslin library list --dir .../library
1 pattern(s) in .../library:
  core-loop-tee  "Core loop tee"  4 pieces  10 sewing  15107 bytes
$ muslin library open "Core loop tee" --dir .../library --output reopened.muslin
Opened library pattern 'Core loop tee' and wrote reopened.muslin

== 4. Choose avatar measurements and pose, simulate, review fit, export ==
$ muslin simulate reopened.muslin --avatar --steps 20 --spacing 60 --substeps 1 --iterations 6 \
  --body-size m --body-pose a-pose --height-cm 172 --chest-cm 92 --waist-cm 74 --hip-cm 98 \
  --pose-blend a-pose:t-pose:0.2 --piece-fabric front=denim --piece-fabric back=knit-jersey \
  --pressure 10 --pressure-mode implicit --solver pbd --fabric cotton-poplin \
  --save-result core.sim.json --obj core.obj --fbx core.fbx --glb core.glb \
  --mesh-report core.report.json --preview core.svg
Simulated 'Core loop tee': 293 particles, 452 triangles, 187.0 g fabric
Time: 20 steps x 1 substeps x 6 iterations = 0.17 s simulated
Constraints: 741 stretch, 320 shear, 615 bend, 6 fold, 50 stitch, 0 tack | pinned particles: 0
Physics: fabric CottonPoplin | self-collision true | body Medium APose | wind 0.0 m/s | pressure 10.0 Pa
Ground contact: 0 particles | mean drop: -4.9 cm | Y range: 0.816..1.447 m
Stretch error: max 50.068% / mean 2.243% | stitch gap: max 1.081 mm / mean 0.115 mm
Final max speed: 0.754 m/s | kinetic energy: 0.0041 J
Measured local time: simulation 9.91 ms, total 29.97 ms (not a cross-machine benchmark)
Result: core.sim.json
OBJ: core.obj
GLB: core.glb
Preview: core.svg

== 5. Retopology and decimation from the saved result ==
$ muslin export core.sim.json --obj-retopo core.retopo.obj --decimate 150 --mesh-report core-dec.report.json
Exported 2 outputs (293 vertices, 452 triangles, 36970 bytes)
  retopologised OBJ: core.retopo.obj (34903 bytes)
  mesh report: core-dec.report.json (2067 bytes)

== 6. Render the 3D studio view ==
$ muslin render-3d core.sim.json --png core.png --width 640 --height 800 \
  --camera-preset three-quarter --fabric denim --lighting studio --background clean
Rendered PNG: core.png (640 x 800, 2048000 bytes, adapter: llvmpipe (LLVM 17.0.6, 256 bits) (Vulkan, Cpu))

== 7. The same loop through a batch script (avatar and render3d parity) ==
$ muslin batch core.batch
[1] Opened tshirt.muslin
[2] Set segment 'bottom' on piece 'front' to Cubic
[3] Moved point on piece 'front' to (-320, 40)
[4] Added internal line 'batch-dart' on piece 'front'
[5] Removed internal line 'batch-dart' from piece 'front'
[6] Added piece 'pocket'
[7] Removed piece 'pocket'
[8] Pattern is valid
[9] Saved library pattern 'Batch Tee' to .../library/batch-tee.muslin (15103 bytes)
[10] 2 pattern(s) in .../library:
        batch-tee  "Batch Tee"  4 pieces  10 sewing  15103 bytes
        core-loop-tee  "Core loop tee"  4 pieces  10 sewing  15107 bytes
[11] Simulated 'Core loop tee': 293 particles, 452 triangles, 187.0 g fabric
        Time: 12 steps x 1 substeps x 6 iterations = 0.10 s simulated
        Physics: fabric CottonPoplin | self-collision true | body Medium APose | wind 0.0 m/s | pressure 10.0 Pa
        Stretch error: max 42.744% / mean 2.655% | stitch gap: max 1.472 mm / mean 0.135 mm
        Result: batch.sim.json
        OBJ: batch.obj
        GLB: batch.glb
[12] Rendered batch.png (320 x 400, 512000 bytes, adapter: llvmpipe (LLVM 17.0.6, 256 bits) (Vulkan, Cpu))

== 8. Headless editor UI states (real egui UI through offscreen wgpu) ==
Wrote screenshot .../editor-2d.png (1600 x 1000, 6400000 bytes)
Wrote screenshot .../editor-validation.png (1600 x 1000, 6400000 bytes)
Wrote screenshot .../editor-library.png (1600 x 1000, 6400000 bytes)
Wrote screenshot .../editor-save-as.png (1600 x 1000, 6400000 bytes)
Wrote screenshot .../editor-dirty.png (1600 x 1000, 6400000 bytes)
Wrote screenshot .../editor-studio.png (1600 x 1000, 6400000 bytes)
```

The mesh report (`core-dec.report.json`) records the decimation result; the `export` summary line prints the source mesh counts, and the report carries the output counts (`mesh.output_triangles` <= 150, asserted by the test).

## MCP path

The same loop runs through `muslin mcp` over stdio. The test sends 14 JSON-RPC requests:

1. `initialize`
2. `tools/list` (25 tools)
3. `create_pattern` (`tshirt`, "MCP core loop")
4. `edit_piece` `set_segment_kind` (front bottom to cubic)
5. `edit_piece` `set_point` (c1 to -320, 40)
6. `edit_piece` `add_internal_line` (dart)
7. `edit_piece` `remove_internal_line`
8. `validate_pattern` (`valid: true`, `issue_count: 0`)
9. `pattern_library` `save` ("MCP Core Loop")
10. `pattern_library` `list` (3 entries)
11. `pattern_library` `open`
12. `run_simulation` (avatar measurements 172/92/74/98, pose blend 0.2, front denim, back knit jersey, 10 Pa implicit pressure, PBD)
13. `export_mesh` (GLB, decimate 150)
14. `render_preview` (SVG)

All 14 requests succeed and the GLB and SVG files are written. The MCP protocol test also covers `remove_sewing`, `validate_pattern`, and `pattern_library` save/list/open/remove directly.

## Headless editor states

| State | Command | What it shows |
| --- | --- | --- |
| 2D editor | `muslin-editor --screenshot editor-2d.png --mode 2d --pattern reopened.muslin` | mm rulers, snap toggle, seam-length hints, piece list with layer labels, selected piece panel with rename/layer/delete, segment Line/Cubic toggle, sewing list, fit readout |
| Validation | `... --ui-demo validation` | A real zero-length segment edit: red piece outline, red ring and alert icon on the offending segment, validation banner naming `front · segment bottom`, status message |
| Library | `MUSLIN_LIBRARY=... muslin-editor ... --ui-demo library` | Pattern library modal with saved patterns, Open and Remove buttons, Save current pattern |
| Save As | `... --ui-demo save-as` | Save modal with destination path and Save to library |
| Dirty prompt | `... --ui-demo dirty` | Unsaved changes modal with Save, Discard changes, Cancel |
| Studio | `... --mode studio --fabric denim --camera-preset three-quarter --lighting studio --background clean` | 3D viewport with simulated garment, timeline, overlays |

The showcase images `assets/showcase/v10-core-loop-2d.png`, `v10-validation.png`, and `v10-library.png` are copied from this run.

## What is still unverified

- Windowed interaction: live dragging, keyboard shortcuts, clicking modal buttons, and window resizing were not run in this VM (no display server). The same code paths are exercised by Rust tests and headless screenshots, but not by a human in a live window.
- Hardware GPU rendering and windowed frame rate were not measured; all timings are llvmpipe CPU wall times on this VM (see [PERFORMANCE.md](PERFORMANCE.md)).
- The MCP path is tested over stdio in the CLI test; no third-party MCP client was connected in this VM.
