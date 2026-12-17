# Muslin MCP server (v0.2.0)

Muslin ships a built-in Model Context Protocol server so AI agents and editors can drive patterns, simulations, and exports. It runs inside the same `muslin` binary and uses the same `muslin-core` code as the CLI. v0.2.0 adds pattern editing, the T-shirt template, avatar simulation, and headless 3D PNG rendering.

## Start the server

```sh
muslin mcp
# or preload a pattern before serving
muslin mcp --load examples/tshirt.muslin
```

- **Transport**: stdin/stdout, newline-delimited JSON-RPC 2.0. Send one JSON object per line (LF or CRLF). There are no `Content-Length` headers. stdout carries protocol frames only; log or error text goes to stderr.
- **Lifecycle**: MCP-style `initialize` -> `notifications/initialized` -> tool calls. `ping` is supported. All notifications (messages without `id`) get no response.
- **Protocol versions**: `2025-06-18`, `2025-03-26`, and `2024-11-05`. The server echoes the client's requested version if it is supported; otherwise it answers with `2025-06-18`.
- **Capabilities**: tools only (`tools.listChanged = false`). Resources, prompts, sampling, and roots are not implemented.
- **Server name/version**: `muslin` / `0.2.0`.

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
- `add_panel`, `edit_piece`, and `add_sewing` edit the current pattern. If a simulation result already exists, it is marked **stale** (`simulation.stale = true`).
- `run_simulation` stores a result and clears the stale flag.
- `export_obj`, `render_preview`, and `render_viewport` use the last stored result. They still work on a stale result and report `"stale": true` in their output, so re-run `run_simulation` before exporting if the pattern changed.
- `save_pattern` writes the current pattern; it does not change simulation state.

## Tools

Every tool returns an MCP tool result:

- Success: `{ "content": [{ "type": "text", "text": "<pretty JSON>" }], "structuredContent": { ... }, "isError": false }`.
- Tool failure: `{ "content": [{ "type": "text", "text": "<explanation>" }], "isError": true }`.

`structuredContent` is the same object as the pretty-printed JSON text.

| Tool | Arguments | Result |
| --- | --- | --- |
| `get_state` | none | Server version, protocol versions, `pattern_loaded`, pattern summary (or null), and simulation availability, stale flag, and summary |
| `create_pattern` | `template?` (`"drape"` default, `"panel"`, or `"tshirt"`), `name?` | `{ created: true, pattern: PatternSummary }` |
| `open_pattern` | `path` | `{ opened, pattern: PatternSummary }` |
| `save_pattern` | `path` | `{ saved, pattern: PatternSummary }` |
| `get_pattern` | none | `{ pattern: Pattern, summary: PatternSummary }` |
| `add_panel` | `id`, `width_mm`, `height_mm`, `name?`, `x_mm?` (0), `y_mm?` (0) | `{ piece, pattern: PatternSummary }`. Adds a rectangle with seam lines `bottom`, `right`, `top`, `left` |
| `edit_piece` | `piece`, `action`, plus action-specific fields (below) | `{ piece, action, detail, pattern: PatternSummary }` |
| `add_sewing` | `id`, `piece_a`, `seam_a`, `piece_b`, `seam_b`, `name?`, `reverse_b?` (false) | `{ sewing, pattern: PatternSummary }` |
| `run_simulation` | `steps?`, `spacing_mm?`, `substeps?`, `iterations?`, `friction?`, `bend_stiffness?`, `drop_height_m?`, `avatar?` (false) | `{ pattern_name, summary, sewing, stale: false }` |
| `export_obj` | `path` | `{ path, format: "obj", units: "metres", vertices, triangles, bytes, stale }` |
| `render_preview` | `path`, `width?` (320..=4096, default 1200), `height?` (240..=4096, default 800) | `{ path, format: "svg", width, height, bytes, stale }` |
| `render_viewport` | `path`, `width?` (64..=4096, default 1400), `height?` (64..=4096, default 1400), `yaw_deg?` (24), `pitch_deg?` (7), `distance_m?` (3.55), `target_y_m?` (0.96), `fov_deg?` (30), `show_avatar?` (true), `show_floor?` (true) | `{ path, format: "png", width, height, bytes, adapter, stale }` |

### `edit_piece` actions

| Action | Required fields | Optional fields | Effect |
| --- | --- | --- | --- |
| `rename` | `name` | | Change the piece display name. |
| `set_point` | `field` (`start`, `to`, `c1`, `c2`), `x`, `y` | `segment` (required unless `field` is `start`) | Move an outline point. Moving the closing vertex of a closed outline also updates the outline start. |
| `add_point` | `segment` | `t` (0.001..=0.999, default 0.5) | Split a segment and insert a point. |
| `remove_point` | `segment` | | Remove the vertex at the end of the segment. |
| `set_segment_kind` | `segment`, `kind` (`line` or `cubic`) | | Convert segment geometry. |
| `add_seam` | `seam_id`, `segments` (array of segment ids) | `seam_name` | Add a seam line naming a contiguous chain of outline segments. |
| `remove_seam` | `seam_id` | | Remove a seam line. |
| `add_internal_line` | `line_id`, `start_x`, `start_y`, `end_x`, `end_y` | `line_name`, `line_kind` (`guide` default, `dart`, `grainline`) | Add a straight internal line. |
| `remove_internal_line` | `line_id` | | Remove an internal line. |

### Notes on individual tools

- **`create_pattern`** names default to the template name ("Two-panel drape", "Single-panel drape", or "T-shirt on avatar"). Unknown template names fail the tool call. The new pattern is validated before it replaces the current one. `tshirt` creates four pieces and ten sewing relations; use `run_simulation` with `avatar: true` for it.
- **`open_pattern`** validates the file and its schema, so a malformed or self-intersecting outline fails with `isError: true` and leaves the current session unchanged.
- **`save_pattern`**, **`export_obj`**, **`render_preview`**, and **`render_viewport`** create missing parent directories.
- **`add_panel`** requires positive finite `width_mm` and `height_mm`. A duplicate `id` or non-finite coordinate fails and leaves the pattern unchanged. The panel has no pin group; add it to a pinned template or expect it to fall onto the ground under gravity.
- **`edit_piece`** validates the whole pattern after each edit; a failed edit leaves the pattern unchanged. Moving cubic control points on a line segment fails with a message to convert it to cubic first. Unknown actions fail with a list of valid actions.
- **`add_sewing`** checks that both pieces and both seam lines exist. Use `reverse_b: true` when two adjacent counter-clockwise pieces traverse their shared edge in opposite directions (as in the drape template and the right armhole of the T-shirt).
- **`run_simulation`** starts from `SimConfig::default()` and overrides only the arguments supplied. Unlisted parameters keep their defaults: `dt_s = 1/120`, `gravity_m_s2 = 9.81`, `drag_per_s = 0.8`, `areal_density_g_m2 = 150`, `stretch_stiffness = 1.0`, `flatten_tolerance_mm = 0.2`, `ground_y_m = 0.0`. Validation errors (for example `steps: 0` or `spacing_mm: 0.1`) come back as tool errors. Set `avatar: true` to wrap the garment around the mannequin and collide it with the body.
- **`export_obj`**, **`render_preview`**, and **`render_viewport`** fail if no simulation has been run in the session.
- **`render_viewport`** uses the wgpu 3D viewport renderer (avatar, cloth, floor) and writes a PNG headlessly. It works without a display server and uses software Vulkan (lavapipe) when no GPU is present. If no Vulkan adapter is available, the tool returns an `isError: true` result explaining that no graphics adapter was found.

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

Invalid arguments and tool execution failures (no pattern loaded, no simulation available, I/O error, invalid pattern, invalid solver setting, no graphics adapter) are **not** JSON-RPC errors. They are returned as successful JSON-RPC responses whose `result` has `"isError": true` and an explanatory text item. This lets the model read and correct the mistake.

Parse errors use `"id": null`; request errors echo the request `id` when it is present.

## Example session

Shell pipeline using the built binary (messages one per line):

```sh
printf '%s\n' \
  '{"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2025-06-18","capabilities":{},"clientInfo":{"name":"shell","version":"0.1"}}}' \
  '{"jsonrpc":"2.0","method":"notifications/initialized"}' \
  '{"jsonrpc":"2.0","id":2,"method":"tools/call","params":{"name":"create_pattern","arguments":{"template":"tshirt","name":"MCP tee"}}}' \
  '{"jsonrpc":"2.0","id":3,"method":"tools/call","params":{"name":"run_simulation","arguments":{"avatar":true,"steps":60,"spacing_mm":30,"substeps":2,"iterations":10}}}' \
  '{"jsonrpc":"2.0","id":4,"method":"tools/call","params":{"name":"render_viewport","arguments":{"path":"tee.png","width":600,"height":750,"yaw_deg":24,"pitch_deg":7}}}' \
  '{"jsonrpc":"2.0","id":5,"method":"tools/call","params":{"name":"export_obj","arguments":{"path":"tee.obj"}}}' \
  | muslin mcp
```

Abridged responses:

```json
{"jsonrpc":"2.0","id":1,"result":{"protocolVersion":"2025-06-18","capabilities":{"tools":{"listChanged":false}},"serverInfo":{"name":"muslin","version":"0.2.0"},"instructions":"..."}}
```

```json
{"jsonrpc":"2.0","id":2,"result":{"content":[{"type":"text","text":"..."}],"structuredContent":{"created":true,"pattern":{"name":"MCP tee","units":"mm","piece_count":4,"seam_line_count":20,"internal_line_count":6,"sewing_count":10,"pin_count":0,"total_area_m2":0.6712987503781319}},"isError":false}}
```

The `notifications/initialized` message has no `id`, so no line is printed for it. The final tool call writes `tee.obj` in the server's working directory and returns `vertices`, `triangles`, `bytes`, and `stale`. `render_viewport` writes `tee.png` and returns `format: "png"`, `width`, `height`, `bytes`, `adapter`, and `stale`.

A typical agent loop is: `get_state` -> `create_pattern` or `open_pattern` -> `add_panel` / `edit_piece` / `add_sewing` -> `run_simulation` -> `render_preview` / `render_viewport` -> `export_obj` -> `save_pattern`. The pattern name, summary fields, and sewing report returned by `run_simulation` give the agent enough feedback to decide whether to adjust the pattern and run again.

## Headless limits

- `render_preview` is a software SVG projection with flat shading. `render_viewport` is the wgpu 3D viewport renderer writing PNG; it needs a Vulkan-capable adapter (lavapipe works) but no display server.
- Simulation is synchronous; a long `steps` value blocks the server until it finishes. Reasonable values for interactive use are a few dozen to a few hundred steps on small patterns.
- No GUI windows, body sizes/poses, self-collision, or material presets exist to expose as tools yet.
- Internal lines, darts, and grain lines can be added and removed but do not cut cloth or drive the solver.

## Security

The server is a local stdio process. It does not open network ports, does not authenticate, and reads or writes any file path a tool argument specifies, including paths outside the pattern folder. Run it only from a client you trust, and grant the client only the filesystem access you intend. Do not pipe it across a network.

## Tests

```sh
cargo test -p muslin-mcp
cargo test -p muslin-cli mcp_subcommand_speaks_stdio_and_drives_the_core
```

The MCP crate tests cover protocol negotiation, notification handling, tool schemas, a full edit/simulate/export/render flow, `edit_piece` actions and errors, the T-shirt avatar simulation, `render_viewport` (PNG assertions when a Vulkan adapter is available; otherwise only the clear no-adapter error is accepted), staleness, argument and execution errors, and in-memory streaming. The CLI test spawns the real `muslin mcp --load` binary, writes JSON-RPC lines to stdin, and checks the responses and the exported OBJ file.
