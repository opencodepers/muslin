# Muslin CLI reference (v0.1.0)

`muslin` is a single binary with the headless tools and the built-in MCP server. It exits with status `0` on success and `1` on failure. Errors go to stderr with an `error:` prefix. Normal output goes to stdout, except in `muslin mcp`, where stdout carries JSON-RPC frames only.

All commands that write files create missing parent directories. The global flags `--help` and `--version` are available at every level.

```text
muslin --version
muslin --help
muslin <command> --help
```

## Commands

| Command | Purpose |
| --- | --- |
| `new` | Create a pattern file from a built-in template |
| `open` | Load, validate, and summarise a pattern file |
| `simulate` | Run the cloth solver headlessly and write optional outputs |
| `export` | Write an OBJ mesh from a saved simulation result |
| `render` | Write an SVG preview from a saved simulation result |
| `batch` | Run a script of Muslin commands |
| `mcp` | Serve Model Context Protocol over stdio |

### `muslin new`

```text
muslin new <OUTPUT> [--template drape|panel] [--name NAME] [--force]
```

| Option | Default | Description |
| --- | --- | --- |
| `--template` | `drape` | `drape`: two 300 x 500 mm panels sewn along a centre seam, pinned along both top edges. `panel`: one 300 x 400 mm panel pinned along its top edge. |
| `--name` | template name | Pattern display name. |
| `--force` | off | Overwrite an existing output file. Without it, an existing file is an error. |

The file is validated before writing. Example:

```sh
muslin new examples/out/drape.muslin --name "Drape study" --template drape
```

### `muslin open`

```text
muslin open <INPUT> [--json]
```

Loads and validates a `.muslin` file and prints a summary: name, units, piece/seam/internal/sewing/pin counts, and total flattened area. `--json` prints the `PatternSummary` object as pretty JSON. This command does not open a GUI.

### `muslin simulate`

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
| `--save-result PATH` | none | Write the full `SimulationResult` JSON. |
| `--summary PATH` | none | Write the `SummaryReport` JSON: metrics, sewing stats, output paths, and timings. |
| `--obj PATH` | none | Write the final mesh as Wavefront OBJ. |
| `--preview PATH` | none | Write the 1200 x 800 software SVG preview. |

`--save-result` is what `muslin export` and `muslin render` consume. If you only need OBJ or SVG, `--obj` and `--preview` write them directly.

The console summary prints particle and triangle counts, fabric mass, step settings, constraint counts, ground contact count, mean drop, bounds, stretch error, stitch gap, final speed, kinetic energy, measured local time, and output paths. The JSON summary report has this shape:

```json
{
  "muslin_version": "0.1.0",
  "simulation": { "pattern_name": "...", "particle_count": 546, "...": "..." },
  "sewing": [
    {
      "id": "centre-seam",
      "length_a_mm": 500.0,
      "length_b_mm": 500.0,
      "stitch_constraints": 21,
      "...": "..."
    }
  ],
  "outputs": {
    "result": "out/drape.sim.json",
    "summary": "out/drape.summary.json",
    "obj": "out/drape.obj",
    "preview": "out/drape.svg"
  },
  "timings_ms": { "simulation": 125.3, "total": 128.0 }
}
```

`timings_ms.simulation` is the time inside the solver. `timings_ms.total` covers the solver, JSON result, OBJ, and SVG writes, up to the moment before the summary file itself is written. These are local wall-clock measurements from `std::time::Instant`; they are not a cross-machine benchmark.

### `muslin export`

```text
muslin export <RESULT.json> --obj <OUTPUT.obj>
```

Loads a result saved by `simulate --save-result`, validates it, and writes Wavefront OBJ (metres, Y up, smooth normals, one `g` group per piece). Exporting from a saved result gives byte-identical output to `simulate --obj` for the same result.

### `muslin render`

```text
muslin render <RESULT.json> --svg <OUTPUT.svg> [--width 1200] [--height 800]
```

Renders the software SVG preview from a saved result. Width must be 320..=4096 and height 240..=4096. This is the same renderer used by `simulate --preview`, with no GPU and no PBR.

### `muslin mcp`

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
| `new` | `new <output> [template=drape\|panel] [name="..."] [force=true\|false]` | Fails if the file exists and `force` is not true. Sets the current pattern. |
| `open` | `open <input.muslin>` | Sets the current pattern and its source path. |
| `save` | `save <output.muslin>` | Saves the current pattern. |
| `simulate` | `simulate [steps=N] [spacing=MM] [substeps=N] [iterations=N] [friction=X] [bend_stiffness=X] [drop_height=M] [save_result=PATH] [summary=PATH] [obj=PATH] [preview=PATH]` | Options only, no positional arguments. Requires a current pattern. |
| `export` | `export <result.json> <output.obj>` | Two positional paths. |
| `render` | `render <result.json> <output.svg> [width=1200] [height=800]` | Two positional paths. |
| `status` | `status` | Prints the current pattern and last batch simulation (if any). |

Unknown commands, unknown options, and positional arguments in the wrong place are errors. Booleans accept `true`/`false`, `1`/`0`, `yes`/`no` (case-insensitive).

Example (`examples/batch.muslin-script`, run from the repository root):

```text
open examples/two-panel-drape.muslin
simulate steps=180 spacing=25 save_result=examples/out/drape.sim.json summary=examples/out/drape.summary.json obj=examples/out/drape.obj preview=examples/out/drape.svg
export examples/out/drape.sim.json examples/out/drape-export.obj
render examples/out/drape.sim.json examples/out/drape-render.svg width=1200 height=800
status
```

## Interpreting solver output

- `Stretch error: max X%` is the largest relative change in any stretch-constraint edge compared with its rest length. With the defaults, the measured drape gives 0.833% max and 0.100% mean.
- `stitch gap` is the distance between paired seam particles. Stitched seams are held together by zero-rest constraints, so the measured template reports 0.000 mm.
- `Ground contact` counts particles within 0.1 mm of the ground plane.
- The solver is PBD, not a validated fabric engineering model. Treat the output as a deterministic geometric drape, not certified cloth physics.
