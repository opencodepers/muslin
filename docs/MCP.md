# Muslin MCP server (v0.1.0)

`muslin mcp` is a built-in Model Context Protocol server that speaks newline-delimited JSON-RPC 2.0 over stdin/stdout. It wraps the same `muslin-core` functions as the CLI, so agents and editors can create or edit patterns, run the cloth solver, render a preview, export an OBJ, and read state without spawning a new process per step.

## Starting the server

```sh
muslin mcp
muslin mcp --load examples/two-panel-drape.muslin
```

- `--load <PATH>` validates and loads a pattern before the first request. If loading fails, the process prints an error to stderr and exits 1 without touching stdout.
- One JSON object per line on stdin; one JSON object per line on stdout. Unknown lines that are valid notifications get no response. Logging, if added, must go to stderr.
- The server keeps one pattern and at most one simulation result in memory. There is no persistence except through `save_pattern`, `export_obj`, and `render_preview`.

## Client configuration

Most MCP clients use a config block like this. Use absolute paths.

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

A ready-to-edit copy is in [examples/mcp-client-config.json](../examples/mcp-client-config.json). Commands shown in the README config snippets can also be pasted into other clients.

## Protocol

- Transport: stdio, one JSON-RPC 2.0 message per line (no `Content-Length` framing).
- Supported protocol versions: `2025-06-18` (latest), `2025-03-26`, `2024-11-05`.
- On `initialize`, the server answers with the client's version if supported, otherwise the latest version. It reports `serverInfo: { "name": "muslin", "version": "0.1.0" }` and `capabilities: { "tools": { "listChanged": false } }`.
- The `notifications/initialized` notification gets no response.
- Methods: `initialize`, `ping`, `tools/list`, `tools/call`, plus notifications beginning with `notifications/`.
- `tools/list` returns the 10 tools below with JSON Schema (`type: object`, `additionalProperties: false`).
- Protocol errors use JSON-RPC codes: `-32700` parse error, `-32600` invalid request, `-32601` method not found, `-32602` invalid params or unknown tool.
- Tool failures (bad pattern, validation error, I/O error) are not protocol errors: the response has `result.isError = true` and `content[0].text` explains the failure. Successful calls set `isError = false`, include the same JSON as pretty text in `content[0].text`, and return structured data in `structuredContent`.
- Unknown arguments are rejected by schema validation. Missing required arguments are rejected the same way. Diagnostics are kept in English and say what to fix.

## Tools

All tools take an object of arguments and return `structuredContent` as summarized below. "Stale" means the saved simulation was produced before the most recent pattern edit.

| Tool | Arguments | Returns |
| --- | --- | --- |
| `get_state` | none | `pattern_loaded`, `pattern` summary or null, `simulation: { available, stale, summary, outputs_written }`, `server: { name, version }` |
| `create_pattern` | `template` (`drape` \| `panel`), optional `name` | `created: true`, `pattern` summary. Replaces the current pattern and clears any simulation. Does not write a file. |
| `open_pattern` | `path` | `pattern` summary. Validates, replaces state, clears any simulation. |
| `save_pattern` | `path` | `pattern` summary, `saved: true`. Writes pretty JSON and creates parent folders. |
| `get_pattern` | none | `pattern` summary plus full `pattern` object (pieces, seam lines, internal lines, sewing, pins) |
| `add_panel` | `id`, `width_mm`, `height_mm`, optional `x_mm` (default 0), `y_mm` (default 0), optional `name` | `pattern` summary and the new `piece`. Rectangular counter-clockwise outline with edge seams `bottom`, `right`, `top`, `left`. Marks any simulation stale. |
| `add_sewing` | `id`, `piece_a`, `seam_a`, `piece_b`, `seam_b`, optional `name`, optional `reverse_b` (default false) | `pattern` summary and the new `sewing` relation. Rejects unknown pieces or seams. Marks any simulation stale. |
| `run_simulation` | optional `steps`, `dt_s`, `substeps`, `iterations`, `spacing_mm`, `flatten_tolerance_mm`, `drop_height_m`, `ground_y_m`, `gravity_m_s2`, `friction`, `drag_per_s`, `areal_density_g_m2`, `stretch_stiffness`, `bend_stiffness` | `pattern_name`, `config`, `summary` (same metrics as the CLI), `stale: false` |
| `export_obj` | `path` | `format: "obj"`, `path`, `vertices`, `triangles`, `bytes`, `stale` |
| `render_preview` | `path`, optional `width` (320..=4096, default 1200), `height` (240..=4096, default 800) | `format: "svg"`, `path`, `width`, `height`, `bytes`, `stale` |

### Pattern summary fields

`name`, `unit` (`"mm"`), `schema_version`, `piece_count`, `seam_line_count`, `internal_line_count`, `sewing_count`, `pin_count`, `total_area_m2`, `piece_ids`, `bounds_min_mm`, `bounds_max_mm`, `summary` (same shape as CLI `open --json`).

### Simulation summary fields

The `summary` inside `run_simulation` and `get_state` matches `muslin-core`'s deterministic summary: counts, bounds, ground contacts, mean drop, stretch error, stitch gap, final speed, kinetic energy, area, mass, and settings. It never includes wall-clock time, so agent transcripts and snapshots stay reproducible.

### Staleness

After a successful `run_simulation`, the stored result has `stale: false`. `add_panel` and `add_sewing` mark it `stale: true`; `export_obj` and `render_preview` still work and report the stale flag in their result so callers can decide. `create_pattern` and `open_pattern` discard the simulation. `get_state` reports `available` and `stale`.

### Limits

- `add_panel` only creates axis-aligned rectangles. Use the file format and `open_pattern` for Bezier outlines, darts, or custom pins. Editing individual outline points is not a tool in v0.1.0.
- `add_sewing` requires both pieces and seams to exist; it does not create seam lines.
- Tools cannot set pins, delete pieces, or edit internal lines in v0.1.0.
- Paths are resolved relative to the server's working directory. The server does not sandbox file access; run it only where the client is trusted.
- Requests are processed sequentially. A long `run_simulation` blocks later requests on that connection; reduce `steps` for interactive use.

## Example session

Start with `muslin mcp --load examples/two-panel-drape.muslin` or create a pattern with a tool. Lines are sent one per line on stdin.

```json
{"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2025-06-18","capabilities":{},"clientInfo":{"name":"demo","version":"1.0"}}}
{"jsonrpc":"2.0","method":"notifications/initialized"}
{"jsonrpc":"2.0","id":2,"method":"tools/call","params":{"name":"run_simulation","arguments":{"steps":40,"spacing_mm":30}}}
{"jsonrpc":"2.0","id":3,"method":"tools/call","params":{"name":"export_obj","arguments":{"path":"out/drape.obj"}}}
{"jsonrpc":"2.0","id":4,"method":"tools/call","params":{"name":"render_preview","arguments":{"path":"out/drape.svg","width":1000}}}
{"jsonrpc":"2.0","id":5,"method":"tools/call","params":{"name":"get_state","arguments":{}}}
```

Each request gets one response line. The notification gets none. See `crates/muslin-mcp/tests/protocol.rs` for the tested flow, including error cases.

## Error examples

The underlying simulation configuration is validated strictly:

| Argument | Range |
| --- | --- |
| `steps` | 1..=1,000,000 |
| `dt_s` | finite, `(0, 0.05]` |
| `substeps` | 1..=64 |
| `iterations` | 1..=256 |
| `spacing_mm` | 2..=200 |
| `flatten_tolerance_mm` | 0.01..=2, at most `spacing_mm / 4` |
| `drop_height_m`, `ground_y_m` | finite, absolute value at most 100 |
| `gravity_m_s2` | 0..=100 |
| `friction` | 0..=1 |
| `drag_per_s` | 0..=100 |
| `areal_density_g_m2` | `(0, 10000]` |
| `stretch_stiffness`, `bend_stiffness` | 0..=1 |

Examples of tool error text:

```text
No pattern is loaded. Call create_pattern or open_pattern first.
No simulation result is available. Call run_simulation first.
Seam sewing 'a' on piece 'front' does not exist.
Piece 'front' already exists.
step count must be between 1 and 1000000, got 0
```

Protocol error when calling an unknown tool:

```json
{"jsonrpc":"2.0","id":7,"error":{"code":-32602,"message":"Invalid params","data":"Unknown tool: no_such_tool"}}
```

## Tests

`crates/muslin-mcp/tests/protocol.rs` covers version negotiation, `tools/list` schemas, the full create/edit/save/open/simulate/export/render flow, staleness, creating a new pattern, tool errors, protocol errors, preloading via `--load`, notifications, and stdio streaming. `crates/muslin-cli/tests/cli.rs` spawns the real `muslin mcp` binary and drives it over stdin/stdout.

Run them with:

```sh
cargo test -p muslin-mcp --locked
cargo test -p muslin-cli --locked
```
