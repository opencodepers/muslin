# Muslin CLI reference (v0.2.0)

`muslin` is a single binary with the headless tools and the built-in MCP server. It exits with status `0` on success and `1` on failure. Errors go to stderr with an `error:` prefix. Normal output goes to stdout, except in `muslin mcp`, where stdout carries JSON-RPC frames only.

All commands that write files create missing parent directories. The global flags `--help` and `--version` are available at every level.

```text
muslin --version
muslin --help
muslin <command> --help
```

Negative numeric values must use the `--flag=-value` form (for example `--x=-600` or `--yaw=-65`), because clap treats a leading `-` as a flag.

## Commands

| Command | Purpose |
| --- | --- |
| `new` | Create a pattern file from a built-in template |
| `open` | Load, validate, and summarise a pattern file |
| `simulate` | Run the cloth solver headlessly and write optional outputs |
| `export` | Write an OBJ mesh from a saved simulation result |
| `render` | Write an SVG preview from a saved simulation result |
| `render-3d` | Render the 3D viewport (avatar and cloth) to a PNG headlessly with wgpu |
| `add-piece` | Add a rectangular piece to a pattern file |
| `rename-piece` | Rename a piece in a pattern file |
| `set-point` | Move an outline point (start, segment end, or cubic control point) |
| `add-point` | Insert a point on an outline segment at parameter `t` |
| `remove-point` | Remove the vertex at the end of an outline segment |
| `set-segment` | Convert an outline segment between line and cubic Bezier |
| `add-seam` | Add a seam line naming one or more outline segments |
| `add-internal-line` | Add a straight internal line (guide, dart, or grain line) |
| `add-sewing` | Sew two seam lines together |
| `batch` | Run a script of Muslin commands |
| `mcp` | Serve Model Context Protocol over stdio |

## Desktop app (`muslin-editor`)

The desktop app is a separate binary in the `muslin-app` crate. It opens with the built-in T-shirt example and runs the avatar simulation in a worker thread.

```text
muslin-editor [pattern.muslin]
muslin-editor --screenshot <out.png> [--mode studio|3d|2d] [--frame last|mid|first]
              [--width 1600] [--height 1000] [--yaw DEG --pitch DEG --distance M]
              [--pattern FILE]
```

- **Window mode:** `muslin-editor` or `muslin-editor pattern.muslin` opens a native window. It needs a display server and a Vulkan-capable graphics stack.
- **Headless screenshot mode:** `--screenshot <out.png>` runs the real app UI through an offscreen `egui_wgpu` target and writes a PNG without a display server. `--mode` selects `studio` (default), `3d`, or `2d`. `--frame` selects the timeline frame (`last` default, `mid`, `first`). `--yaw`, `--pitch`, and `--distance` set the 3D orbit camera. `--pattern` loads a specific pattern file.
- The screenshot path runs the simulation synchronously before rendering the UI. On software Vulkan (llvmpipe) this takes several seconds for the T-shirt; see [PERFORMANCE.md](PERFORMANCE.md).

## `muslin new`

```text
muslin new <OUTPUT> [--template drape|panel|tshirt] [--name NAME] [--force]
```

| Option | Default | Description |
| --- | --- | --- |
| `--template` | `drape` | `drape`: two 300 x 500 mm panels sewn along a centre seam, pinned along both top edges. `panel`: one 300 x 400 mm panel pinned along its top edge. `tshirt`: four pieces (front, back, two sleeves) with ten sewing relations for the avatar. |
| `--name` | template name | Pattern display name. |
| `--force` | off | Overwrite an existing output file. Without it, an existing file is an error. |

The file is validated before writing. Example:

```sh
muslin new examples/out/tshirt.muslin --template tshirt --name "T-shirt on avatar"
```

## `muslin open`

```text
muslin open <INPUT> [--json]
```

Loads and validates a `.muslin` file and prints a summary: name, units, piece/seam/internal/sewing/pin counts, and total flattened area. `--json` prints the `PatternSummary` object as pretty JSON. This command does not open a GUI.

## `muslin simulate`

```text
muslin simulate <INPUT> [OPTIONS]
```

Runs the solver on the pattern and prints a summary. All outputs are optional. Flags not given use the defaults in [SPEC.md](SPEC.md#61-configuration-defaults).

| Option | Default | Description |
| --- | --- | --- |
| `--steps N` | 180 | Number of time steps. |
| `--spacing MM` | 25 | Mesh target spacing in millimetres, 2..=200. |
| `--substeps N` | 2 | Solver substeps per time step. |
| `--iterations N` | 8 | Constraint iterations per substep. |
| `--friction X` | 0.35 | Ground friction factor, 0..=1. |
| `--bend-stiffness X` | 0.15 | Bend projection stiffness, 0..=1. |
| `--drop-height M` | 0.22 | Initial flat layout height above ground, in metres. |
| `--avatar` | off | Wrap the garment around the avatar mannequin and collide it with the body. Use with the `tshirt` template. |
| `--save-result PATH` | none | Write the full `SimulationResult` JSON. |
| `--summary PATH` | none | Write the `SummaryReport` JSON: metrics, sewing stats, output paths, and timings. |
| `--obj PATH` | none | Write the final mesh as Wavefront OBJ. |
| `--preview PATH` | none | Write the 1200 x 800 software SVG preview. |

`--save-result` is what `muslin export`, `muslin render`, and `muslin render-3d` consume. If you only need OBJ or SVG, `--obj` and `--preview` write them directly.

The console summary prints particle and triangle counts, fabric mass, step settings, constraint counts, ground contact count, mean drop, bounds, stretch error, stitch gap, final speed, kinetic energy, measured local time, and output paths. The JSON summary report has this shape:

```json
{
  "muslin_version": "0.2.0",
  "simulation": { "pattern_name": "...", "particle_count": 1410, "...": "..." },
  "sewing": [
    {
      "id": "side-left",
      "length_a_mm": 652.0,
      "length_b_mm": 652.0,
      "stitch_constraints": 26,
      "...": "..."
    }
  ],
  "outputs": {
    "result": "out/tshirt.sim.json",
    "summary": "out/tshirt.summary.json",
    "obj": "out/tshirt.obj",
    "preview": "out/tshirt.svg"
  },
  "timings_ms": { "simulation": 6365.5, "total": 6372.8 }
}
```

`timings_ms.simulation` is the time inside the solver. `timings_ms.total` covers the solver, JSON result, OBJ, and SVG writes, up to the moment before the summary file itself is written. These are local wall-clock measurements from `std::time::Instant`; they are not a cross-machine benchmark.

## `muslin export`

```text
muslin export <RESULT.json> --obj <OUTPUT.obj>
```

Loads a result saved by `simulate --save-result`, validates it, and writes Wavefront OBJ (metres, Y up, smooth normals, one `g` group per piece). Exporting from a saved result gives byte-identical output to `simulate --obj` for the same result.

## `muslin render`

```text
muslin render <RESULT.json> --svg <OUTPUT.svg> [--width 1200] [--height 800]
```

Renders the software SVG preview from a saved result. Width must be 320..=4096 and height 240..=4096. This is the same renderer used by `simulate --preview`, with no GPU and no PBR.

## `muslin render-3d`

```text
muslin render-3d <RESULT.json> --png <OUTPUT.png> [OPTIONS]
```

Renders the 3D viewport (avatar mannequin, shaded cloth, studio floor and grid) from a saved result with wgpu, headlessly. No display server is needed. It uses the same `ViewportRenderer` as the app's 3D view and MCP `render_viewport`.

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

The command prints the adapter name and PNG size. It needs a Vulkan-capable adapter; on machines without a GPU, Mesa lavapipe (`mesa-vulkan-drivers` plus `libvulkan1` on Debian/Ubuntu) works. If no adapter is available, the command exits with a clear error.

```sh
muslin simulate tshirt.muslin --avatar --steps 240 --spacing 25 --iterations 12 \
  --save-result tshirt.sim.json
muslin render-3d tshirt.sim.json --png tshirt.png --width 1200 --height 1500 \
  --yaw 24 --pitch 7 --distance 3.55
muslin render-3d tshirt.sim.json --png tshirt-side.png --yaw=-65
```

## Pattern editing commands

These commands load a `.muslin` file, apply one validated edit, and write the pattern back. Each accepts `--output <PATH>` to write to a different file instead of overwriting the input. On error the input file is left unchanged.

| Command | Required options | Notes |
| --- | --- | --- |
| `add-piece` | `--id ID --width MM --height MM` | Adds a rectangle with seam lines `bottom`, `right`, `top`, `left`. Optional `--name`, `--x`, `--y`. |
| `rename-piece` | `--piece ID --name NAME` | Changes the display name. |
| `set-point` | `--piece ID --field start\|to\|c1\|c2 --x X --y Y` | `--segment ID` is required for `to`, `c1`, and `c2`; omit it for `start`. Moving the closing vertex of a closed outline also updates the outline start. |
| `add-point` | `--piece ID --segment ID [--t 0.5]` | Splits a segment at `t` in 0.001..=0.999 and prints the new segment id (for example `bottom_1`). |
| `remove-point` | `--piece ID --segment ID` | Removes the vertex at the end of the segment and merges it with the next segment. |
| `set-segment` | `--piece ID --segment ID --kind line\|cubic` | Converts geometry; line to cubic creates handles at one-third and two-thirds. |
| `add-seam` | `--piece ID --id ID --segment ID...` | Repeat `--segment` for a contiguous chain. Optional `--name`. |
| `add-internal-line` | `--piece ID --id ID --x1 X --y1 Y --x2 X --y2 Y` | Straight line. Optional `--name`, `--kind guide\|dart\|grainline` (default `guide`). |
| `add-sewing` | `--id ID --piece-a ID --seam-a ID --piece-b ID --seam-b ID` | Optional `--name`, `--reverse-b`. |

Example:

```sh
muslin new tshirt.muslin --template tshirt
muslin add-piece tshirt.muslin --id pocket --name "Chest pocket" \
  --width 120 --height 140 --x=-600 --y 0
muslin set-point tshirt.muslin --piece pocket --segment right --field to --x=-580 --y 140
muslin add-point tshirt.muslin --piece pocket --segment bottom --t 0.5
muslin set-segment tshirt.muslin --piece pocket --segment top --kind cubic
muslin add-internal-line tshirt.muslin --piece pocket --id dart1 --kind dart \
  --x1=-540 --y1 20 --x2=-540 --y2 120
muslin add-seam tshirt.muslin --piece pocket --id top2 --segment top
muslin add-sewing tshirt.muslin --id pocket-sew --piece-a pocket --seam-a top2 \
  --piece-b front --seam-b side_left --reverse-b
```

CLI gaps: there are no CLI commands yet for `remove-seam`, `remove-internal-line`, or piece deletion; the MCP `edit_piece` tool supports the remove actions.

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
| `new` | `new <output> [template=drape\|panel\|tshirt] [name="..."] [force=true\|false]` | Fails if the file exists and `force` is not true. Sets the current pattern. |
| `open` | `open <input.muslin>` | Sets the current pattern and its source path. |
| `save` | `save <output.muslin>` | Saves the current pattern. |
| `simulate` | `simulate [steps=N] [spacing=MM] [substeps=N] [iterations=N] [friction=X] [bend_stiffness=X] [drop_height=M] [save_result=PATH] [summary=PATH] [obj=PATH] [preview=PATH]` | Options only, no positional arguments. Requires a current pattern. No `avatar` option yet. |
| `export` | `export <result.json> <output.obj>` | Two positional paths. |
| `render` | `render <result.json> <output.svg> [width=1200] [height=800]` | Two positional paths. |
| `status` | `status` | Prints the current pattern and last batch simulation (if any). |

Unknown commands, unknown options, and positional arguments in the wrong place are errors. Booleans accept `true`/`false`, `1`/`0`, `yes`/`no` (case-insensitive). Batch has no `render3d` command and no `avatar` option yet; use the CLI directly for those.

Example (`examples/batch.muslin-script`, run from the repository root):

```text
open examples/two-panel-drape.muslin
simulate steps=180 spacing=25 save_result=examples/out/drape.sim.json summary=examples/out/drape.summary.json obj=examples/out/drape.obj preview=examples/out/drape.svg
export examples/out/drape.sim.json examples/out/drape-export.obj
render examples/out/drape.sim.json examples/out/drape-render.svg width=1200 height=800
status
```

## Interpreting solver output

- `Stretch error: max X%` is the largest relative change in any stretch-constraint edge compared with its rest length. With the defaults, the measured drape gives 0.833% max and 0.100% mean. The T-shirt on the avatar gives 0.938% mean and 65.968% max; the maximum is a local artifact on short sleeve-cap edges (see [DECISIONS.md](DECISIONS.md#d-22-stretch-metric-caveat-for-the-t-shirt)).
- `stitch gap` is the distance between paired seam particles. Stitched seams are held together by zero-rest constraints; the measured drape reports 0.000 mm and the T-shirt reports 0.650 mm max / 0.031 mm mean.
- `Ground contact` counts particles within 0.1 mm of the ground plane. The T-shirt on the avatar reports 0 because it hangs on the mannequin.
- The solver is PBD, not a validated fabric engineering model. Treat the output as a deterministic geometric drape, not certified cloth physics.
