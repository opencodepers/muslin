# Muslin CLI reference (v2.0.0)

`muslin` is a single binary with the headless tools and the built-in MCP server. It exits with status `0` on success and `1` on failure. Errors go to stderr with an `error:` prefix. Normal output goes to stdout, except in `muslin mcp`, where stdout carries JSON-RPC frames only.

All commands that write files create missing parent directories. The global flags `--help` and `--version` are available at every level.

```text
muslin --version
muslin --help
muslin <command> --help
```

Negative numeric values must use the `--flag=-value` form (for example `--x=-600` or `--yaw=-65`), because clap treats a leading `-` as a flag. Values with spaces use normal shell quoting.

## Commands

| Command | Purpose |
| --- | --- |
| `new` | Create a pattern file from a built-in template |
| `open` | Load, validate, and summarise a pattern file |
| `design` | Turn a prompt or structured garment spec into a reviewed, validated pattern draft (preview or `--accept`) |
| `sketch` | Trace an SVG or PNG sketch into a reviewed pattern draft (preview or `--accept`) |
| `sewing-proposal` | Propose seams by labels/lengths with a mismatch report (preview or `--apply`) |
| `design-to-mesh` | One-command flow: prompt/spec/sketch -> pattern -> sew -> fit loop -> retopo/UV -> exports (preview unless `--accept`) |
| `generate` | Offline v2.0.0 end-to-end flow: prompt/spec -> pattern -> sew -> fit loop -> target-edge quad retopo -> seam-aware UV with overlap check -> baked fabric texture -> textured OBJ/MTL/PNG, retopo OBJ/MTL/PNG, FBX, glTF, GLB, report |
| `generate-sketch` | Same full v2.0.0 flow starting from a clean SVG/PNG sketch (two contours = front/back sheet; one contour mirrors the back) |
| `regression` | Run a directory of regression scenes several times and check deterministic hashes and stability |
| `simulate` | Run the cloth solver headlessly and write optional outputs |
| `export` | Write OBJ, retopologised OBJ, FBX, glTF, GLB, OBJ frames, or an animation cache from a saved result |
| `import-pattern` | Import an SVG or DXF pattern file as a validated pattern with matching-edge seam lines and sewing relations |
| `import-mesh` | Import an OBJ, ASCII FBX, or mesh JSON file, print a summary, and optionally rewrite it |
| `render` | Write an SVG preview from a saved simulation result |
| `render-3d` | Render the 3D viewport (avatar and cloth) to a PNG headlessly with wgpu |
| `add-piece` | Add a rectangular piece to a pattern file |
| `rename-piece` | Rename a piece in a pattern file |
| `remove-piece` | Delete a piece and every sewing, pin, tack, and pleat that uses it |
| `set-point` | Move an outline point (start, segment end, or cubic control point) |
| `add-point` | Insert a point on an outline segment at parameter `t` |
| `remove-point` | Remove the vertex at the end of an outline segment |
| `set-segment` | Convert an outline segment between line and cubic Bezier |
| `add-seam` | Add a seam line naming one or more outline segments |
| `remove-seam` | Remove a seam line |
| `add-internal-line` | Add a straight internal line (guide, dart, or grain line) |
| `add-dart`, `set-dart`, `rotate-dart`, `transfer-dart` | Create and manipulate full two-leg darts (apex, legs, intake, rotation, transfer) |
| `set-sewing-timing` | Set or clear explicit sewing start/release steps on a relation |
| `set-pin-release` | Set or clear a pin group release step |
| `set-tack-release` | Set or clear a tack release step |
| `remove-internal-line` | Remove an internal line |
| `add-sewing` | Sew two seam lines together |
| `remove-sewing` | Remove a sewing relation by id |
| `set-sewing-stage` | Set a sewing relation's stage (0 is sewn first; later stages are sewn later in the simulation) |
| `auto-fit` | Resize any pattern to fit the avatar (uniform width ease and length scale; keeps the best fit score) |
| `validate` | Validate a pattern file and list every issue with piece and segment ids (`--json` for JSON) |
| `library` | List, save, open, or remove patterns in the user pattern library (`--dir` overrides the folder) |
| `set-layer` | Set a piece's layer order (higher sits outside lower) |
| `add-tack` | Pin a point on one piece to a point or line on another |
| `remove-tack` | Remove a tack |
| `add-pleat` | Add a pleat fold line with width and depth |
| `remove-pleat` | Remove a pleat |
| `batch` | Run a script of Muslin commands |
| `mcp` | Serve Model Context Protocol over stdio (64 tools) |

## Desktop app (`muslin-editor`)

The desktop app is a separate binary in the `muslin-app` crate. It opens with the built-in T-shirt example and runs the avatar simulation in a worker thread.

```text
muslin-editor [pattern.muslin]
muslin-editor --screenshot <out.png> [--mode studio|3d|2d|ai] [--frame last|mid|first]
              [--width 1600] [--height 1000] [--yaw DEG --pitch DEG --distance M]
              [--camera-preset front|back|side|three-quarter] [--ortho|--perspective] [--fit]
              [--lighting studio|dusk|neutral] [--background studio|neutral|clean]
              [--floor-style grid|plain|none] [--overlay LIST|all|none] [--selected-piece N]
              [--turntable N --turntable-dir DIR --turntable-prefix PREFIX]
              [--pattern FILE] [--fabric NAME] [--wind-speed M/S] [--wind-gust M/S]
              [--wind-direction DEG] [--pressure PA] [--pressure-pieces a,b]
              [--pressure-mode direct|implicit] [--solver pbd|xpbd]
              [--body-size s|m|l] [--body-pose a_pose|t_pose|arms_down|sitting]
              [--height-cm CM --chest-cm CM --waist-cm CM --hip-cm CM]
              [--pose-blend FROM:TO:T] [--piece-fabric PIECE=FABRIC ...]
              [--export-format obj|retopo|gltf|glb|obj-frames|animation-cache --export-out PATH]
              [--ui-demo generate|generate-input|generate-pattern|generate-sew|generate-sim|generate-retopo|generate-uv|generate-texture|generate-export|sewing|mismatch|measurements|export-dialog|tack-drag|pleat-drag|studio|studio-overlays|validation|library|save-as|dirty|auto-fit|settings|physics]
              [--theme system|light|dark]
              [--no-self-collision] [--layer-gap MM] [--steps N]
              [--design-prompt TEXT | --design-sketch FILE]
```

- **Window mode:** `muslin-editor` or `muslin-editor pattern.muslin` opens a native window. It needs a display server and a Vulkan-capable graphics stack. The right inspector exposes a Studio section (camera presets, orthographic toggle, lighting/background/floor selects, overlay checkboxes, turntable frames/render), plus fabric, wind, gust, wind azimuth, pressure (all pieces or selected piece only), pressure mode, solver, per-piece fabric overrides, layer gap, body size, body pose, custom measurements, pose blend, piece layers, tacks, pleats, live seam pair lengths/mismatches, and the Export modal for all six formats. The 3D toolbar has six Octicon icon buttons (reset, fit, ortho, wireframe, avatar, floor). The whole editor uses GitHub Primer light/dark tokens; **Settings → Theme** offers System / Light / Dark (System follows the OS and is the default; a pick is saved to `~/.muslin/ui-theme`). `--theme system|light|dark` overrides the theme for one window or screenshot run without saving. In the 2D canvas, seam labels show both lengths and mismatch (hidden below 700 px canvas width), pin markers and a measurements readout draw on the canvas, and tack/pleat handles can be dragged; drags go through the normal undo/redo edit path.
- **Headless screenshot mode:** `--screenshot <out.png>` runs the real app UI through an offscreen `egui_wgpu` target and writes a PNG without a display server. `--mode` selects `studio` (default), `3d`, `2d`, or `ai`. `--frame` selects the timeline frame (`last` default, `mid`, `first`). `--yaw`, `--pitch`, and `--distance` set the 3D orbit camera. `--camera-preset front|back|side|three-quarter` sets a framing preset; `--ortho`/`--perspective` toggles projection; `--fit` fits the camera to the garment bounds. `--lighting studio|dusk|neutral`, `--background studio|neutral|clean`, and `--floor-style grid|plain|none` set the studio look. `--overlay selection,seams,pins,tacks,collision,wireframe,measurements|all|none` and `--selected-piece N` set inspection overlays. `--turntable N --turntable-dir DIR --turntable-prefix PREFIX` writes N turntable frames. `--pattern` loads a specific pattern file.
- **v1.0.0 editor additions:** dirty-state prompt on New/Open/close (Save / Discard changes / Cancel); validation banner with clickable issues and red piece/segment highlighting (ring and alert icon for zero-length segments); millimetre rulers on the top and left of the 2D canvas; magnet snap toggle (5 mm grid, `N` key); pattern library modal and Save As with "Save to library" (`MUSLIN_LIBRARY` overrides the library folder, default `~/.muslin/patterns`); piece rename, delete (button and Delete key), and layer −/+ controls; segment Line/Cubic toggle and cubic c1/c2 handle dragging; internal line list with delete; remove sewing button; fit readout (fit score, fit ok, body penetration, silhouette coverage); FBX in the export modal; version pill from the crate version. New `--ui-demo` states: `validation`, `library`, `save-as`, `dirty`.
- **v1.1.0 editor additions:** sewing stages (Stage field in the Add sewing modal, `stage N` on every sewing row, Stage −/+ buttons for the selected relation); **Auto-fit pattern** button in the inspector (baseline plus up to 2 resized candidates, keeps the best fit score, applies the best pattern through undo, updates the result and fit readout); new `--ui-demo` state `auto-fit` (runs the real worker path headlessly with `max_iterations = 1` and `steps = min(config.steps, 80)`).
- **v1.2.0 editor additions:** GitHub Primer UI port (`crates/muslin-app/src/primer.rs`) with real `@primer/primitives` light and dark tokens, Primer visuals, and custom widgets (icon/action/primary/danger buttons, checkbox with octicon check, slider, segmented control, status pill, section label, mark); every panel, menu, input, list, table, tab, toggle, slider, dialog, and modal restyled. Icons are 38 unmodified `@primer/octicons` 19.44.0 SVGs in `crates/muslin-app/assets/octicons/` rendered from their real paths and tinted with the active theme (no typed glyphs or emoji as UI icons). Settings → Theme segmented control (`System` / `Light` / `Dark`) applies immediately and saves `~/.muslin/ui-theme`; `--theme system|light|dark` overrides for one run. New `--ui-demo` states `settings` (scrolls the inspector to the Theme section) and `physics` (scrolls to the lower inspector controls). Seam hint labels measure their real width and stay inside the canvas. See [BRAND.md](BRAND.md) section "Theme model" and [SPEC.md](SPEC.md) section 19.
- **Headless physics overrides:** `--fabric` accepts the same fabric names as `simulate`; `--wind-speed`, `--wind-gust`, `--pressure`, `--layer-gap` take numbers; `--wind-direction` is an azimuth in degrees (0 blows toward +Z, 90 toward +X); `--pressure-pieces` is a comma-separated piece list; `--pressure-mode` is `direct` or `implicit`; `--solver` is `pbd` or `xpbd`; `--body-size` is `s`, `m`, or `l`; `--body-pose` is `a-pose`, `t-pose`, `arms-down`, or `sitting`; `--height-cm`, `--chest-cm`, `--waist-cm`, and `--hip-cm` set custom measurements (partial values fill from the size preset); `--pose-blend FROM:TO:T` interpolates two poses; `--piece-fabric PIECE=FABRIC` is repeatable; `--no-self-collision` turns self-collision off; `--steps N` overrides the simulation step count (default comes from the app config: 240 with an avatar, 180 otherwise).
- **Headless export and UI demo flags:** `--export-format obj|retopo|gltf|glb|obj-frames|animation-cache --export-out PATH` simulates and writes the result in that format from the editor. `--ui-demo sewing|sewing-timing|mismatch|measurements|export-dialog|export-retopo|dart|tack-drag|pleat-drag|studio|studio-overlays|validation|library|save-as|dirty|auto-fit|settings|physics` sets real UI state for a headless screenshot: selects a seam, applies a real outline edit so the live seam report shows a mismatch, scrolls to the custom-measurement/pose-blend panel, opens the Export modal (`export-retopo` selects retopo OBJ and fills the quad budget field), creates a full dart on the first piece and selects the Dart tool state (`dart`), sets explicit start/release timing on the first sewing relation (`sewing-timing`), sets an active tack/pleat drag handle, scrolls to the Studio section (`studio`), enables all overlays with the front camera (`studio-overlays`), opens the validation/library/Save As/dirty states, runs the real auto-fit worker, scrolls to the Settings theme control (`settings`), or scrolls to the lower physics controls (`physics`). `--theme system|light|dark` selects the screenshot theme (default follows the OS, matching the window).
- **v2.0.0 editor additions (AI Studio and retopo overlay):** `--mode ai` (also accepted as `generate`) opens the AI Studio workspace. The inspector controls prompt, optional sketch path, retopo target edge (mm), fit retries, UV method (seam-aware LSCM or shelf), texture pattern (plain/stripes/checks/denim_twill), texture size (512 or 1024 in the UI), base/accent colours, **Generate garment**, an offline badge, pipeline rows with real metrics, and a target folder + **Export** action that writes 11 real files (`pattern.muslin`, `retopo.obj/.mtl/_texture.png`, `garment.obj/.mtl/_texture.png`, `garment.fbx`, `garment.gltf`, `garment.glb`, `muslin_fabric_texture.png`). Live windows run generation on a background worker and poll it; headless screenshots run synchronously. On success the generated pattern and simulation replace the current editor state. The central workspace shows the eight-step rail (input, pattern, sew, simulate, retopo, uv, texture, export) with a real preview per step: source/understanding, vector pattern with seams, sewing relations, 3D simulated drape, real retopologised quad edges drawn as a cyan wgpu line overlay, actual UV atlas with overlap-free badge, actual baked texture image, and the export package listing. The normal Studio 3D viewport also adds a retopo overlay toggle. Demo states: `--ui-demo generate` (texture step), `generate-input`, `generate-pattern`, `generate-sew`, `generate-sim`, `generate-retopo`, `generate-uv`, `generate-texture`, `generate-export`; live `--ui-demo generate` starts the generation worker. Screenshots `assets/showcase/v20-ai-{light,dark}.png` and `v20-retopo-{light,dark}.png` are 1440 x 900. Primer tokens light/dark and existing Octicon SVGs only, no typed glyphs or emoji.
- **Design assistant panel:** the right inspector starts with a Design assistant section: prompt field, optional sketch path, **Generate draft**, and for a draft the understanding fields, piece/seam/pleat summary, proposed seam pairs and mismatches, **Accept and simulate**, **Edit first**, and **Discard**. A draft shows a `DESIGN DRAFT` badge and is not simulated until accepted. Accepting with a prompt applies the parsed fabric preset. The draft preview can be driven headlessly with `--design-prompt TEXT` or `--design-sketch FILE`: it generates the draft, skips simulation, and renders the review state (use `--mode 2d` or `studio`).
- The screenshot path runs the simulation synchronously before rendering the UI unless a design draft flag is used. On software Vulkan (llvmpipe) this takes about 2 s for the T-shirt and about 1.7 s for the layered scene at 90 steps; a design draft screenshot takes about 70 ms. See [PERFORMANCE.md](PERFORMANCE.md).
- **Not in the UI:** wind has no vertical component or numeric vector; gust frequency is fixed at the default; pressure piece selection supports all pieces or the selected piece only (not an arbitrary list); frame export uses the frames captured by the app's simulation. Design drafts are reviewed in the panel and edited with the existing canvas tools after **Edit first**; there are no separate form editors for the parsed spec fields. Seam mismatch labels are hidden below 700 px canvas width. Live window pointer dragging is not covered by headless tests.

## `muslin new`

```text
muslin new <OUTPUT> [--template drape|panel|tshirt|layered] [--name NAME] [--force]
```

| Option | Default | Description |
| --- | --- | --- |
| `--template` | `drape` | `drape`: two 300 x 500 mm panels sewn along a centre seam, pinned along both top edges. `panel`: one 300 x 400 mm panel pinned along its top edge. `tshirt`: four pieces (front, back, two sleeves) with ten sewing relations for the avatar. `layered`: eight pieces in four layers (shirt 0, pleated skirt 1, shortened jacket 2, collar 3), 12 sewing relations, 6 pleats, and 4 tacks (2 point tacks, 2 line tacks), designed for avatar simulation. |
| `--name` | template name | Pattern display name. |
| `--force` | off | Overwrite an existing output file. Without it, an existing file is an error. |

The file is validated before writing. Example:

```sh
muslin new examples/out/layered.muslin --template layered --name "Layered outfit"
```

## `muslin open`

```text
muslin open <INPUT> [--json]
```

Loads and validates a `.muslin` file and prints a summary: name, units, piece/seam/internal/sewing/pin/tack/pleat counts, and total flattened area. `--json` prints the `PatternSummary` object as pretty JSON. This command does not open a GUI.

## `muslin design`

```text
muslin design <PROMPT> [OPTIONS]
muslin design --spec <SPEC.json> [OPTIONS]
muslin design --sketch <FILE.svg|FILE.png> [OPTIONS]
```

Parses a plain-text garment prompt with the offline, deterministic rule-based grammar (garment type, length, fit, sleeves, neckline, collar, pleats, fabric, colour) and builds validated parametric pattern pieces, an automatic sewing proposal with a length-mismatch report, and a validation/repair report. It is a design assistant, not a neural model, and uses no network or API keys. See [AI.md](AI.md) for the grammar, spec values, and limitations.

Without `--accept` it prints a preview (understanding fields and assumptions, pattern summary, sewing plan and mismatches) and writes nothing. With `--accept` it writes the validated pattern to `-o`/`--output` (default `design.muslin`). A prompt with no supported garment is rejected with an error. `--json` prints the full draft JSON.

| Option | Default | Description |
| --- | --- | --- |
| `PROMPT` | required unless `--spec` or `--sketch` | Plain-text prompt, for example `"pleated midi skirt in denim"`. |
| `--spec FILE` | none | Structured garment spec JSON (fields documented in [AI.md](AI.md#structured-specs-mcp-and-cli)); conflicts with prompt/sketch. |
| `--sketch FILE` | none | Trace an SVG/PNG sketch into a draft; conflicts with prompt/spec. |
| `-o`, `--output FILE` | `design.muslin` with `--accept` | Output pattern path. |
| `--accept` | off | Save the validated draft. Without it, preview only. |
| `--force` | off | Overwrite an existing output file. |
| `--json` | off | Print the draft (`DesignDraft`: source, spec, understanding, pattern, sewing plan, validation, repairs) as JSON. |
| `--target-mm MM` | 560 | Longest sketch side in millimetres (sketch input). |
| `--no-back` | off | Do not propose a mirrored back piece (sketch input). |

```sh
muslin design "pleated midi skirt in denim"
muslin design "fitted sleeveless mini dress in black silk" --json
muslin design "pleated midi skirt in denim" -o skirt.muslin --accept
muslin design --spec examples/pleated-skirt.spec.json -o skirt.muslin --accept
```

## `muslin sketch`

```text
muslin sketch <FILE.svg|FILE.png> [OPTIONS]
```

Traces an SVG or PNG sketch: reads SVG paths/shapes (ignoring a full-canvas background rect) or decodes the PNG, detects the outline, follows the boundary contour, simplifies it, fits cubic Bezier curves, closes the outline, scales it so the longest side is `--target-mm`, and proposes a mirrored back piece unless `--no-back` is given. Prints the trace report and draft preview by default; `--accept` saves the validated pattern.

| Option | Default | Description |
| --- | --- | --- |
| `INPUT` | required | SVG or PNG sketch file. |
| `-o`, `--output FILE` | `sketch.muslin` with `--accept` | Output pattern path. |
| `--accept` | off | Save the validated sketch draft; otherwise preview only. |
| `--force` | off | Overwrite an existing output file. |
| `--json` | off | Print the draft JSON, including `trace`. |
| `--target-mm MM` | 560 | Longest side in millimetres (100..=1500 via MCP; CLI accepts a positive value). |
| `--no-back` | off | Do not propose the mirrored back piece. |

```sh
muslin sketch examples/sketch-dress.png
muslin sketch examples/sketch-dress.svg -o dress.muslin --accept
```

## `muslin sewing-proposal`

```text
muslin sewing-proposal <PATTERN.muslin> [OPTIONS]
```

Classifies seam lines by name/id category and side, matches compatible seams across pieces (or opposite sides within a piece) by physical side and closest boundary length, and reports matched pairs, length mismatches outside the tolerance, unpaired sewable seams, and open edges. Preview only by default; `--apply` adds the proposed relations to the pattern.

| Option | Default | Description |
| --- | --- | --- |
| `INPUT` | required | Pattern file to analyse. |
| `-o`, `--output FILE` | in place with `--apply` | Write the modified pattern to a different file. |
| `--apply` | off | Add the proposed sewing relations to the pattern. Without it, preview only. |
| `--tolerance PERCENT` | 15 | Length mismatch tolerance. |
| `--report FILE` | none | Write the sewing plan as JSON to this path. |
| `--json` | off | Print the plan as JSON. |

## `muslin design-to-mesh`

```text
muslin design-to-mesh [PROMPT] [OPTIONS]
muslin design-to-mesh --sketch <FILE> [OPTIONS]
muslin design-to-mesh --spec <SPEC.json> [OPTIONS]
```

One-command flow: prompt/spec/sketch -> validated pattern -> proposed sewing -> avatar simulation -> fit critique and automatic retries -> retopology with UVs -> export. Without `--accept` it prints a preview and writes nothing. With `--accept` it runs the fit loop and writes into `--out-dir`: `pattern.muslin`, `result.json`, `report.json`, `preview.svg`, `mesh.obj`, `mesh-retopo.obj` (quads with `vt` UVs), `mesh.gltf`, `mesh.glb`, and `animation.json` when `--frames N` is set. It refuses to overwrite existing files in the output directory unless `--force` is given.

| Option | Default | Description |
| --- | --- | --- |
| `PROMPT` | required unless `--sketch`/`--spec` | Garment prompt. |
| `--spec FILE` | none | Structured garment spec JSON. |
| `--sketch FILE` | none | SVG or PNG sketch. |
| `--out-dir DIR` | `muslin-design` | Output directory. |
| `--accept` | off | Run the simulation, fit loop, and exports. Without it, preview only. |
| `--force` | off | Overwrite existing files in the output directory. |
| `--steps N` | 110 | Simulation steps per run. |
| `--spacing MM` | 30 | Mesh target spacing in millimetres. |
| `--substeps N` | 2 | Solver substeps per step. |
| `--solver-iterations N` | 8 | Constraint iterations per substep. |
| `--fit-iterations N` | 2 | Maximum automatic fit re-runs after the baseline (0..=4; the core clamps to 4). |
| `--frames N` | 0 | Capture animation frames every N steps on a final run of the selected pattern (writes `animation.json` and bakes morph animation into glTF/GLB). |
| `--body-size s\|m\|l` | `m` | Avatar body size preset. |
| `--body-pose a-pose\|t-pose\|arms-down\|sitting` | `a-pose` | Avatar pose preset. |
| `--target-mm MM`, `--no-back` | 560, back on | Sketch tracing options. |

The console prints every iteration (ease, length scale, fit score, mean strain, penetration count, collision pairs, silhouette coverage, adjustment reason, run time), the selected iteration and decision, every output file with bytes, and fitting/simulation/export/total timings. `report.json` contains source, understanding, spec (if any), pattern summary, sewing plan, `fit_report` with every iteration's metrics/adjustment/selection, deterministic simulation summary, outputs, and timings.

```sh
muslin design-to-mesh "pleated midi skirt in denim"
muslin design-to-mesh "pleated midi skirt in denim" --out-dir skirt-flow --accept
muslin design-to-mesh --sketch examples/sketch-dress.png --out-dir dress-flow --accept
muslin design-to-mesh --spec examples/pleated-skirt.spec.json --out-dir spec-flow --accept
```

## `muslin generate`

```text
muslin generate [PROMPT] [OPTIONS]
muslin generate --spec <SPEC.json> [OPTIONS]
```

Runs the complete offline v2.0.0 workflow in one command: parse the prompt (or read a structured spec) with the deterministic rule-based procedural generator, build validated pattern pieces, propose and apply sewing, simulate on the avatar with the fit/retry loop, retopologise to a target quad edge length, unwrap seam-aware UVs and check for overlapping islands, bake a fabric-paint texture atlas, and write textured mesh exports plus a report. No network, API key, or runtime model is used; it is a procedural garment generator and contour tracer, not a neural model (see [AI.md](AI.md)). Provide a prompt or `--spec`, not both. The command runs the whole flow without an `--accept` gate and refuses to overwrite existing output files unless `--force` is given.

Outputs (14 files) in `--out-dir` (default `muslin-generate`):

| File | Content |
| --- | --- |
| `pattern.muslin` | Fitted, validated pattern with sewing relations |
| `preview.svg` | Software orthographic preview of the simulated cloth |
| `texture.png` | Standalone baked fabric-paint PNG |
| `model.obj`, `model.mtl`, `model_texture.png` | Textured simulated cloth triangle mesh; OBJ uses per-vertex UVs and `usemtl`, MTL has `map_Kd model_texture.png` |
| `retopo.obj`, `retopo.mtl`, `retopo_texture.png` | Textured retopologised quad mesh with UVs, normals, per-piece groups, and the baked map |
| `model.glb`, `model.gltf` | glTF 2.0/GLB with the baked PNG embedded as an image bufferView and material `baseColorTexture` |
| `model.fbx` | ASCII FBX 7.4 with a texture block referencing `muslin_fabric_texture.png` |
| `muslin_fabric_texture.png` | Texture PNG referenced by the FBX file |
| `report.json` | Machine-readable report: source/input, spec/understanding, pieces, pattern summary, sewing plan, simulation summary, fit report, eight workflow steps with metrics, sketch trace when applicable, retopo stats, UV stats and overlap check, texture metadata, timings, and output file list |

| Option | Default | Description |
| --- | --- | --- |
| `PROMPT` | required unless `--spec` | Garment prompt, for example `"long sleeve wrap dress, relaxed fit, knee length, denim"`. |
| `--spec FILE` | none | Structured garment spec JSON instead of a prompt (conflicts with prompt). |
| `--out-dir DIR` | `muslin-generate` | Output directory. |
| `--force` | off | Overwrite existing output files in the directory. |
| `--json` | off | Print the generation report as JSON instead of the text summary. |
| `--steps N` | 110 | Solver steps per fit iteration. |
| `--spacing MM` | 30 | Mesh target spacing in millimetres. |
| `--substeps N` | 2 | Solver substeps per step. |
| `--solver-iterations N` | 8 | Constraint iterations per substep. |
| `--fit-iterations N` | 2 | Maximum automatic fit re-runs (0..=4). |
| `--frames N` | 0 | Capture animation frames every N steps (0 disables). |
| `--retopo-edge MM` | 25 | Target output quad edge length in millimetres (2..=500). The target is a goal; mean edge can land below it. |
| `--uv-mode MODE` | `seam-aware` | `seam-aware` (LSCM seam-aware) or `shelf`. |
| `--texture-pattern PATTERN` | `plain` | `plain`, `stripes`, `checks`, or `denim_twill`. |
| `--texture-color RRGGBB` | `566e94` | Base colour as six hex digits. |
| `--texture-accent RRGGBB` | `e8e2d4` | Accent colour for stripes, checks, and twill. |
| `--texture-size N` | 1024 | Square texture size in pixels (64..=4096). |

```sh
muslin generate "long sleeve wrap dress, relaxed fit, knee length, denim" \
  --texture-pattern denim_twill --out-dir dress-generate
muslin generate --spec examples/pleated-skirt.spec.json --out-dir skirt-generate --json
```

The report's `steps` array always uses ids `input`, `pattern`, `sew`, `simulate`, `retopo`, `uv`, `texture`, `export`; the first seven have status `done`, and `export` has status `ready` because the caller writes the files. Measured example on `k11fifbu5e` (release CLI): default prompt workflow 5,399.2 ms wall median (3 runs), lean flags (`--steps 40 --spacing 40 --fit-iterations 0 --retopo-edge 25 --texture-pattern denim_twill --texture-size 512`) 787.5 ms wall median (10 runs). See [PERFORMANCE.md](PERFORMANCE.md).

## `muslin generate-sketch`

```text
muslin generate-sketch <INPUT.svg|INPUT.png> [OPTIONS]
```

Runs the same full v2.0.0 workflow starting from a clean line drawing. A sheet with two closed contours is read left-to-right as front and back pieces with proposed side seams; a single closed contour is traced as the front and mirrored to a back piece when back proposal is on. All `generate` options for out-dir, force, JSON, simulation, fit, retopo, UV, and texture apply, plus:

| Option | Default | Description |
| --- | --- | --- |
| `INPUT` | required | SVG or PNG sketch file. |
| `--target-mm MM` | 560 | Longest traced sketch side in millimetres (100..=1500). |
| `--no-back` | off | Do not mirror a back piece for a single-contour sketch. |

```sh
muslin generate-sketch examples/sketch-front-back.svg \
  --texture-pattern checks --out-dir sheet-generate
muslin generate-sketch examples/sketch-dress.png --target-mm 620 --no-back --json
```

The same 14 files are written. `report.json` includes `trace` with format, source size, contour counts, `front_back_sheet`, `piece_count`, `back_proposed`, area, and width/height in millimetres. Measured on `k11fifbu5e` (release CLI, `examples/sketch-front-back.svg`): lean flags with checks 512 take 110.8 ms wall median (10 runs, 2 pieces, 1,290 quads, 2 UV islands, overlap-free); default flags with stripes 1024 take 688.2 ms wall median (3 runs). See [PERFORMANCE.md](PERFORMANCE.md).

## `muslin simulate`

```text
muslin simulate <INPUT> [OPTIONS]
```

Runs the solver on the pattern and prints a summary. All outputs are optional. Flags not given use the defaults in [SPEC.md](SPEC.md#61-configuration-defaults). Fabric values are in [FABRIC.md](FABRIC.md).

| Option | Default | Description |
| --- | --- | --- |
| `--steps N` | 180 (T-shirt/layered examples use explicit values) | Number of time steps. |
| `--spacing MM` | 25 | Mesh target spacing in millimetres, 2..=200. |
| `--substeps N` | 2 | Solver substeps per time step, 1..=64. |
| `--iterations N` | 8 | Constraint iterations per substep, 1..=256. |
| `--friction X` | 0.35 (overridden by fabric preset) | Ground, body, and cloth-to-cloth friction factor, 0..=1. |
| `--bend-stiffness X` | 0.15 (overridden by fabric preset) | Bend projection stiffness, 0..=1. |
| `--drop-height M` | 0.22 | Initial flat layout height above ground, in metres. |
| `--avatar` | off | Wrap the garment around the avatar mannequin and collide it with the body. |
| `--fabric NAME` | `cotton-poplin` | Preset: `cotton-poplin`, `denim`, `silk`, `knit-jersey`, `wool`, `leather`, `organza`, `neoprene`. Sets density, thickness, stretch, bend, shear, friction, and drag. |
| `--thickness MM` | preset | Cloth thickness in millimetres, overrides the preset. |
| `--shear-stiffness X` | preset | Shear projection stiffness on bias edges, overrides the preset. |
| `--no-self-collision` | self-collision on | Disable spatial-hash cloth self-collision. |
| `--layer-fabric LAYER=FABRIC` | none | Repeatable per-layer fabric override; `FABRIC` is any fabric preset name. A per-piece fabric override still takes precedence. |
| `--layer-pressure LAYER=SCALE` | 1.0 | Repeatable per-layer pressure multiplier `0..=2` applied to `pressure_pa` (padded puffer-style inflation). |
| `--body-motion walk\|turn` | off (still) | Built-in procedural body motion cycle on the avatar; requires `--avatar` and no imported avatar. |
| `--motion-cycles N` | 1 | Number of full body motion cycles over the run. |
| `--self-collision-margin MM` | 4.0 | Base self-collision separation margin. |
| `--layer-gap MM` | 2.0 | Extra separation per layer difference; target is `margin + thickness + layer_gap * layer_difference` (layer difference capped at 8). |
| `--wind-speed M/S` | 0 | Constant wind speed. |
| `--wind-direction X,Y,Z` | `0,0,1` | Wind direction vector, normalised by the solver. Use `--wind-direction=-1,0,0` for negative X. |
| `--wind-gust M/S` | 0 | Peak gust speed added to constant wind. |
| `--wind-gust-hz HZ` | 0.8 | Gust frequency; if 0 the gust is constant. |
| `--pressure PA` | 0 | Pressure in pascals along cloth normals; positive inflates, negative deflates. On the avatar it pushes away from the torso axis; in flat layouts along +Y for positive pressure. |
| `--pressure-pieces a,b` | all pieces | Comma-separated piece identifiers affected by pressure. |
| `--pressure-mode direct\|implicit` | `direct` | Pressure integration mode. `implicit` applies a CFL-capped normal-velocity update for high pressure on light fabric; `direct` is the unchanged explicit mode. |
| `--solver pbd\|xpbd` | `pbd` | Constraint solver variant. `xpbd` is an opt-in evaluation path; PBD remains recommended. |
| `--body-size s\|m\|l` | `m` | Avatar body size preset. |
| `--body-pose a-pose\|t-pose\|arms-down\|sitting` | `a-pose` | Avatar pose preset. |
| `--height-cm CM` | from body size | Custom avatar height in centimetres, 120..=230. Other custom measurements fill from the body size preset when omitted. |
| `--chest-cm CM` | from body size | Custom avatar chest circumference, 60..=170. |
| `--waist-cm CM` | from body size | Custom avatar waist circumference, 45..=160. |
| `--hip-cm CM` | from body size | Custom avatar hip circumference, 65..=180. |
| `--pose-blend FROM:TO:T` | none | Blend two poses, for example `a-pose:t-pose:0.45`; overrides `--body-pose`. `T` is 0..=1. |
| `--piece-fabric PIECE=FABRIC` | none | Per-piece fabric override, repeatable (for example `--piece-fabric shirt_front=silk`). Unknown piece ids are rejected. |
| `--frames N` | 0 | Capture a frame every N steps (0 disables frame capture; 1 captures every step). Frame 0 is the initial state and the final step is always captured when N > 0. |
| `--save-result PATH` | none | Write the full `SimulationResult` JSON, including captured frames and pattern positions. |
| `--summary PATH` | none | Write the `SummaryReport` JSON: metrics, sewing stats, output paths, and timings. |
| `--obj PATH` | none | Write the final mesh as triangle Wavefront OBJ. |
| `--obj-retopo PATH` | none | Write the all-quad retopologised OBJ with UV layout (zero leftover triangles). |
| `--retopo-quads N` | none | Quad budget for `--obj-retopo` (integer >= 4; default is 3x source triangles; seam constraints may keep the actual count above the target). |
| `--gltf PATH` | none | Write glTF 2.0 with an embedded base64 buffer. Requires `--frames` for baked animation; still valid without frames (static mesh). |
| `--glb PATH` | none | Write binary glTF (`.glb`). Requires `--frames` for baked animation; still valid without frames (static mesh). |
| `--fbx PATH` | none | Write an ASCII FBX 7.4 mesh (one object per piece, normals, UVs, material factors). |
| `--uv-mode seam-aware\|shelf` | `seam-aware` | UV layout for OBJ, retopo, FBX, glTF, and GLB outputs. |
| `--decimate N` | none | QEM edge-collapse decimation target triangle count (seam/boundary preserving). |
| `--remesh none\|uniform` | `none` | Optional uniform remesh pass; needs `--decimate` or `--remesh-edge-mm`. |
| `--remesh-edge-mm L` | none | Target edge length in millimetres for uniform remesh. |
| `--mesh-report PATH` | none | Write JSON export diagnostics: shelf vs selected UV distortion and mesh quality before/after. |
| `--obj-frames DIR` | none | Write one OBJ per captured frame into this directory (`cloth_0000.obj`, ...). Needs `--frames`. |
| `--animation-cache PATH` | none | Write the documented JSON animation cache. Needs `--frames`. |
| `--preview PATH` | none | Write the 1200 x 800 software SVG preview. |

`--save-result` is what `muslin export`, `muslin render`, and `muslin render-3d` consume. If you only need OBJ or SVG, `--obj` and `--preview` write them directly. glTF/GLB output includes morph targets and a STEP weight animation when frames were captured and the mesh is not decimated/remeshed; `--no-animation`, `--no-uvs`, `--no-colors`, and `--no-materials` are available on `export`. OBJ/FBX/glTF/GLB use seam-aware UVs by default; `--uv-mode shelf` selects the legacy shelf atlas.

The console summary prints particle and triangle counts, fabric mass, step settings, constraint counts (stretch, shear, bend, fold, stitch, tack), ground contact, mean drop, bounds, stretch error, stitch gap, final speed, kinetic energy, physics line (fabric, self-collision, body size/pose, custom measurements/pose blend when set, wind, pressure and mode, solver), measured local time, and output paths.

The JSON summary report has this shape (fields abridged):

```json
{
  "muslin_version": "0.5.0",
  "simulation": {
    "pattern_name": "Layered outfit",
    "particle_count": 1644,
    "triangle_count": 2830,
    "fabric": "cotton_poplin",
    "tack_constraint_count": 4,
    "fold_constraint_count": 112,
    "shear_constraint_count": 1631,
    "pressure_pa": 25.0,
    "pressure_mode": "direct",
    "solver": "pbd",
    "wind_speed_m_s": 4.0,
    "body_size": "medium",
    "body_pose": "a_pose",
    "result": "..."
  },
  "sewing": [{ "id": "shirt-left", "length_a_mm": 652.0, "stitch_constraints": 26 }],
  "outputs": {
    "result": "out/layered.sim.json",
    "summary": "out/layered.summary.json",
    "obj_retopo": "out/layered.retopo.obj",
    "gltf": "out/layered.gltf",
    "glb": "out/layered.glb",
    "obj_frames": "out/frames",
    "animation_cache": "out/layered.cache.json"
  },
  "timings_ms": { "simulation": 565.7, "total": 585.6 }
}
```

`timings_ms.simulation` is the time inside the solver. `timings_ms.total` covers the solver, JSON result, and mesh/SVG writes, up to the moment before the summary file itself is written. These are local wall-clock measurements from `std::time::Instant`; they are not a cross-machine benchmark.

## `muslin export`

```text
muslin export <RESULT.json> [--obj PATH] [--obj-retopo PATH] [--retopo-quads N] [--fbx PATH]
              [--gltf PATH] [--glb PATH] [--obj-frames-dir DIR] [--frame-prefix cloth]
              [--animation-cache PATH] [--uv-mode seam-aware|shelf] [--decimate N]
              [--remesh none|uniform] [--remesh-edge-mm L] [--mesh-report PATH]
              [--no-animation] [--no-uvs] [--no-colors] [--no-materials]
```

Loads a result saved by `simulate --save-result`, validates it, and writes one or more outputs. At least one output flag is required. Exporting from a saved result gives byte-identical output to the matching `simulate` output for the same result and options.

| Option | Description |
| --- | --- |
| `--obj PATH` | Triangle Wavefront OBJ (metres, Y up, smooth normals, seam-aware UVs, `usemtl` fabric names, one `g` group per piece) plus a sidecar `<stem>.mtl` and `mtllib` line. |
| `--obj-retopo PATH` | All-quad retopologised OBJ with seam-aware UVs (zero leftover triangles). |
| `--retopo-quads N` | Optional quad budget for retopo output (integer >= 4; default 3x source triangles; actual count can stay above the target when seam constraints block reduction). |
| `--fbx PATH` | ASCII FBX 7.4 mesh (one object per piece, normals, UVs, Lambert material factors). |
| `--gltf PATH` | glTF 2.0 `.gltf` with embedded binary buffer, normals, per-piece colors, seam-aware UVs, per-piece fabric PBR materials with `KHR_materials_sheen`, and baked morph-target animation when result frames exist and the mesh is not processed. |
| `--glb PATH` | Binary `.glb` version of the same glTF asset. |
| `--obj-frames-dir DIR` | One OBJ per captured frame, named `<prefix>_0000.obj`, `<prefix>_0001.obj`, ... Needs a result saved with frames. |
| `--frame-prefix PREFIX` | Prefix for per-frame OBJ names (default `cloth`). |
| `--animation-cache PATH` | JSON animation cache (`muslin-animation-cache` v1). Needs frames. |
| `--uv-mode seam-aware\|shelf` | UV layout method (default `seam-aware`). |
| `--decimate N` | QEM edge-collapse decimation target triangle count. |
| `--remesh none\|uniform` | Optional uniform remesh pass; needs `--decimate` or `--remesh-edge-mm`. |
| `--remesh-edge-mm L` | Target edge length in millimetres for uniform remesh. |
| `--mesh-report PATH` | Write JSON diagnostics: `uv_shelf`, `uv`, and `mesh` before/after quality. |
| `--no-animation`, `--no-uvs`, `--no-colors`, `--no-materials` | Omit those parts from glTF/GLB output. |

## `muslin import-pattern`

```text
muslin import-pattern <INPUT.svg|.dxf> [--output PATH] [--name NAME] [--scale X] [--layer N] [--no-sew] [--json]
```

Imports an SVG or DXF pattern file into a validated `.muslin` pattern: closed outlines become pieces, circular/closed holes become closed internal cut lines (`InternalLineKind::Hole`), grain lines are archived as grain internal lines, notches (`muslin-notch` / `MUSLIN_NOTCH`) and seam allowance rules (`muslin-seam-allowance` / `MUSLIN_SEAM_ALLOWANCE`, piece-level and per-edge) are restored, and matching piece edges within 0.5 mm become seam lines plus ordinary sewing relations (v1.7 arbitrary seam sewing, so imported pieces survive a drape). SVG user units are read as millimetres using the viewBox width; DXF uses its `$INSUNITS` declaration. `--scale` (default 1.0) applies an extra multiplier after unit conversion (including notch depth and allowance mm), `--layer` (default 0) assigns the collision layer, and `--no-sew` skips matching-edge seam lines and sewing relations. With `--output` the pattern is saved; with `--json` the import report prints as JSON. The human message and JSON report list `notch_count`, `seam_allowance_count` and every dropped field in `ignored_metadata` (for example SVG `<title>`, `<text>`, unknown `data-*`, presentation attributes; DXF header variables other than `$INSUNITS`, unsupported entities, extra group codes).

Sample round-trip files are kept in the repository: `examples/patterns/muslin_sample_tee.svg` and `examples/patterns/muslin_sample_tee.dxf` (2 pieces, 1 hole, 2 grain lines, 2 sewing relations each), and `examples/patterns/metadata_sample.svg` and `.dxf` (2 pieces, 1 grain line, 1 V notch, 3 allowance rules, with fields that are reported as ignored).

```sh
muslin import-pattern examples/patterns/muslin_sample_tee.svg --output /tmp/tee-from-svg.muslin --json
muslin import-pattern examples/patterns/muslin_sample_tee.dxf --scale 1.0 --layer 0
muslin simulate /tmp/tee-from-svg.muslin --avatar --steps 60 --spacing 30
```

Measured import time on host `k11fifbu5e` (Muslin 1.8.0, release CLI, median of 10 runs): SVG 0.069 ms (range 0.062–0.088 ms), DXF 0.048 ms (range 0.045–0.081 ms); process wall median including startup 1.70 ms SVG and 1.48 ms DXF. No cross-machine comparison is claimed.

## `muslin import-mesh`

```text
muslin import-mesh <INPUT.obj|.fbx|.json> [--output PATH] [--format json|obj|fbx] [--json]
```

Imports a Wavefront OBJ, ASCII FBX 7.4, or `muslin-mesh` JSON file, validates it, and prints vertex/triangle/group/material/UV/normal counts. With `--output`, rewrites it as mesh JSON, OBJ, or ASCII FBX (format inferred from the output extension unless `--format` is given). `--json` prints the summary as JSON. OBJ import reads `v`, `vt`, `vn`, `f` (triangles and convex polygons), `g`/`o`, and `usemtl`; `.mtl` files are not parsed. See [EXPORT.md](EXPORT.md) for the format matrix and FBX limits.

## `muslin render`

```text
muslin render <RESULT.json> --svg <OUTPUT.svg> [--width 1200] [--height 800]
```

Renders the software SVG preview from a saved result. Width must be 320..=4096 and height 240..=4096. This is the same renderer used by `simulate --preview`, with no GPU and no PBR.

## `muslin render-3d`

```text
muslin render-3d <RESULT.json> --png <OUTPUT.png> [OPTIONS]
```

Renders the 3D viewport (avatar mannequin, shaded cloth, studio floor and grid) from a saved result with wgpu, headlessly. No display server is needed. It uses the same `ViewportRenderer` as the app's 3D view and MCP `render_viewport`, and takes the avatar size and pose from the saved result's config.

| Option | Default | Description |
| --- | --- | --- |
| `--png PATH` | required | Output PNG path. |
| `--width N` | 1400 | Output width in pixels, 64..=4096. |
| `--height N` | 1400 | Output height in pixels, 64..=4096. |
| `--yaw DEG` | 24 | Orbit camera yaw in degrees; 0 looks at the front. |
| `--pitch DEG` | 7 | Orbit camera pitch in degrees. |
| `--distance M` | 3.55 | Orbit camera distance in metres. |
| `--target-y M` | 0.96 | Camera look-at height in metres. |
| `--fov DEG` | 30 | Vertical field of view in degrees. |
| `--no-avatar` | off | Do not draw the avatar mannequin. |
| `--no-floor` | off | Do not draw the studio floor and grid. |
| `--camera-preset PRESET` | none | Framing preset: `front`, `back`, `side`, or `three-quarter`. Overrides yaw/pitch/distance/target. |
| `--ortho` | off | Use an orthographic projection instead of perspective. |
| `--fit` | off | Fit the camera to the garment bounds from the result. |
| `--lighting PRESET` | `studio` | Lighting preset: `studio` (softbox), `dusk`, or `neutral`. |
| `--background STYLE` | `studio` | Background style: `studio`, `neutral`, or `clean`. |
| `--floor-style STYLE` | `grid` | Floor style: `grid`, `plain`, or `none`. |
| `--fabric NAME` | result fabric | Material preview override: `cotton-poplin`, `denim`, `silk`, `knit-jersey`, `wool`, `leather`, `organza`, `neoprene` (underscore aliases accepted). Patterns are procedural WGSL, not image textures. |
| `--overlay LIST` | none | Comma-separated overlays: `selection`, `seams`, `pins`, `tacks`, `collision`, `wireframe`, `measurements`, or `all`/`none`. |
| `--selected-piece N` | none | Piece index for the selection overlay and readout. |
| `--turntable N` | 0 | Render N turntable frames (1..=240) around the garment instead of a single PNG. |
| `--turntable-dir DIR` | `turntable` | Output directory for turntable frames. |
| `--turntable-prefix PREFIX` | `frame` | File prefix for turntable frames (`PREFIX_000.png` ...). |

The command prints the adapter name and PNG size. It needs a Vulkan-capable adapter; on machines without a GPU, Mesa lavapipe (`mesa-vulkan-drivers` plus `libvulkan1` on Debian/Ubuntu) works. If no adapter is available, the command exits with a clear error.

```sh
muslin simulate examples/layered.muslin --avatar --steps 90 --spacing 35 --substeps 2 \
  --iterations 8 --fabric cotton-poplin --wind-speed 4 --wind-direction 1,0,0.2 \
  --pressure 25 --pressure-pieces jacket_front,jacket_back --frames 15 \
  --save-result layered.sim.json --glb layered.glb --obj-retopo layered.retopo.obj \
  --obj-frames frames --animation-cache layered.cache.json
muslin render-3d layered.sim.json --png layered.png --width 1200 --height 1500 \
  --yaw 26 --pitch 8

# Clean studio showcase render with denim material preview.
muslin render-3d tshirt.sim.json --png studio-clean.png --width 900 --height 900 \
  --camera-preset three-quarter --lighting studio --background clean \
  --floor-style plain --fabric denim

# All inspection overlays with piece 0 selected.
muslin render-3d tshirt.sim.json --png overlays.png --width 900 --height 900 \
  --camera-preset front --overlay all --selected-piece 0

# Orthographic fit-to-garment and a 12-frame turntable.
muslin render-3d tshirt.sim.json --png ortho.png --camera-preset side --ortho --fit
muslin render-3d tshirt.sim.json --png turn.png --width 700 --height 700 \
  --camera-preset three-quarter --lighting studio --background neutral \
  --floor-style grid --turntable 12 --turntable-dir turn --turntable-prefix frame
```

## Pattern editing commands

These commands load a `.muslin` file, apply one validated edit, and write the pattern back. Each accepts `--output <PATH>` to write to a different file instead of overwriting the input. On error the input file is left unchanged.

| Command | Required options | Notes |
| --- | --- | --- |
| `add-piece` | `--id ID --width MM --height MM` | Adds a rectangle with seam lines `bottom`, `right`, `top`, `left`. Optional `--name`, `--x`, `--y`. |
| `rename-piece` | `--piece ID --name NAME` | Changes the display name. |
| `remove-piece` | `--piece ID` | Deletes the piece and removes sewing relations, pins, tacks, and pleats that reference it. |
| `set-point` | `--piece ID --field start\|to\|c1\|c2 --x X --y Y` | `--segment ID` is required for `to`, `c1`, and `c2`; omit it for `start`. Moving the closing vertex of a closed outline also updates the outline start. |
| `add-point` | `--piece ID --segment ID [--t 0.5]` | Splits a segment at `t` in 0.001..=0.999 and prints the new segment id (for example `bottom_1`). |
| `remove-point` | `--piece ID --segment ID` | Removes the vertex at the end of the segment and merges it with the next segment. |
| `set-segment` | `--piece ID --segment ID --kind line\|cubic` | Converts geometry; line to cubic creates handles at one-third and two-thirds. |
| `add-seam` | `--piece ID --id ID --segment ID...` | Repeat `--segment` for a contiguous chain. Optional `--name`. |
| `remove-seam` | `--piece ID --seam ID` | Removes a seam line that is not referenced by a sewing relation or pin; otherwise explains what still uses it. |
| `add-internal-line` | `--piece ID --id ID --x1 X --y1 Y --x2 X --y2 Y` | Straight line. Optional `--name`, `--kind guide\|dart\|grainline` (default `guide`). |
| `add-dart` | `--piece ID --id ID --apex X,Y --leg-a X,Y --leg-b X,Y` | Adds a full two-leg dart (internal line of kind `dart`). Optional `--name`, `--intake MM` (scales the legs around the apex to the requested intake), `--output`. |
| `set-dart` | `--piece ID --line ID` | Updates a full dart. Optional `--name`, `--intake MM`, `--apex X,Y`, `--leg-a X,Y`, `--leg-b X,Y`, `--output`. |
| `rotate-dart` | `--piece ID --line ID --degrees DEG` | Rotates a full dart about its apex (positive is counter-clockwise). Optional `--output`. |
| `transfer-dart` | `--piece ID --line ID --apex X,Y --at X,Y` | Moves a full dart to a new apex and mouth centre, keeping its intake. Optional `--output`. |
| `remove-internal-line` | `--piece ID --line ID` | Removes the internal line. |
| `add-sewing` | `--id ID --piece-a ID --seam-a ID --piece-b ID --seam-b ID` | Optional `--name`, `--reverse-b`, `--stage N` (0..=999, default 0; 0 is sewn first, higher stages are sewn later), `--start-step N`, `--release-step N`, `--output`. |
| `remove-sewing` | `--id ID` | Removes the sewing relation. |
| `set-sewing-stage` | `--id ID --stage N` | Sets the stage of a sewing relation (0..=999). Optional `--output`. |
| `set-sewing-timing` | `--id ID [--start-step N] [--release-step N] [--clear]` | Sets explicit 1-based start/release steps (release must be greater than start) or clears them with `--clear`. Optional `--output`. |
| `set-pin-release` | `--id ID --release-step N` or `--clear` | Sets or clears the 1-based release step of a pin group; released pins stop constraining the cloth. Optional `--output`. |
| `set-tack-release` | `--id ID --release-step N` or `--clear` | Sets or clears the 1-based release step of a tack; released tacks stop projecting. Optional `--output`. |
| `set-layer` | `--piece ID --layer N` | Layer order; higher numbers sit outside lower numbers (range -1000..=1000). |
| `add-tack` | `--id ID --piece ID --at X,Y --target-piece ID` plus `--target-point X,Y` **or** `--line-start X,Y --line-end X,Y` | Pins a point on one piece to a point or line segment on another. Optional `--name`. |
| `remove-tack` | `--id ID` | Removes the tack. |
| `add-pleat` | `--id ID --piece ID --start X,Y --end X,Y --width MM --depth MM [--kind knife\|box] [--count N]` | Adds knife or box pleats along the line from `start` to `end`; `--count` repeats parallel pleats at the width pitch (1..=64). Optional `--name`. |
| `remove-pleat` | `--id ID` | Removes the pleat. |

Example:

```sh
muslin new tshirt.muslin --template tshirt
muslin add-piece tshirt.muslin --id pocket --name "Chest pocket" \
  --width 120 --height 140 --x=-600 --y 0
muslin set-layer tshirt.muslin --piece pocket --layer 1
muslin add-tack tshirt.muslin --id pocket-tack --piece pocket --at=-540,120 \
  --target-piece front --target-point=-540,120
muslin remove-seam tshirt.muslin --piece pocket --seam top2
```

On the layered example:

```sh
muslin remove-pleat layered.muslin --id skirt-front-pleat-1
muslin add-pleat layered.muslin --id extra-pleat --piece skirt_front \
  --start=-240,160 --end=-240,360 --width 50 --depth 12
muslin add-tack layered.muslin --id extra-tack --piece skirt_front \
  --at=-240,300 --target-piece shirt_front --target-point=-240,300
muslin remove-internal-line layered.muslin --piece shirt_front --line waist-dart
```

## `muslin set-sewing-stage`

```text
muslin set-sewing-stage <PATTERN.muslin> --id ID --stage N [--output PATH]
```

Sets a sewing relation's stage (0 is sewn first; up to 999). Validation rejects stages above 999 and unknown ids. The input is overwritten unless `--output` is given.

## `muslin set-sewing-timing`

```text
muslin set-sewing-timing <PATTERN.muslin> --id ID [--start-step N] [--release-step N] [--clear] [--output PATH]
```

Sets explicit simulation steps for one sewing relation. `start_step` and `release_step` are 1-based; `release_step` must be greater than `start_step`. Explicit timing overrides the stage schedule for that relation: the stitch is inactive before `start_step`, active from `start_step`, and released from `release_step`. `--clear` removes both values, so the relation follows its stage again. The input is overwritten unless `--output` is given.

## `muslin set-pin-release`

```text
muslin set-pin-release <PATTERN.muslin> --id ID --release-step N [--output PATH]
muslin set-pin-release <PATTERN.muslin> --id ID --clear [--output PATH]
```

Sets or clears the release step of a pin group. The pin holds its particles through step `N - 1` and frees them from step `N`. `--clear` keeps the pin held for the whole run. The input is overwritten unless `--output` is given.

## `muslin set-tack-release`

```text
muslin set-tack-release <PATTERN.muslin> --id ID --release-step N [--output PATH]
muslin set-tack-release <PATTERN.muslin> --id ID --clear [--output PATH]
```

Sets or clears the release step of a tack. The tack projects through step `N - 1` and is skipped from step `N`. `--clear` keeps the tack active for the whole run. The input is overwritten unless `--output` is given.

## `muslin add-trim`, `list-trims`, `move-trim`, `remove-trim`

```text
muslin add-trim <PATTERN.muslin> --id ID --kind button|zipper|piping --piece PIECE (--seam SEAM | --line LINE)
  [--name NAME] [--spacing MM] [--size MM] [--offset MM] [--start MM] [--material PRESET] [--output PATH]
muslin list-trims <PATTERN.muslin> [--piece ID] [--json]
muslin move-trim <PATTERN.muslin> --id ID [--offset MM] [--start MM] [--spacing MM] [--size MM] [--material PRESET] [--output PATH]
muslin remove-trim <PATTERN.muslin> --id ID [--output PATH]
```

- `--seam` and `--line` are mutually exclusive; exactly one is required. The seam line or internal line must exist on the piece.
- `--spacing` defaults to 60 mm (button/teeth spacing), `--size` to 18 mm (button diameter, zipper width, piping diameter), `--offset`, `--start` to 0, and `--material` to `cotton_poplin`. Negative offsets use `--offset=-10`.
- `move-trim` needs at least one change option and updates the trim in place; validation runs after every edit.
- `list-trims --json` prints the trim array as saved in the `.muslin` file (`kind`, `attachment`, `seam`/`line`, `spacing_mm`, `size_mm`, `offset_mm`, `start_mm`, `material`).

## `muslin blocks` and `muslin add-block`

```text
muslin blocks list [--kind bodice|sleeve|skirt] [--size xs|s|m|l|xl] [--json]
muslin blocks show --kind KIND [--size SIZE] [--json]
muslin add-block <PATTERN.muslin> --kind KIND [--size SIZE] [--x MM] [--y MM] [--prefix ID] [--output PATH]
```

- The block library has 15 blocks: bodice, sleeve, and skirt in sizes XS, S, M, L, and XL, from fixed measurement charts.
- `add-block` inserts the block's pieces at `--x`, `--y` as normal editable pieces. Default piece ids are the block ids (`front`/`back`, `sleeve`, `skirt_front`/`skirt_back`); `--prefix custom` makes them `custom_front`, `custom_back`, and so on. Duplicate ids are rejected.
- Inserted blocks use ordinary edit commands (`rename-piece`, `set-point`, `add-seam`, `add-internal-line`, `add-dart`, ...).

## `muslin auto-fit`

```text
muslin auto-fit <PATTERN.muslin> [--max-iterations 2] [--steps N] [--spacing MM] [--substeps N] [--iterations N]
  [--fabric NAME] [--body-size s|m|l] [--body-pose a-pose|t-pose|arms-down|sitting]
  [--output PATH] [--result PATH] [--report PATH] [--json]
```

Runs the automatic fit loop on any pattern: the baseline (unchanged pattern) plus up to `--max-iterations` candidates (0..=4, default 2). Each retry widens width ease uniformly about X = 0 and scales length about Y = 0 (or the pattern's minimum Y near zero), simulates with the avatar on, critiques the result, and keeps the highest fit score (ties keep the earlier run). Defaults are 110 steps, 30 mm spacing, 2 substeps, 8 iterations, medium A-pose avatar, and the pattern's own fabric. Writes the best pattern to `--output` (or overwrites the input), the best simulation result to `--result`, and the full fit report to `--report`. `--json` prints the fit report as JSON. Auto-fit is uniform resizing, not point-level tailoring; see [AI.md](AI.md) for the fit metrics and score.

## `muslin validate`

```text
muslin validate <PATTERN.muslin> [--json]
```

Validates a pattern and prints either `Valid pattern: <path>` or every issue with its piece and segment ids. `--json` prints `{ "valid": bool, "issue_count": N, "issues": [{ "message", "piece_id", "segment_id" }] }`. Exits nonzero when the pattern has issues.

## `muslin library`

```text
muslin library list   [--dir DIR] [--json]
muslin library save   <PATTERN.muslin> [--name NAME] [--dir DIR] [--force] [--json]
muslin library open   <NAME> [--dir DIR] [--output PATH] [--json]
muslin library remove <NAME> [--dir DIR] [--json]
```

The library is a flat folder of `.muslin` files. `--dir` overrides the folder; otherwise `MUSLIN_LIBRARY` is used, else `~/.muslin/patterns`. Names are slugified to file names (`Core loop tee` -> `core-loop-tee.muslin`). `save` fails if the file exists unless `--force` is given. `open` accepts a display name, slug, or file name; without `--output` it prints the pattern summary. `remove` deletes the file.

## `muslin regression`

```text
muslin regression [--dir DIR] [--runs N] [--json] [--out FILE]
```

Runs every `*.scene.json` in `DIR` (default `examples/regression`) `N` times per scene (default 2). A scene file has `name`, optional `description`, `pattern` (relative to the scene file), and a partial `config` object; a `config.fabric` preset is applied first, then other fields override it. `body_size` uses `small`, `medium`, or `large`.

Each scene reports whether all runs had the same deterministic hash (FNV-1a 64 over nanometre-quantised final positions and counts), whether every run was stable (finite positions, max absolute coordinate <= 25 m, final max speed <= 100 m/s, mean stretch error < 0.5), per-run wall times, hash, particle/triangle counts, and final bounds. The command exits nonzero if any scene is nondeterministic or unstable. `--json` prints the full report; `--out FILE` writes it to a file. The report shape is `RegressionReport { schema_version, muslin_version, runs_per_scene, all_deterministic, all_stable, total_elapsed_ms, scenes }`.

```sh
muslin regression --dir examples/regression --runs 2
muslin regression --runs 2 --json --out regression.json
```

Instability fixes in v0.5.0: wind drag is now a backward-Euler update (stable at high wind on light fabric), self-collision grid coordinates clamp and saturate, and body collision ellipsoids stay inside the wrap radius. Results and timings are in [PERFORMANCE.md](PERFORMANCE.md); decisions are in [DECISIONS.md](DECISIONS.md) D-41 to D-43.

## `muslin mcp`

```text
muslin mcp [--load <PATTERN.muslin>]
```

Starts the MCP server on stdin/stdout. If `--load` is given, the pattern is loaded and validated before the server starts; a failure exits with status 1 and an error on stderr, with nothing on stdout. Once running, stdout contains only newline-delimited JSON-RPC messages. See [MCP.md](MCP.md).

## Batch scripts

```text
muslin batch <SCRIPT>
```

A batch script is UTF-8 text. One command per line. Blank lines and lines starting with `#` are ignored. Tokens are separated by whitespace. Use double or single quotes for values with spaces, for example `name="Two panel drape"`. A `#` outside quotes starts a comment. Backslash escapes the next character inside double quotes and outside quotes. An unterminated quote is an error.

The runner stops at the first failing line. The error includes the line number and command. Output lines are prefixed with `[line]`.

### Batch commands

| Command | Syntax | Notes |
| --- | --- | --- |
| `new` | `new <output> [template=drape\|panel\|tshirt\|layered] [name="..."] [force=true\|false]` | Fails if the file exists and `force` is not true. Sets the current pattern. |
| `open` | `open <input.muslin>` | Sets the current pattern and its source path. |
| `save` | `save <output.muslin>` | Saves the current pattern. |
| `simulate` | `simulate [key=value ...]` | All `simulate` options as `key=value`: `steps`, `spacing`, `substeps`, `iterations`, `friction`, `bend_stiffness`, `drop_height`, `avatar`, `fabric`, `thickness`, `shear_stiffness`, `self_collision`, `self_collision_margin`, `layer_gap`, `wind_speed`, `wind_direction=x,y,z`, `wind_gust`, `wind_gust_hz`, `pressure`, `pressure_pieces=a,b`, `body_size`, `body_pose`, `height_cm`, `chest_cm`, `waist_cm`, `hip_cm`, `pose_blend=from:to:t`, `piece_fabrics=piece=fabric,piece=fabric`, `pressure_mode`, `solver`, `sewing_ramp_steps`, `frames`, `save_result`, `summary`, `obj`, `obj_retopo`, `retopo_quads`, `gltf`, `glb`, `fbx`, `uv_mode`, `decimate`, `remesh`, `remesh_edge_mm`, `mesh_report`, `obj_frames`, `animation_cache`, `preview`. Options only, no positional arguments. Requires a current pattern. |
| `export` | `export <result.json> <output> [format=obj\|retopo\|fbx\|gltf\|glb] [animation=true\|false] [uvs=true\|false] [colors=true\|false] [materials=true\|false] [uv_mode=seam-aware\|shelf] [decimate=N] [remesh=none\|uniform] [remesh_edge_mm=X] [retopo_quads=N] [mesh_report=path]` | Exports from a saved result. `format` defaults to `obj`. |
| `import` | `import <input.obj\|.fbx\|.json> <output.json\|.obj\|.fbx> [format=json\|obj\|fbx]` | Imports and rewrites a mesh file. |
| `render` | `render <result.json> <output.svg> [width=1200] [height=800]` | Software SVG preview. |
| `render3d` | `render3d <result.json> <output.png> [width=1400] [height=1400] [yaw=24] [pitch=7] [distance=3.55] [target_y=0.96] [fov=30] [avatar=true] [floor=true] [no_avatar=true] [no_floor=true] [camera_preset=front|back|side|three-quarter] [ortho=false] [fit=false] [lighting=studio|dusk|neutral] [background=studio|neutral|clean] [floor_style=grid|plain|none] [fabric=denim] [overlay=all|none|seams,pins] [selected_piece=0] [turntable=0] [turntable_dir=DIR] [turntable_prefix=frame]` | wgpu 3D studio render. Needs a Vulkan-capable adapter. `no_avatar`/`no_floor` are aliases for `avatar=false`/`floor=false`. |
| `validate` | `validate` | Validates the current pattern and prints `Pattern is valid` or every issue with piece and segment ids. |
| `library` | `library action=list\|save\|open\|remove [name="..."] [dir=DIR] [output=PATH] [force=true\|false]` | Pattern library operations. `save` uses the current pattern (or `source=PATH`); `open` loads a library pattern as the current pattern; `list` prints entries. |
| `add_piece` | `add_piece id=ID width=MM height=MM [name="..."] [x=MM] [y=MM]` | Adds a rectangle with seam lines `bottom`, `right`, `top`, `left`. |
| `rename_piece` | `rename_piece piece=ID name="..."` | Renames a piece. |
| `remove_piece` | `remove_piece piece=ID` | Deletes a piece and references to it. |
| `set_point` | `set_point piece=ID [segment=ID] field=start\|to\|c1\|c2 x=MM y=MM` | Moves an outline point. |
| `add_point` | `add_point piece=ID segment=ID [t=0.5]` | Splits a segment and prints the new segment id. |
| `remove_point` | `remove_point piece=ID segment=ID` | Removes the vertex at the end of the segment. |
| `set_segment` | `set_segment piece=ID segment=ID kind=line\|cubic` | Converts segment geometry. |
| `add_seam` | `add_seam piece=ID id=ID segment=ID[,ID...] [name="..."]` | Adds a seam line. |
| `remove_seam` | `remove_seam piece=ID seam=ID` | Removes a seam line. |
| `add_internal_line` | `add_internal_line piece=ID id=ID x1=MM y1=MM x2=MM y2=MM [name="..."] [kind=guide\|dart\|grainline]` | Adds a straight internal line. |
| `remove_internal_line` | `remove_internal_line piece=ID line=ID` | Removes an internal line. |
| `add_sewing` | `add_sewing id=ID piece_a=ID seam_a=ID piece_b=ID seam_b=ID [name="..."] [reverse_b=true\|false] [stage=N] [start_step=N] [release_step=N]` | Adds a sewing relation (stage 0..=999, default 0). Optional timing sets explicit 1-based start/release steps (release > start). |
| `remove_sewing` | `remove_sewing id=ID` | Removes a sewing relation. |
| `set_sewing_stage` | `set_sewing_stage id=ID stage=N` | Sets a sewing relation's stage. |
| `set_layer` | `set_layer piece=ID layer=N` | Sets layer order. |
| `add_tack` | `add_tack id=ID piece=ID at=X,Y target_piece=ID target_point=X,Y` or `line_start=X,Y line_end=X,Y` | Adds a tack. |
| `remove_tack` | `remove_tack id=ID` | Removes a tack. |
| `add_pleat` | `add_pleat id=ID piece=ID start=X,Y end=X,Y width=MM depth=MM [kind=knife\|box] [count=N]` | Adds knife or box pleats; `count` repeats parallel pleats at the width pitch (1..=64). |
| `remove_pleat` | `remove_pleat id=ID` | Removes a pleat. |
| `status` | `status` | Prints the current pattern and last batch simulation (if any). |

Unknown commands, unknown options, and positional arguments in the wrong place are errors. Booleans accept `true`/`false`, `1`/`0`, `yes`/`no` (case-insensitive).

Example:

```text
new out/layered.muslin template=layered
simulate avatar=true steps=90 spacing=35 substeps=2 iterations=8 fabric=cotton-poplin \
  wind_speed=4 wind_direction=1,0,0.2 pressure=25 pressure_pieces=jacket_front,jacket_back \
  frames=15 save_result=out/layered.sim.json gltf=out/layered.gltf glb=out/layered.glb \
  obj_retopo=out/layered.retopo.obj obj_frames=out/frames animation_cache=out/layered.cache.json
export out/layered.sim.json out/layered-export.glb format=glb
render3d out/layered.sim.json out/layered.png width=1200 height=1500 yaw=26 pitch=8
status
```

(Batch lines are single lines; the backslash above is only for readability in this document and is not a batch syntax feature.)

## Interpreting solver output

- `Stretch error: max X%` is the largest relative change in any stretch-constraint edge compared with its rest length. Max values are often local short-edge artifacts near seams or shoulder caps; check the mean too. Measured v0.3.0 values are in [PERFORMANCE.md](PERFORMANCE.md).
- `stitch gap` is the distance between paired seam particles. Stitched seams are held together by zero-rest constraints. With sewing stages, stage 0 is held from step 1 and stage k starts being held at step `1 + ceil(ramp * k / (max_stage + 1))`, where `ramp` is `--sewing-ramp-steps` or the full step count; the simulation summary records `sewing_max_stage` and `sewing_ramp_steps`, and `stitch gap` only counts active stitches.
- `Ground contact` counts particles within 0.1 mm of the ground plane.
- `Physics: fabric ...` reports the active preset, self-collision toggle, body size and pose, wind speed, and pressure.
- The solver is PBD, not a validated fabric engineering model. Treat the output as a deterministic geometric drape, not certified cloth physics.

## v1.4.0 commands and options

- `muslin fabric list [--search QUERY] [--json]` lists the built-in 20-preset fabric library, optionally filtered by a search query (name, category, tags, description, aliases).
- `muslin fabric show NAME [--json]` prints one preset's parameters, colour, description, and tags.
- `muslin simulate ... --avatar-obj FILE` or `--avatar-gltf FILE` imports an OBJ, glTF, or GLB avatar instead of the mannequin; `--avatar-animation CLIP` selects a glTF/GLB animation clip to play during the simulation. Imported triangles must be outward-wound.
- `muslin new OUT --template stack` creates the three-layer stack template (base, middle, top on layers 0, 1, 2).
- Batch options: `avatar_obj`, `avatar_gltf`, `avatar_animation`; template `stack`.
- `simulate` and batch accept the 12 new fabric preset names.
- `muslin-editor` headless: `--avatar-file FILE`, `--avatar-animation CLIP`, `--hide-avatar`; demos `--ui-demo fabric-library`, `avatar-import`, `layers`.

## v1.5.0 commands and options

- `muslin add-trim`, `list-trims`, `move-trim`, `remove-trim` manage buttons, zippers, and piping attached to a seam or internal line.
- `muslin blocks list|show`, `add-block` browse and insert bodice, sleeve, and skirt blocks in XS-XL.
- `muslin add-pleat ... --kind knife|box --count N` and batch `add_pleat kind=... count=...` build knife or box pleats repeated at the width pitch.
- `muslin new OUT --template ensemble` (alias `shirt-skirt`) creates the block shirt, pleated skirt, zipper, buttons, piping, and waist tacks.
- Batch does not add trim or block commands; use the CLI edit commands or MCP tools for those.
- `muslin-editor` headless demos: `--ui-demo trim` and `--ui-demo blocks` open the ensemble in the Trim or Blocks panel state.

## v1.6.0 commands and options

- `muslin add-buttonhole <PATTERN> --piece PIECE --x MM --y MM [--id ID] [--name NAME] [--angle DEG] [--length MM] [--output PATH]`, `list-buttonholes [--piece ID] [--json]`, `remove-buttonhole --id ID`.
- `muslin fasten-button <PATTERN> --id TRIM [--buttonhole ID]`, `unfasten-button --id TRIM`, `set-zipper --id TRIM --open FRACTION` (0..=1).
- `muslin sew-block <PATTERN> --piece ID [--target ID] [--json]`, `unsew-block <PATTERN> --piece ID` (sleeve maps cap/underarm seams to armholes; generic blocks pair side/shoulder seams).
- `muslin simulate ... --rig-animation` forces frame capture and builds `SimulationResult.rig`; `export-rig <RESULT.json> --out PATH [--format json|gltf|glb]` writes rig data or an animated garment export.
- `muslin bench [--runs N] [--json PATH] [--markdown PATH] [--json-stdout]` runs the four fixed benchmark scenes and reports wall ms, CPU ms, peak RSS MiB, host, CPU count/model, and hashes. Measured report: `docs/benchmarks/v1.6.0.json`.
- MCP has 43 tools (eight new: `add_buttonhole`, `list_buttonholes`, `remove_buttonhole`, `fasten_button`, `unfasten_button`, `set_zipper`, `sew_block`, `unsew_block`); `run_simulation` accepts `rig_animation` and returns `rig`.

## v1.7.0 commands and options

- `muslin sew-seams <PATTERN> --piece-a PIECE --seam-a SEAM --piece-b PIECE --seam-b SEAM [--name NAME] [--reverse-b] [--output PATH]` sews any seam line to any other seam line on any piece (including two seams on one piece). `unsew-seams <PATTERN> --id ID` removes the relation. `list-sewing <PATTERN> [--json]` lists every relation with both seam lines, stage, timing, and whether both seams exist.
- `muslin rig list <RESULT.json|RIG.json>` lists joints, IK handles, and clips.
- `muslin rig add-joint <FILE> --name NAME --x X --y Y [--z Z] [--parent INDEX] [--output PATH]`; `remove-joint <FILE> --joint NAME|INDEX [--output PATH]` remaps skin, clips, and handles; `move-joint <FILE> --joint NAME|INDEX --x X --y Y --z Z`; `rename-joint <FILE> --joint NAME|INDEX --name NAME`; `set-parent <FILE> --joint NAME|INDEX [--parent INDEX] [--root]`. Negative coordinates are accepted.
- `muslin rig add-ik <FILE> --id ID --joint NAME|INDEX --x X --y Y --z Z [--chain-root INDEX]`; `solve-ik <FILE> --id ID [--clip CLIP]` solves the CCD IK handle and writes the pose into the clip.
- `muslin rig retarget <TARGET> --source SOURCE_FILE --clip CLIP [--name NEW] [--output PATH]` retargets a clip from another rig by matching joint names.
- `muslin export-rig <RESULT.json> --out PATH [--format json|gltf|glb]` exports the edited rig (skin and clips) after rig edits; glTF/GLB export stays valid.
- Editor `--ui-demo rig` opens the Rig panel; `--ui-demo trim`, `--ui-demo blocks`, and `--ui-demo rig` work in the live window too. The Trim panel shows zipper teeth open/total, slider and pull positions, rigid trim body counts and contacts solved; the Blocks panel has Seam A / Seam B arbitrary seam combos, Sew seams, and unsew; the Rig panel edits joints, IK handles, retargets, and exports.
- MCP has 49 tools (six new: `sew_seams`, `unsew_seams`, `list_sewing`, `edit_rig`, `retarget_rig`, `export_rig`).
- Benchmark report for v1.7.0: `docs/benchmarks/v1.7.0.json` (same fixed scenes; `ensemble_trims_avatar_60` 612.0 ms wall on `rqsekr2v1k`, vs 450.7 ms v1.6.0 baseline on the same VM).

## v1.8.0 commands and options

- `muslin import-pattern` reads SVG and DXF pattern files (pieces, holes, grain lines), creates matching-edge seam lines and sewing relations, and writes a `.muslin` pattern. See the section above and [EXPORT.md](EXPORT.md#v180-pattern-import-and-export).
- `muslin simulate` accepts repeatable `--layer-fabric LAYER=FABRIC` and `--layer-pressure LAYER=SCALE` (0..=2) for layered garments with independent per-layer fabric and padded-pressure scaling, plus `--body-motion walk|turn` and `--motion-cycles N` for the procedural walk/turn rig cycle. `--frames N` captures every N steps for before/after frame inspection; use `--save-result` and `--summary` to read `layer_settings` and `body_motion_*` fields.
- The editor adds the pattern import dialog, the Layer stack panel (per-layer fabric combo, pressure drag value 0..2x, Body motion combo and Cycles), and timeline playback controls (play/pause, previous/next frame, loop, speed cycle 0.5x/1x/2x). New live/headless demo states: `--ui-demo pattern`, `--ui-demo layer-stack`, `--ui-demo motion`.
- MCP has 50 tools: `import_pattern` is new, and `run_simulation` accepts `layer_settings`, `body_motion`, and `body_motion_cycles`.
- Benchmark report for v1.8.0: `docs/benchmarks/v1.8.0.json` (five runs per scene on host `k11fifbu5e`; includes `pressure_layers_1/2/3` and `motion_still_45`/`motion_walk_45`/`motion_turn_45`; self-collision before/after is in [PERFORMANCE.md](PERFORMANCE.md#v180-measurements-2026-12-22)).

## v1.9.0 commands and options

- `muslin grade table [--json]` prints the XS-XXL measurement table (bust, waist, hip, shoulder, back length in cm). `muslin grade rules --base SIZE [--json]` lists per-size rules, deltas, and scale factors. `muslin grade apply INPUT --base SIZE --size TARGET [--output PATH] [--json]` writes the graded pattern (default `<stem>-<target>.muslin`). `muslin grade nest INPUT --base SIZE [--sizes XS,S,...] [--spacing MM] [--output PATH] [--json]` writes one copy per size (default all six, 40 mm gap, `<stem>-nest.muslin`).
- `muslin export-pattern INPUT --output PATH` writes `.svg` or `.dxf` (by extension) with outlines, seams, internal lines, darts, and pleats plus embedded pattern metadata; `import-pattern` restores exported files exactly.
- `muslin move-dart INPUT --piece P --id ID --dx MM --dy MM [--output]`, `resize-dart INPUT --piece P --id ID [--intake MM] [--length MM] [--output]`, `remove-dart INPUT --piece P --id ID [--output]`.
- `muslin move-pleat INPUT --id PLEAT --dx --dy`, `resize-pleat INPUT --id PLEAT [--width MM] [--depth MM]`, `set-pleat-spacing INPUT --id PLEAT --spacing MM`, `set-pleat-fold INPUT --id PLEAT [--kind knife|box] [--fold-direction -1|0|1]`. `add-pleat` accepts `--spacing` (default 0 = width pitch) and `--fold-direction` (default 1); batch `add_pleat` accepts `spacing=` and `fold_direction=`.
- `muslin import-motion INPUT [--name] [--speed --start --duration --fps] [--rig-result RESULT --rig-output PATH --clip-name NAME] [--output CLIP.json] [--json]` imports BVH or ASCII FBX (or a saved clip JSON), retimes it, prints the summary, optionally writes a MotionClip JSON, and optionally retargets onto a result's rig.
- `muslin retime-motion INPUT --output CLIP.json [--speed --start --duration --fps] [--json]`; `muslin blend-motion A B --weight W [--name NAME] --output CLIP.json [--json]`; `muslin retarget-motion INPUT --rig-result RESULT [--rig-output PATH --clip-name NAME] [--json]`.
- Samples: `examples/motion/walk.bvh` (13 joints, 31 frames, 30 fps) and `examples/motion/wave.fbx` (ASCII FBX animation, 13 models, 31 frames, 30 fps).
- MCP has 58 tools (eight new: `grade_table`, `grade_rules`, `grade_pattern`, `export_pattern`, `import_motion`, `retime_motion`, `blend_motion`, `apply_motion_to_rig`).
- Editor `--ui-demo grading`, `dart-pleat`, and `motion-import` open the new panels; screenshots `assets/showcase/v19-*.png`.

## v2.0.0 commands and options

- `muslin generate [PROMPT]` / `muslin generate --spec FILE` and `muslin generate-sketch <INPUT>` run the full offline workflow and write 14 files; flags and outputs are documented above.
- MCP has 64 tools (six new: `generate_garment`, `generate_from_sketch`, `retopologize_mesh`, `unwrap_uv`, `bake_fabric_texture`, `export_textured_mesh`).
- Editor `--mode ai` opens AI Studio; demos `--ui-demo generate`, `generate-input`, `generate-pattern`, `generate-sew`, `generate-sim`, `generate-retopo`, `generate-uv`, `generate-texture`, `generate-export`; screenshots `assets/showcase/v20-{ai,retopo}-{light,dark}.png`.
- Main CI stays on `macos-15-intel`; the v1.9.0 tag was not moved.

## v2.1.0 commands and options

- `muslin uv-edit INPUT --action mark-seam|unmark-seam|islands|move-island|rotate-island|scale-island|repack|overlap|undo|redo [--a A --b B] [--island N] [--dx --dy] [--degrees D] [--factor F] [--steps N] [--spacing MM] [--substeps N] [--iterations N] [--no-avatar] [--no-save] [--state-out FILE.uv.json]`. Edits the manual UV edit document saved inside the pattern `.muslin`; prints JSON by default.
- `muslin add-notch INPUT --piece P --segment S --t T [--kind single|double|v] [--depth MM] [--label L] [--id ID] [-o OUT]`; `muslin set-notch INPUT --id ID [--segment S] [--t T] [--kind ...] [--depth MM] [--label L] [-o OUT]`; `muslin remove-notch INPUT --id ID [-o OUT]`; `muslin list-notches INPUT [--json]`.
- `muslin set-seam-allowance INPUT --piece P --mm MM [--segment S] [-o OUT]` (omit `--segment` for the whole piece; `--mm 0` removes the rule); `muslin list-seam-allowances INPUT [--json]`.
- `muslin retopologize INPUT [--mode field-aligned|target-edge] [--target-edge-mm MM] [--uv-mode seam-aware|shelf] [--steps --spacing --substeps --iterations --no-avatar] [-o OUT.obj] [--json]`. Field-aligned reports mode, edge loops, boundary edges, surface distance (mean/max), and field alignment; target-edge keeps the original mode and is not given a field-alignment metric.
- `muslin generate` and `muslin generate-sketch` accept `--retopo-mode target-edge|field-aligned` (default `field-aligned`) and report the same retopo metrics in the retopo step.
- MCP has 80 tools (16 new: `uv_mark_seam`, `uv_unmark_seam`, `uv_move_island`, `uv_rotate_island`, `uv_scale_island`, `uv_repack`, `uv_undo`, `uv_redo`, `uv_list_islands`, `uv_overlap`, `add_notch`, `set_notch`, `remove_notch`, `list_notches`, `set_seam_allowance`, `list_seam_allowances`); `retopologize_mesh` accepts `mode` and `relax_iterations`.
- Editor `--ui-demo generate-uv-edit`, `generate-retopo`, `pattern-markings`; screenshots `assets/showcase/v21-*.png`. Main CI stays on `macos-15-intel`; `v1.9.0` and `v2.0.0` tags were not moved.
- Benchmarks: `muslin bench --runs 5 --json docs/benchmarks/v2.1.0.json --markdown docs/benchmarks/v2.1.0.md`; workflow/edit measurements in `docs/benchmarks/v2.1.0-workflows.{json,md}` on VM `w8f40yayit`.
