# Muslin MCP server (v0.1.0)

Muslin ships a built-in Model Context Protocol server so AI agents and editors can drive patterns, simulations, and exports. It runs inside the same `muslin` binary and uses the same `muslin-core` code as the CLI.

## Start the server

```sh
muslin mcp
# or preload a pattern before serving
muslin mcp --load examples/two-panel-drape.muslin
```

- **Transport**: stdin/stdout, newline-delimited JSON-RPC 2.0. Send one JSON object per line (LF or CRLF). There are no `Content-Length` headers. stdout carries protocol frames only; log or error text goes to stderr.
- **Lifecycle**: MCP-style `initialize` -> `notifications/initialized` -> tool calls. `ping` is supported. All notifications (messages without `id`) get no response.
- **Protocol versions**: `2025-06-18`, `2025-03-26`, and `2024-11-05`. The server echoes the client's requested version if it is supported; otherwise it answers with `2025-06-18`.
- **Capabilities**: tools only (`tools.listChanged = false`). Resources, prompts, sampling, and roots are not implemented in v0.1.0.
- **Server name/version**: `muslin` / `0.1.0`.

## Client configuration

Example for Claude Desktop, Claude Code, Cursor, and other MCP clients that accept an `mcpServers` map. Replace the paths with absolute paths on your machine:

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

A copy without comments is in [examples/mcp-client-config.json](../examples/mcp-client-config.json). On Windows use `C:\\path\\to\\muslin.exe` and double backslashes in JSON. To start with an empty session, omit `--load`.

Relative paths passed to tools are resolved from the server process's current working directory. Set a working directory in your client if you want relative paths to resolve from a project folder.

## Session state

The server keeps one in-memory session per stdio connection:

- `create_pattern` and `open_pattern` replace the current pattern and clear the last simulation.
- `add_panel` and `add_sewing` edit the current pattern. If a simulation result already exists, it is marked **stale** (`simulation.stale = true`).
- `run_simulation` stores a result and clears the stale flag.
- `export_obj` and `render_preview` use the last stored result. They still work on a stale result and report `"stale": true` in their output, so re-run `run_simulation` before exporting if the pattern changed.
- `save_pattern` writes the current pattern; it does not change simulation state.

## Tools

Every tool returns an MCP tool result:

- Success: `{ "content": [{ "type": "text", "text": "<pretty JSON>" }], "structuredContent": { ... }, "isError": false }`.
- Tool failure: `{ "content": [{ "type": "text", "text": "<explanation>" }], "isError": true }`.

`structuredContent` is the same object as the pretty-printed JSON text.

| Tool | Arguments | Result |
| --- | --- | --- |
| `get_state` | none | Server version, protocol versions, `pattern_loaded`, pattern summary (or null), and simulation availability, stale flag, and summary |
| `create_pattern` | `template?` (`"drape"` default, or `"panel"`), `name?` | `{ created: true, pattern: PatternSummary }` |
| `open_pattern` | `path` | `{ opened, pattern: PatternSummary }` |
| `save_pattern` | `path` | `{ saved, pattern: PatternSummary }` |
| `get_pattern` | none | `{ pattern: Pattern, summary: PatternSummary }` |
| `add_panel` | `id`, `width_mm`, `height_mm`, `name?`, `x_mm?` (0), `y_mm?` (0) | `{ piece, pattern: PatternSummary }`. Adds a rectangle with seam lines `bottom`, `right`, `top`, `left` |
| `add_sewing` | `id`, `piece_a`, `seam_a`, `piece_b`, `seam_b`, `name?`, `reverse_b?` (false) | `{ sewing, pattern: PatternSummary }` |
| `run_simulation` | `steps?`, `spacing_mm?`, `substeps?`, `iterations?`, `friction?`, `bend_stiffness?`, `drop_height_m?` | `{ pattern_name, summary, sewing, stale: false }` |
| `export_obj` | `path` | `{ path, format: "obj", units: "metres", vertices, triangles, bytes, stale }` |
| `render_preview` | `path`, `width?` (320..=4096, default 1200), `height?` (240..=4096, default 800) | `{ path, format: "svg", width, height, bytes, stale }` |

### Notes on individual tools

- **`create_pattern`** names default to the template name ("Two-panel drape" or "Single-panel drape"). Unknown template names fail the tool call. The new pattern is validated before it replaces the current one.
- **`open_pattern`** validates the file and its schema, so a malformed or self-intersecting outline fails with `isError: true` and leaves the current session unchanged.
- **`save_pattern`**, **`export_obj`**, and **`render_preview`** create missing parent directories.
- **`add_panel`** requires positive finite `width_mm` and `height_mm`. A duplicate `id` or non-finite coordinate fails and leaves the pattern unchanged. The panel has no pin group; add it to a pinned template or expect it to fall onto the ground under gravity.
- **`add_sewing`** checks that both pieces and both seam lines exist. Use `reverse_b: true` when two adjacent counter-clockwise pieces traverse their shared edge in opposite directions (as in the drape template).
- **`run_simulation`** starts from `SimConfig::default()` and overrides only the arguments supplied. Unlisted parameters keep their defaults: `dt_s = 1/120`, `gravity_m_s2 = 9.81`, `drag_per_s = 0.8`, `areal_density_g_m2 = 150`, `stretch_stiffness = 1.0`, `flatten_tolerance_mm = 0.2`, `ground_y_m = 0.0`. Validation errors (for example `steps: 0` or `spacing_mm: 0.1`) come back as tool errors.
- **`export_obj`** and **`render_preview`** fail if no simulation has been run in the session.

### JSON Schemas

The exact JSON Schemas are returned by `tools/list`. They all use `"type": "object"`, list `required` fields where applicable, and set `"additionalProperties": false`. Unknown arguments fail with an "Invalid arguments for tool ..." message. Optional arguments may be omitted; JSON `null` is accepted for optional arguments and treated as omitted.

## Errors

Protocol-level errors use standard JSON-RPC error objects:

| Code | Meaning | Example |
| --- | --- | --- |
| `-32700` | Parse error | The line is not valid JSON |
| `-32600` | Invalid request | The message is not an object or has no string `method` |
| `-32601` | Method not found | Calling `resources/list` or another unsupported method |
| `-32602` | Invalid params | `tools/call` without an object `params` or string `name`; unknown tool name |

Invalid arguments and tool execution failures (no pattern loaded, no simulation available, I/O error, invalid pattern, invalid solver setting) are **not** JSON-RPC errors. They are returned as successful JSON-RPC responses whose `result` has `"isError": true` and an explanatory text item. This lets the model read and correct the mistake.

Parse errors use `"id": null`; request errors echo the request `id` when it is present.

## Example session

Shell pipeline using the built binary (messages one per line):

```sh
printf '%s\n' \
  '{"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2025-06-18","capabilities":{},"clientInfo":{"name":"shell","version":"0.1"}}}' \
  '{"jsonrpc":"2.0","method":"notifications/initialized"}' \
  '{"jsonrpc":"2.0","id":2,"method":"tools/call","params":{"name":"create_pattern","arguments":{"template":"panel"}}}' \
  '{"jsonrpc":"2.0","id":3,"method":"tools/call","params":{"name":"run_simulation","arguments":{"steps":30,"spacing_mm":40}}}' \
  '{"jsonrpc":"2.0","id":4,"method":"tools/call","params":{"name":"export_obj","arguments":{"path":"mcp-panel.obj"}}}' \
  | muslin mcp
```

Abridged responses:

```json
{"jsonrpc":"2.0","id":1,"result":{"protocolVersion":"2025-06-18","capabilities":{"tools":{"listChanged":false}},"serverInfo":{"name":"muslin","version":"0.1.0"},"instructions":"..."}}
```

```json
{"jsonrpc":"2.0","id":2,"result":{"content":[{"type":"text","text":"..."}],"structuredContent":{"created":true,"pattern":{"name":"Single-panel drape","units":"mm","piece_count":1,"seam_line_count":4,"internal_line_count":0,"sewing_count":0,"pin_count":1,"total_area_m2":0.12}},"isError":false}}
```

The `notifications/initialized` message has no `id`, so no line is printed for it. The final tool call writes `mcp-panel.obj` in the server's working directory and returns `vertices`, `triangles`, `bytes`, and `stale`.

A typical agent loop is: `get_state` -> `create_pattern` or `open_pattern` -> `add_panel` / `add_sewing` -> `run_simulation` -> `render_preview` -> `export_obj` -> `save_pattern`. The pattern name, summary fields, and sewing report returned by `run_simulation` give the agent enough feedback to decide whether to adjust the pattern and run again.

## Headless limits

- `render_preview` is a software SVG projection with flat shading. It is not the planned wgpu PBR viewport. There is no image/PNG output tool in v0.1.0.
- Simulation is synchronous; a long `steps` value blocks the server until it finishes. Reasonable values for interactive use are a few dozen to a few hundred steps on small patterns.
- No GUI windows, avatar, self-collision, or material presets exist to expose as tools yet.

## Security

The server is a local stdio process. It does not open network ports, does not authenticate, and reads or writes any file path a tool argument specifies, including paths outside the pattern folder. Run it only from a client you trust, and grant the client only the filesystem access you intend. Do not pipe it across a network.

## Tests

```sh
cargo test -p muslin-mcp
cargo test -p muslin-cli mcp_subcommand_speaks_stdio_and_drives_the_core
```

The MCP crate tests cover protocol negotiation, notification handling, tool schemas, a full edit/simulate/export/render flow, staleness, argument and execution errors, and in-memory streaming. The CLI test spawns the real `muslin mcp --load` binary, writes JSON-RPC lines to stdin, and checks the responses and the exported OBJ file.
