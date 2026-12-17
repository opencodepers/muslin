# Muslin CLI reference (v0.1.0)

Binary: `muslin` (`muslin.exe` on Windows). It is headless: no window, no GPU, no network. Every command writes its normal output to stdout, errors to stderr, and exits 0 on success or 1 on failure. `--help` and `--version` work on the top-level command and every subcommand.

```text
muslin <COMMAND>

  new        Create a .muslin pattern from a built-in template
  open       Validate and summarise a .muslin file
  simulate   Mesh and drape a pattern headlessly, optionally writing outputs
  export     Write an OBJ mesh from a saved simulation result
  render     Write an SVG preview from a saved simulation result
  batch      Run a script of commands
  mcp        Run the MCP server over stdio
```

Global flags: `-h, --help`, `-V, --version`.

## Exit codes

| Code | Meaning |
| --- | --- |
| 0 | Success |
| 1 | The command failed; stderr starts with `error: ` and explains what to fix |
| 2 | The command line itself was malformed (unknown flag, missing value, bad number) |

## `muslin new`

```text
muslin new <OUTPUT> [--template drape|panel] [--name <NAME>] [--force]
```

Writes a ready-to-simulate `.muslin` pattern file.

- `<OUTPUT>`: target path. Parent directories are created if needed.
- `--template`: `drape` (default; two 300 x 500 mm pieces sewn at the centre, pinned at both top edges) or `panel` (one 300 x 400 mm piece pinned at the top).
- `--name`: pattern name. Defaults to the template name.
- `--force`: overwrite an existing file. Without it, the command refuses to replace an existing path so a stray command cannot destroy hand edits.

Example:

```sh
muslin new drape.muslin --name "My first drape"
muslin new panel.muslin --template panel --force
```

## `muslin open`

```text
muslin open <INPUT> [--json]
```

Loads a `.muslin` file, runs full validation, and prints a summary: name, units, schema version, counts (pieces, seam lines, internal lines, sewing relations, pin groups), total piece area, and piece bounds. Without `--json` it prints short labelled lines. With `--json` it prints the summary as one JSON object on stdout. Errors (missing file, unreadable JSON, validation failure) exit 1 with a readable message.

Example:

```sh
muslin open examples/two-panel-drape.muslin
muslin open examples/two-panel-drape.muslin --json
```

## `muslin simulate`

```text
muslin simulate <INPUT> [OPTIONS]
```

Loads and validates a pattern, meshes it, runs the cloth solver, prints a summary, and optionally writes outputs.

| Option | Default | Meaning |
| --- | --- | --- |
| `--steps <N>` | 180 | Simulation steps |
| `--dt <SECONDS>` | 0.0083333 (1/120) | Time per step |
| `--substeps <N>` | 2 | Solver substeps per step |
| `--iterations <N>` | 8 | Constraint iterations per substep |
| `--spacing <MM>` | 25 | Mesh spacing (2..=200 mm) |
| `--flatten-tolerance <MM>` | 0.2 | Bezier flattening tolerance |
| `--drop-height <METRES>` | 0.22 | Start height of the cloth above the ground |
| `--ground-y <METRES>` | 0.0 | Ground plane height |
| `--gravity <M/S2>` | 9.81 | Downward acceleration along -Y |
| `--friction <0..=1>` | 0.35 | Tangential friction when touching the ground |
| `--drag <PER_SECOND>` | 0.8 | Linear air drag coefficient |
| `--density <G/M2>` | 150 | Areal fabric density |
| `--stretch <0..=1>` | 1.0 | Stretch constraint stiffness |
| `--bend <0..=1>` | 0.15 | Bend constraint stiffness |
| `--save-result <PATH>` | none | Write the full `SimulationResult` JSON |
| `--summary <PATH>` | none | Write a combined summary JSON with timings and output paths |
| `--obj <PATH>` | none | Write the Wavefront OBJ mesh |
| `--preview <PATH>` | none | Write the software SVG preview |
| `--preview-width <PX>` | 1200 | Preview width (320..=4096) |
| `--preview-height <PX>` | 800 | Preview height (240..=4096) |

Output files are written in a fixed order: result, OBJ, preview, summary. If a later write fails, earlier files remain. Parent directories are created. Outputs are deterministic for a given input, options, and build target. The result file does not contain wall-clock timings; the summary file does.

Example:

```sh
muslin simulate examples/two-panel-drape.muslin --steps 180 --spacing 25 \
  --save-result out/drape.sim.json --summary out/drape.summary.json \
  --obj out/drape.obj --preview out/drape.svg
```

## `muslin export`

```text
muslin export <RESULT> --obj <OUTPUT>
```

Reads a saved simulation result JSON, validates it, and writes the OBJ mesh. OBJ written from a saved result is byte-identical to the OBJ written by `simulate --obj` for the same run. There is no other export format in v0.1.0; `--obj` is required.

## `muslin render`

```text
muslin render <RESULT> [--svg <OUTPUT>] [--width <PX>] [--height <PX>]
```

Reads a saved simulation result JSON, validates it, and writes the software SVG preview. `--svg` defaults to `preview.svg`; `--width` defaults to 1200 (320..=4096); `--height` defaults to 800 (240..=4096). This is a headless preview, not a PBR render or a GUI screenshot.

## `muslin batch`

```text
muslin batch <SCRIPT>
```

Runs one command per line. Lines may be blank. `#` starts a comment. Tokens are split on ASCII whitespace, `key=value` pairs are options, and the rest are positional arguments. Values may be single-quoted or double-quoted; double quotes support `\"` and `\\` escapes; a backslash escapes the next character outside quotes. Each command's first output line is prefixed with `[line]` and continuation lines are indented. A failing line stops the batch and exits 1 with the file, line number, command, and cause.

Batch keywords: `new`, `open`, `save`, `simulate`, `export`, `render`, `status`. `save <PATH>` writes the currently loaded pattern; `open` and `new` replace the loaded pattern; `status` prints the loaded pattern and last simulation made during this batch. `simulate` accepts every `muslin simulate` option as `key=value` using underscores (`bend_stiffness`, etc.; see the example script).

Example:

```text
# Create, simulate, export and render in one script.
new out/drape.muslin template=drape name="Two-panel drape"
simulate steps=180 spacing=25 substeps=2 iterations=8 \
  save_result=out/drape.sim.json summary=out/drape.summary.json \
  obj=out/drape.obj preview=out/drape.svg
export out/drape.sim.json out/exported.obj
render out/drape.sim.json out/rendered.svg width=1200 height=800
```

Note: a trailing `\` is not a line continuation in batch scripts; each command must be on one line. The `examples/batch.muslin-script` file shows the one-line form.

See [examples/batch.muslin-script](../examples/batch.muslin-script) for a runnable 7-command script.

## `muslin mcp`

```text
muslin mcp [--load <PATTERN.muslin>]
```

Runs the Model Context Protocol server on stdin/stdout. `--load` loads and validates a pattern before serving. Protocol logs, if any, go to stderr so stdout stays valid JSON-RPC. See [MCP.md](MCP.md).

## Environment and files

The CLI has no configuration files and reads no environment variables. It reads and writes paths relative to the current directory. Temp files are not used. On error, no partial pattern or result file is rewritten in place: `Pattern::save` and `SimulationResult::save` write via `pretty(..)` then create the file.

## Scripted CI use

Every command is non-interactive, so CI can do:

```sh
muslin new panel.muslin --template panel --force
muslin simulate panel.muslin --steps 20 --spacing 50 --substeps 1 --iterations 4 \
  --save-result panel.sim.json --obj panel.obj --preview panel.svg --summary panel.summary.json
muslin export panel.sim.json --obj panel-export.obj
muslin render panel.sim.json --svg panel-render.svg --width 640 --height 420
```

See [examples/quickstart.sh](../examples/quickstart.sh) for the short version and [docs/SPEC.md](SPEC.md) for exact semantics.
