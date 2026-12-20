# Core loop verification (v1.1.0 loop, re-verified in v1.2.0)

This page records the end-to-end core loop run for v1.1.0. v1.2.0 is a UI-only release: the same `scripts/core-loop.sh` loop was rerun on the release binary on the same VM and completed with exit 0 (median 9653 ms over three runs); the headless editor screenshots it writes now show the GitHub Primer light/dark UI. The loop drafts a garment, edits curves, seams, internal lines, pieces, layers, tacks, pleats, and sewing, sets sewing stages, validates it, saves it to the pattern library, opens it again, sets avatar measurements and pose, simulates with staged sewing, reviews fit and auto-fits the pattern, retopologises and decimates, renders, and exports — without editing JSON by hand.

It is covered in three ways:

1. **Automated tests:** `crates/muslin-cli/tests/cli.rs::v10_core_loop_without_json_edits_works` runs the CLI, batch, and MCP stdio paths; `crates/muslin-cli/tests/cli.rs::v11_sewing_order_and_auto_fit_work` covers sewing stages and auto-fit through CLI, batch, and MCP; `crates/muslin-mcp/tests/protocol.rs::v11_sewing_stage_and_auto_fit_tools_work` covers the new MCP tools and state.
2. **Script:** `scripts/core-loop.sh` runs the same loop with the release binaries and the headless editor, and writes all outputs to a folder.
3. **Headless editor screenshots:** `muslin-editor --screenshot ... --ui-demo validation|library|save-as|dirty|sewing|auto-fit` renders the real egui UI through offscreen wgpu on llvmpipe.

Windowed interaction (live mouse dragging, keyboard shortcuts, clicking modal buttons, Stage −/+ buttons, Auto-fit button) was **not** tested: the cloud VM has no display server. The UI logic behind those controls is covered by Rust tests and the headless screenshots.

## Run it

```sh
cargo build --release --locked -p muslin-cli -p muslin-app
./scripts/core-loop.sh /tmp/muslin-core-loop
```

The script needs a Vulkan-capable adapter for `render-3d` and the editor screenshots. On this VM it used Mesa lavapipe (`llvmpipe (LLVM 17.0.6, 256 bits) (Vulkan, Cpu)`).

## What the script does

1. `muslin new tshirt.muslin --template tshirt --name "Core loop tee"`
2. Edits the front bottom segment to a cubic curve and moves both handles; adds and removes a point; adds and removes a guide internal line; adds and removes a seam line; adds a pocket piece, sets its layer, adds and removes a tack, removes the piece; adds and removes a pleat; adds a sewing relation with `--stage 1`, changes its stage with `set-sewing-stage`, and removes it; sets `shoulder-left` to stage 1 and `sleeve-right-underarm` to stage 2; runs `validate`.
3. Saves the pattern to the library (`library save`), lists it, and opens it again (`library open`).
4. Simulates with custom avatar measurements (172/92/74/98 cm), an A-pose to T-pose blend at 0.2, denim front and knit-jersey back, 10 Pa implicit pressure, PBD solver, and `--sewing-ramp-steps 18`; writes result JSON, OBJ, FBX, GLB, mesh report, and SVG preview.
5. Runs `auto-fit` on the pattern (baseline plus one resized candidate, 12 steps, 80 mm spacing, cotton poplin, medium A-pose avatar) and writes `autofit.muslin`, `autofit.sim.json`, and `autofit.report.json`.
6. Exports retopo OBJ with `--decimate 150` and a mesh report.
7. Renders a 640 x 800 studio PNG.
8. Runs the same edits, sewing-stage edits, validation, library save/list, avatar simulation with `sewing_ramp_steps=12`, and render through a batch script (`batch`).
9. Renders the headless editor in 2D, validation, library, sewing-order, auto-fit, save-as, dirty-prompt, and studio states.

## Recorded output (release binaries, 2026-12-20)

Selected lines from the run; paths shortened to `...`.

```text
== 2. Edit curves, points, internal lines, seams, pieces, tacks, pleats, sewing ==
$ muslin add-sewing tshirt.muslin --id extra --piece-a front --seam-a shoulder_right --piece-b back --seam-b shoulder_right --stage 1
$ muslin set-sewing-stage tshirt.muslin --id extra --stage 0
$ muslin remove-sewing tshirt.muslin --id extra
$ muslin set-sewing-stage tshirt.muslin --id shoulder-left --stage 1
$ muslin set-sewing-stage tshirt.muslin --id sleeve-right-underarm --stage 2
$ muslin validate tshirt.muslin
Valid pattern: tshirt.muslin

== 4. Choose avatar measurements and pose, simulate, review fit, export ==
$ muslin simulate reopened.muslin --avatar --steps 20 --spacing 60 --substeps 1 --iterations 6 \
  --body-size m --body-pose a-pose --height-cm 172 --chest-cm 92 --waist-cm 74 --hip-cm 98 \
  --pose-blend a-pose:t-pose:0.2 --piece-fabric front=denim --piece-fabric back=knit-jersey \
  --pressure 10 --pressure-mode implicit --solver pbd --fabric cotton-poplin --sewing-ramp-steps 18 \
  --save-result core.sim.json --obj core.obj --fbx core.fbx --glb core.glb \
  --mesh-report core.report.json --preview core.svg
Simulated 'Core loop tee': 293 particles, 452 triangles, 187.0 g fabric
Time: 20 steps x 1 substeps x 6 iterations = 0.17 s simulated
Constraints: 741 stretch, 320 shear, 615 bend, 6 fold, 50 stitch, 0 tack | pinned particles: 0
Physics: fabric CottonPoplin | self-collision true | body Medium APose | wind 0.0 m/s | pressure 10.0 Pa
Ground contact: 0 particles | mean drop: -4.3 cm | Y range: 0.809..1.446 m
Stretch error: max 51.607% / mean 2.597% | stitch gap: max 1.926 mm / mean 0.150 mm
Final max speed: 0.869 m/s | kinetic energy: 0.0035 J
Measured local time: simulation 7.01 ms, total 15.83 ms (not a cross-machine benchmark)
Result: core.sim.json
OBJ: core.obj
GLB: core.glb
Preview: core.svg

== 5. Auto-fit any pattern (baseline plus one resized candidate, keeps the best fit score) ==
$ muslin auto-fit reopened.muslin --max-iterations 1 --steps 12 --spacing 80 --substeps 1 --iterations 6 \
  --fabric cotton-poplin --body-size m --output autofit.muslin --result autofit.sim.json --report autofit.report.json
Iteration 0 (baseline): ease 0 mm, length x1.00 -> fit score 65.4/100, strain 2.66%, penetration 0, collisions 6, coverage 83% *selected
Iteration 1 (adjustment 1): ease 13 mm, length x1.00 -> fit score 63.7/100, strain 3.02%, penetration 0, collisions 6, coverage 83%
  adjustment: strain 2.7% and 0 body penetration particle(s) -> +13 mm ease
Selected iteration 0: fit score 65.4/100 (best available), decision: iteration 1 rejected: score 63.66 did not beat best 65.41
Pattern: autofit.muslin
Result: autofit.sim.json
Fit report: autofit.report.json

== 6. Retopology and decimation from the saved result ==
Exported 2 outputs (293 vertices, 452 triangles, 36955 bytes)
  retopologised OBJ: core.retopo.obj (34894 bytes)
  mesh report: core-dec.report.json (2061 bytes)

== 9. Headless editor UI states (real egui UI through offscreen wgpu) ==
Wrote screenshot .../editor-2d.png (1600 x 1000, 6400000 bytes)
Wrote screenshot .../editor-validation.png (1600 x 1000, 6400000 bytes)
Wrote screenshot .../editor-library.png (1600 x 1000, 6400000 bytes)
Wrote screenshot .../editor-sewing.png (1600 x 1000, 6400000 bytes)
Wrote screenshot .../editor-auto-fit.png (1600 x 1000, 6400000 bytes)
Wrote screenshot .../editor-save-as.png (1600 x 1000, 6400000 bytes)
Wrote screenshot .../editor-dirty.png (1600 x 1000, 6400000 bytes)
Wrote screenshot .../editor-studio.png (1600 x 1000, 6400000 bytes)
```

The simulation summary in `core.sim.json` records `sewing_max_stage = 2` and `sewing_ramp_steps = 18`. The mesh report (`core-dec.report.json`) records the decimation result; the `export` summary line prints the source mesh counts, and the report carries the output counts (`mesh.output_triangles` <= 150, asserted by the test).

## MCP path

The same loop runs through `muslin mcp` over stdio. The v1.0.0 test sends 14 JSON-RPC requests (now against 27 tools), including `initialize`, `tools/list`, pattern creation and edits, `validate_pattern`, `pattern_library`, `run_simulation`, `export_mesh`, and `render_preview`. The v1.1.0 MCP test adds `add_sewing` with `stage`, `set_sewing_stage`, `auto_fit_pattern` (commits the best pattern and returns the fit report), `run_simulation` with `sewing_ramp_steps` (summary records `sewing_max_stage` and `sewing_ramp_steps`), and checks `get_state` reports the fresh result after auto-fit. The MCP protocol test also covers `remove_sewing`, `validate_pattern`, and `pattern_library` save/list/open/remove directly.

```sh
printf '%s\n' \
  '{"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2025-06-18","capabilities":{},"clientInfo":{"name":"shell","version":"0.1"}}}' \
  '{"jsonrpc":"2.0","method":"notifications/initialized"}' \
  '{"jsonrpc":"2.0","id":2,"method":"tools/call","params":{"name":"create_pattern","arguments":{"template":"tshirt","name":"MCP v1.1"}}}' \
  '{"jsonrpc":"2.0","id":3,"method":"tools/call","params":{"name":"set_sewing_stage","arguments":{"id":"shoulder-left","stage":1}}}' \
  '{"jsonrpc":"2.0","id":4,"method":"tools/call","params":{"name":"auto_fit_pattern","arguments":{"max_iterations":1,"steps":12,"spacing_mm":80,"substeps":1,"iterations":6}}}' \
  | ./target/release/muslin mcp
```

## Headless editor states

| State | Command | What it shows |
| --- | --- | --- |
| 2D editor | `muslin-editor --screenshot editor-2d.png --mode 2d --pattern reopened.muslin` | mm rulers, snap toggle, seam-length hints, piece list with layer labels, selected piece panel with rename/layer/delete, segment Line/Cubic toggle, sewing list with stages, fit readout |
| Validation | `... --ui-demo validation` | A real zero-length segment edit: red piece outline, red ring and alert icon on the offending segment, validation banner naming `front · segment bottom`, status message |
| Library | `MUSLIN_LIBRARY=... muslin-editor ... --ui-demo library` | Pattern library modal with saved patterns, Open and Remove buttons, Save current pattern |
| Sewing order | `... --ui-demo sewing --steps 4` | Sewing list with `stage 0` and `stage 1` rows; the selected relation shows its stage controls; the pattern has `shoulder-left` at stage 1 and `sleeve-right-underarm` at stage 2 |
| Auto-fit | `... --mode studio --ui-demo auto-fit --steps 30` | The real auto-fit worker runs (max 1 retry) and applies the best pattern; the status line reads `Auto-fit kept iteration 1: fit score 74.4/100 (within target)` and the 3D view shows the resized garment |
| Save As | `... --ui-demo save-as` | Save modal with destination path and Save to library |
| Dirty prompt | `... --ui-demo dirty` | Unsaved changes modal with Save, Discard changes, Cancel |
| Studio | `... --mode studio --fabric denim --camera-preset three-quarter --lighting studio --background clean` | 3D viewport with simulated garment, timeline, overlays |

The showcase images `assets/showcase/v11-sewing-order.png` and `assets/showcase/v11-auto-fit.png` are copied from this run.

## What is still unverified

- Windowed interaction: live dragging, keyboard shortcuts, clicking modal buttons, Stage −/+ buttons, the Auto-fit button, and window resizing were not run in this VM (no display server). The same code paths are exercised by Rust tests and headless screenshots, but not by a human in a live window.
- Hardware GPU rendering and windowed frame rate were not measured; all timings are llvmpipe CPU wall times on this VM (see [PERFORMANCE.md](PERFORMANCE.md)).
- The MCP path is tested over stdio in the CLI test; no third-party MCP client was connected in this VM.
- Auto-fit is uniform resizing about X = 0 and the Y origin. It does not move individual points, transfer darts, or show fit pressure maps; scoring is the same heuristic as v0.4.0.
