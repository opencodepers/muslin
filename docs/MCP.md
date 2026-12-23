# Muslin MCP server (v2.1.0)

Muslin ships a built-in Model Context Protocol server so AI agents and editors can drive patterns, simulations, and exports. It runs inside the same `muslin` binary and uses the same `muslin-core` code as the CLI. v0.3.0 added fabric presets, self-collision, layers, wind, pressure, tacks, pleats, avatar sizes and poses, frame capture, and the `export_mesh` tool. v0.4.0 added the offline deterministic design assistant: seven tools for prompt/spec/sketch drafting, review, acceptance, sewing proposals, and the fit/retry simulation loop. v0.5.0 added custom avatar measurements, pose blending, per-piece fabric overrides, implicit pressure mode, the optional XPBD solver, and `run_regression` for the deterministic scene pack. v0.6.0 added 3D studio options to `render_viewport`: procedural fabric material previews, camera presets with orthographic/fit-to-garment, lighting/background/floor presets, inspection overlays, and turntable frames. v0.7.0 adds seam-aware UVs, QEM decimation/uniform remesh, ASCII FBX export, per-fabric glTF materials, UV/mesh diagnostics in `export_mesh`, and the `import_mesh` tool for OBJ/ASCII FBX/mesh JSON round-trips, for 22 tools total. v1.0.0 adds `remove_sewing`, `validate_pattern`, and `pattern_library` (list/save/open/remove), for 25 tools total. v1.1.0 adds sewing stages (`add_sewing` `stage`, `set_sewing_stage`, `run_simulation` `sewing_ramp_steps`) and automatic fit resize (`auto_fit_pattern`), for 27 tools total. v1.2.0 was a UI release (GitHub Primer light/dark, Octicons, theme setting) with no MCP changes. v1.3.0 adds full dart edits (`edit_piece` actions `add_dart`, `set_dart`, `rotate_dart`, `transfer_dart`), explicit sewing timing (`add_sewing` timing args and new `set_sewing_timing`), and the all-quad retopo budget (`export_mesh` `retopo_quads` and quad-only detail), for 28 tools total. v1.4.0 adds `search_fabrics` and avatar import/animation arguments (29 tools). v1.5.0 adds `add_trim`, `list_trims`, `move_trim`, `remove_trim`, `list_blocks`, and `insert_block`, plus `pleat_kind`/`pleat_count` on `edit_piece add_pleat`, for 35 tools total. v1.6.0 adds `add_buttonhole`, `list_buttonholes`, `remove_buttonhole`, `fasten_button`, `unfasten_button`, `set_zipper`, `sew_block`, and `unsew_block`, plus `run_simulation` `rig_animation` and the `rig` response block, for 43 tools total. v1.7.0 adds `sew_seams`, `unsew_seams`, `list_sewing`, `edit_rig`, `retarget_rig`, and `export_rig`, for 49 tools total. v2.0.0 adds six tools for the offline end-to-end workflow, target-edge retopology, UV overlap checking, fabric-paint texture baking, and textured exports, for 64 tools total. It is rule-based and uses no network or API keys.
 v1.8.0 adds SVG/DXF pattern import (`import_pattern`), per-layer fabric and pressure overrides plus body walk/turn motion in `run_simulation`, for 50 tools total. v1.9.0 adds 8 tools (58 total). v2.0.0 adds 6 tools (64 total). v2.1.0 adds 16 tools (80 total): ten `uv_*` tools for the manual UV seam and packing editor and six notch/seam-allowance tools; `retopologize_mesh` gains `mode` (target-edge or field-aligned) and `relax_iterations`.
## Start the server

```sh
muslin mcp
# or preload a pattern before serving
muslin mcp --load examples/layered.muslin
```

- **Transport**: stdin/stdout, newline-delimited JSON-RPC 2.0. Send one JSON object per line (LF or CRLF). There are no `Content-Length` headers. stdout carries protocol frames only; log or error text goes to stderr.
- **Lifecycle**: MCP-style `initialize` -> `notifications/initialized` -> tool calls. `ping` is supported. All notifications (messages without `id`) get no response.
- **Protocol versions**: `2025-06-18`, `2025-03-26`, and `2024-11-05`. The server echoes the client's requested version if it is supported; otherwise it answers with `2025-06-18`.
- **Capabilities**: tools only (`tools.listChanged = false`). Resources, prompts, sampling, and roots are not implemented.
- **Server name/version**: `muslin` / `2.0.0`.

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

- `create_pattern`, `open_pattern`, and `import_pattern` replace the current pattern and clear the last simulation and any review draft and derived retopo/UV/texture state.
- `generate_garment` and `generate_from_sketch` run the full offline pipeline and store the resulting pattern, review draft, simulation result, retopo mesh, UV layout, baked texture, and paint. Derived artifacts are reported by `get_state` (`generated`, `retopo`, `uv_layout`, `baked_texture`). Editing the pattern, running a new simulation, or recomputing UV/retopo clears stale derived artifacts as appropriate; `retopologize_mesh` clears the stored baked texture, `unwrap_uv` clears the stored retopo and baked texture, and `bake_fabric_texture` stores the texture against the current or recomputed UV layout.
- `design_from_prompt`, `design_from_spec`, and `design_from_sketch` store a **review draft** without changing the active pattern or simulation. The draft is a separate object (source, spec, understanding, review lines, pattern, sewing plan, validation, repairs; sketch drafts also carry `trace`).
- `review_design` returns the current draft; `accept_design` commits it as the active pattern, clears the last simulation, and keeps the draft attached for the simulation loop. `accept_design` fails if there is no draft.
- `add_panel`, `edit_piece`, and `add_sewing` edit the current pattern. If a simulation result already exists, it is marked **stale** (`simulation.stale = true`). An edit to an accepted pattern makes the next `simulate_design` iterate the edited geometry with `spec = null` instead of rebuilding the original prompt spec.
- `propose_sewing` only reads the active pattern unless `apply: true`; applying marks any simulation stale.
- `simulate_design` runs the fit/retry loop on the active accepted pattern, stores the selected best pattern as the active pattern and its result as the last result, and clears staleness.
- `run_simulation` stores a result and clears the stale flag.
- `run_regression` only runs a directory of scenes and returns a report; it does not modify the active pattern, last simulation, or design draft.
- `export_obj`, `export_mesh`, `render_preview`, and `render_viewport` use the last stored result. They still work on a stale result and report `"stale": true` in their output, so re-run a simulation before exporting if the pattern changed.
- `save_pattern` writes the current pattern; it does not change simulation state.

## Tools (64)

Every tool returns an MCP tool result:

- Success: `{ "content": [{ "type": "text", "text": "<pretty JSON>" }], "structuredContent": { ... }, "isError": false }`.
- Tool failure: `{ "content": [{ "type": "text", "text": "<explanation>" }], "isError": true }`.

`structuredContent` is the same object as the pretty-printed JSON text.

| Tool | Arguments | Result |
| --- | --- | --- |
| `get_state` | none | Server version, protocol versions, `pattern_loaded`, pattern summary (or null), and simulation availability, stale flag, and summary |
| `create_pattern` | `template?` (`"drape"` default, `"panel"`, `"tshirt"`, `"layered"`, `"stack"`, or `"ensemble"`), `name?` | `{ created: true, pattern: PatternSummary }` |
| `open_pattern` | `path` | `{ opened, pattern: PatternSummary }` |
| `save_pattern` | `path` | `{ saved, pattern: PatternSummary }` |
| `import_pattern` | `path` (`.svg` or `.dxf`), `output?`, `name?`, `scale?` (>= 0.001, default 1), `layer?` (default 0), `sew_matching_edges?` (default true) | Imports pieces, holes, and grain lines; matching piece edges become seam lines and sewing relations. Returns `{ report, pattern: PatternSummary, output }` and clears the last simulation; with `output` also saves the `.muslin` pattern. |
| `get_pattern` | none | `{ pattern: Pattern, summary: PatternSummary }` |
| `add_panel` | `id`, `width_mm`, `height_mm`, `name?`, `x_mm?` (0), `y_mm?` (0) | `{ piece, pattern: PatternSummary }`. Adds a rectangle with seam lines `bottom`, `right`, `top`, `left` |
| `edit_piece` | `piece`, `action`, plus action-specific fields (below; includes `add_tack` `release_step`, `set_pin_release`, and `set_tack_release`) | `{ piece, action, detail, pattern: PatternSummary }` |
| `add_trim` | `id`, `piece`, `kind?` (`"button"` default, `"zipper"`, `"piping"`), one of `seam` or `line`, optional `name`, `spacing_mm`, `size_mm`, `offset_mm`, `start_mm`, `material` | Adds a trim bound to the cloth; returns `{ trim, pattern, stale }` |
| `list_trims` | `piece?` | `{ count, trims }` for the active pattern |
| `move_trim` | `id`, at least one of `offset_mm`, `start_mm`, `spacing_mm`, `size_mm`, `material` | Updates the trim; returns `{ trim, pattern, stale }` |
| `remove_trim` | `id` | Removes the trim; returns `{ removed, pattern, stale }` |
| `list_blocks` | `kind?`, `size?` | `{ count, blocks }` from the 15-block bodice/sleeve/skirt library |
| `insert_block` | `kind`, `size`, `x_mm?`, `y_mm?`, `prefix?` | Inserts editable pieces; returns `{ inserted, block, pattern, stale }` |
| `add_sewing` | `id`, `piece_a`, `seam_a`, `piece_b`, `seam_b`, `name?`, `reverse_b?` (false), `stage?` (0, range 0..=999), `start_step?` (>= 1), `release_step?` (> start_step) | `{ sewing, pattern: PatternSummary }` |
| `remove_sewing` | `id` | `{ removed, pattern: PatternSummary }`; fails if the id is unknown |
| `set_sewing_stage` | `id`, `stage` (0..=999) | `{ sewing, pattern: PatternSummary }`; fails if the id is unknown or the stage is above 999 |
| `set_sewing_timing` | `id`, `start_step?` (>= 1), `release_step?` (> start_step), `clear?` (false) | `{ sewing, pattern: PatternSummary }`; sets explicit 1-based start/release steps or clears both with `clear: true` |
| `validate_pattern` | none | `{ valid, issue_count, issues: [{ message, piece_id, segment_id }] }` |
| `pattern_library` | `action` (`list`, `save`, `open`, `remove`), `name?`, `dir?`, `overwrite?` (false) | `list`: `{ entries: [LibraryEntry] }`; `save`: `{ entry }` (saves the active pattern); `open`: `{ pattern, summary }` (loads it as the active pattern); `remove`: `{ path }` |
| `run_simulation` | solver options below | `{ pattern_name, summary, avatar_measurements, pose_blend, piece_fabrics, sewing, frames_captured, stale: false }` |
| `run_regression` | `dir?` (default `examples/regression`), `runs?` (integer >= 1, default 2) | `{ report, all_deterministic, all_stable }` where `report` is the full regression report |
| `export_obj` | `path` | `{ path, format: "obj", units: "metres", vertices, triangles, bytes, stale }` |
| `export_mesh` | `path`, `format` (`obj`, `retopo`, `fbx`, `gltf`, `glb`, `obj_frames`, `animation_cache`), `include_uvs?` (true), `include_animation?` (true), `include_colors?` (true), `include_materials?` (true), `uv_mode?` (`seam-aware`/`shelf`, default `seam-aware`), `decimate?` (integer >= 4), `remesh?` (`none`/`uniform`), `remesh_edge_mm?`, `retopo_quads?` (integer >= 4), `frame_prefix?` (`"cloth"`) | `{ path, format, bytes, detail, stale }`; `detail` includes `uv_shelf`, `uv`, and `mesh` diagnostics; for `retopo`, `detail` also has `vertices`, `quads`, `triangles` (always 0), `quad_only` (true), `quad_coverage`, `source_triangles`, `target_quads`; for `obj_frames`, `{ path, format: "obj_frames", files, bytes, stale }` |
| `import_mesh` | `path` (`.obj`, ASCII `.fbx`, or mesh `.json`), `output?`, `format?` (`json`/`obj`/`fbx`) | `{ path, document: { format, source_format, vertices, triangles, groups, materials, uvs, normals } }`, plus `output`, `output_format`, `bytes` when `output` is given |
| `render_preview` | `path`, `width?` (320..=4096, default 1200), `height?` (240..=4096, default 800) | `{ path, format: "svg", width, height, bytes, stale }` |
| `render_viewport` | `path`, `width?` (64..=4096, default 1400), `height?` (64..=4096, default 1400), `yaw_deg?` (24), `pitch_deg?` (7), `distance_m?` (3.55), `target_y_m?` (0.96), `fov_deg?` (30), `show_avatar?` (true), `show_floor?` (true), `camera_preset?` (`front`/`back`/`side`/`three-quarter`), `orthographic?` (false), `fit_to_garment?` (false), `lighting?` (`studio`/`dusk`/`neutral`, default `studio`), `background?` (`studio`/`neutral`/`clean`, default `studio`), `floor_style?` (`grid`/`plain`/`none`, default `grid`), `fabric?` (fabric name), `overlays?` (array of `selection`/`seams`/`pins`/`tacks`/`collision`/`wireframe`/`measurements`/`all`/`none`), `selected_piece?` (integer >= 0), `turntable_frames?` (0..=240, default 0), `turntable_dir?`, `turntable_prefix?` (default `frame`) | `{ path, format: "png", width, height, bytes, adapter, stale }`; with `turntable_frames > 0`, `{ path, format: "png", width, height, bytes, adapter, stale, turntable: { dir, frames, prefix, first_frame } }` |
| `design_from_prompt` | `prompt`, `name?` | Review draft object (`accepted: false`): `source`, `spec`, `understanding`, `review`, `pattern`, `pattern_summary`, `sewing_plan`, `validation`, `repairs`. Does not change the active pattern |
| `design_from_spec` | `spec` (structured garment object, unknown fields rejected), `name?` | Same review draft shape, source kind `spec` |
| `design_from_sketch` | `path`, `name?`, `target_mm?` (100..=1500, default 560), `propose_back?` (default true) | Same review draft shape plus `trace` (format, contour counts, closed, area/dimensions, `back_proposed`) |
| `review_design` | none | Current review draft, or an error if no draft exists |
| `accept_design` | `name?` | `{ accepted: true, pattern: PatternSummary, stale: false }`. Commits the draft to the active pattern |
| `propose_sewing` | `tolerance_percent?` (0..=100, default 15), `apply?` (default false) | `{ plan, pattern }`; `plan` has `pairs`, `mismatches`, `unpaired`, `open_edges`, `tolerance_percent` |
| `simulate_design` | `max_iterations?` (0..=4, default 2), `steps?` (110), `spacing_mm?` (30), `substeps?` (2), `iterations?` (8), `body_size?` (`s`/`m`/`l`), `body_pose?` (`a_pose`/`t_pose`/`arms_down`/`sitting`), `fabric?`, `frame_stride?` (0) | `{ pattern: PatternSummary, fit_report, summary, sewing, frames_captured, stale: false }` |
| `auto_fit_pattern` | `max_iterations?` (0..=4, default 2), `steps?` (110), `spacing_mm?` (30), `substeps?` (2), `iterations?` (8), `body_size?` (`s`/`m`/`l`), `body_pose?` (`a_pose`/`t_pose`/`arms_down`/`sitting`), `fabric?` | `{ pattern: PatternSummary, fit_report, summary, sewing, frames_captured, stale: false }`; commits the best resized pattern as active and stores its result |
| `generate_garment` | `prompt?` or `spec?` (exactly one; spec fields as in `design_from_spec`), `steps?` (110), `spacing_mm?` (30), `substeps?` (2), `iterations?` (8), `body_size?`, `body_pose?`, `fit_iterations?` (0..=4, default 2), `frame_stride?` (0), `target_edge_mm?` (2..=500, default 25), `uv_method?` (`seam_aware` default / `shelf`), `texture_pattern?` (`plain` default / `stripes` / `checks` / `denim_twill`), `texture_size?` (64..=4096, default 512), `base_color?`/`accent_color?` (`#rrggbb`), `stripe_width?` (0.30), `stripe_spacing?` (0.60) | Offline end-to-end generation: pattern, sew, fit simulation, target-edge retopo, UV overlap check, baked texture. Returns source/mode, spec/understanding, pattern summary, `pieces`, `sewing_plan`, `simulation` summary, `fit_report`, eight `steps` (input, pattern, sew, simulate, retopo, uv, texture, export; first seven `done`, export `ready`), `retopo`, `uv` with overlap fields, `texture` metadata, `total_ms`; stores pattern/result/retopo/UV/texture |
| `generate_from_sketch` | `path` (`.svg`/`.png`), `target_mm?` (100..=1500, default 560), `propose_back?` (default true), plus the simulation/fit/retopo/UV/texture options of `generate_garment` | Same report shape plus `trace` (format, source size, contour counts, `front_back_sheet`, `piece_count`, `back_proposed`, area, width/height mm); stores generated state |
| `retopologize_mesh` | `target_edge_mm?` (2..=500, default 25) or `target_quads?` (>= 4), `uv_method?` (`seam_aware` default / `shelf`) | Recomputes retopo on the current result; stores retopo mesh and UV layout, clears stored texture. Returns `{ retopo, uv, overlap, stale }`; fails without a simulation |
| `unwrap_uv` | `uv_method?` (`seam_aware` default / `shelf`) | Computes UV layout, runs the island overlap check, stores layout, clears stored retopo and texture. Returns `{ uv, overlap, stale }` |
| `bake_fabric_texture` | `pattern?` (`plain` default / `stripes` / `checks` / `denim_twill`), `size?` (64..=4096, default 512), `base_color?`, `accent_color?`, `stripe_width?`, `stripe_spacing?`, `uv_method?` (recompute layout; omit to use stored layout) | Bakes a deterministic PNG texture atlas; stores texture + paint and reports `pattern`, `width`, `height`, `png_bytes`, `png_checksum`, `covered_fraction`, colours, `texture`, `uv`, `stale` |
| `export_textured_mesh` | `path`, `format` (`obj`, `retopo`, `fbx`, `gltf`, `glb`), `texture_pattern?`, `texture_size?` (default 512 when baking), `base_color?`, `accent_color?`, `stripe_width?`, `stripe_spacing?`, `uv_method?` (`seam_aware` default), `target_edge_mm?`, `target_quads?` | Writes textured files: `obj` -> `<stem>.obj`, `<stem>.mtl` (`map_Kd`), `<stem>_texture.png`; `retopo` -> textured quad retopo OBJ, MTL, `<stem>_texture.png` (uses stored retopo or recomputes from target-edge/target-quads); `fbx` -> ASCII FBX referencing `muslin_fabric_texture.png` plus that PNG; `gltf`/`glb` -> embedded baked PNG as material `baseColorTexture`. Reuses stored texture/paint unless paint arguments are given; returns `{ path, format, files, bytes, texture, stale }` |

### `run_simulation` arguments

All arguments are optional and override `SimConfig::default()`:

| Argument | Type / values | Default | Meaning |
| --- | --- | --- | --- |
| `steps` | integer >= 1 | 180 | Time steps. |
| `spacing_mm` | number 2..=200 | 25 | Mesh target spacing. |
| `substeps` | integer >= 1 | 2 | Solver substeps per step. |
| `iterations` | integer >= 1 | 8 | Constraint iterations per substep. |
| `friction` | number 0..=1 | 0.35 | Ground, body, and cloth-to-cloth friction. |
| `bend_stiffness` | number 0..=1 | 0.15 | Bend projection stiffness. |
| `drop_height_m` | number >= 0 | 0.22 | Initial flat layout height. |
| `avatar` | boolean | false | Wrap and collide with the avatar mannequin. |
| `fabric` | string: `cotton-poplin`/`cotton_poplin`, `denim`, `silk`, `knit-jersey`/`knit_jersey`, `wool`, `leather`, `organza`, `neoprene` | cotton poplin | Applies the preset (density, thickness, stretch, bend, shear, friction, drag). |
| `thickness_mm` | number > 0 | preset | Overrides preset thickness. |
| `shear_stiffness` | number 0..=1 | preset | Overrides preset shear stiffness. |
| `self_collision` | boolean | true | Spatial-hash cloth self-collision. |
| `self_collision_margin_mm` | number >= 0 | 4.0 | Base separation margin. |
| `layer_gap_mm` | number >= 0 | 2.0 | Extra separation per layer difference. |
| `wind_speed_m_s` | number >= 0 | 0 | Constant wind speed. |
| `wind_direction` | array of 3 numbers | `[0, 0, 1]` | Wind direction vector, normalised by the solver. |
| `wind_gust_m_s` | number >= 0 | 0 | Peak gust speed added to constant wind. |
| `wind_gust_hz` | number >= 0 | 0.8 | Gust frequency; 0 makes the gust constant. |
| `pressure_pa` | number | 0 | Pressure along normals; positive inflates, negative deflates. |
| `pressure_pieces` | array of piece ids | all | Pieces affected by pressure. |
| `pressure_mode` | string: `direct`, `implicit` | `direct` | Pressure integration mode; `implicit` uses a CFL-capped normal-velocity update for high pressure on light fabric. |
| `solver` | string: `pbd`, `xpbd` | `pbd` | Constraint solver variant; `xpbd` is an opt-in evaluation path and PBD stays recommended. |
| `body_size` | string: `s`/`small`, `m`/`medium`, `l`/`large` | `m` | Avatar size preset. |
| `body_pose` | string: `a_pose`/`a-pose`, `t_pose`/`t-pose`, `arms_down`/`arms-down`, `sitting` | `a_pose` | Avatar pose preset; ignored when `pose_blend` is set. |
| `avatar_measurements` | object `{ height_cm, chest_cm, waist_cm, hip_cm }`, all four required | none | Custom avatar measurements overriding the size preset (height 120..=230, chest 60..=170, waist 45..=160, hip 65..=180). |
| `pose_blend` | object `{ from, to, t }` with pose enums and `t` in 0..=1 | none | Linear blend between two poses; overrides `body_pose`. |
| `piece_fabrics` | object mapping piece id to fabric enum (`cotton_poplin`, `denim`, `silk`, `knit_jersey`, `wool`, `leather`, `organza`, `neoprene`) | none | Per-piece fabric overrides; unknown piece ids fail validation. |
| `layer_settings` | array of `{ layer, fabric?, pressure_scale? }`; `fabric` is a fabric enum or alias, `pressure_scale` 0..=2 | none | Per-layer fabric and pressure overrides. Layer fabric applies unless the piece has its own override; pressure scales `pressure_pa * pressure_scale`. |
| `body_motion` | string: `none`, `walk`, `turn` | `none` | Built-in procedural body motion cycle on the rig; requires `avatar: true` and no imported avatar. |
| `body_motion_cycles` | integer 1..=100 | 1 | Number of full walk/turn cycles over the run. |
| `frame_stride` | integer >= 0 | 0 | Capture a frame every N steps (0 disables; 1 captures every step). Frame 0 and the final step are included when enabled. |
| `sewing_ramp_steps` | integer 1..=steps | steps | Steps over which sewing stages activate. Stage 0 is active from step 1; stage k activates at `1 + ceil(sewing_ramp_steps * k / (max_stage + 1))`. When the pattern uses one stage (all 0), every stitch is active from step 1 as before. |

The returned `summary` also includes `layer_settings` and body motion fields (`body_motion`, `body_motion_start_step`, `body_motion_end_step`, `body_motion_cycles`, `body_motion_peak_displacement_m`) when motion is enabled. It includes (`fabric`, `body_size`, `body_pose`, `avatar_measurements`, `pose_blend`, `piece_fabrics`, `pressure_mode`, `solver`, `self_collision`, `layer_gap_mm`, `wind_speed_m_s`, `wind_direction`, `wind_gust_m_s`, `wind_gust_hz`, `pressure_pa`, `pressure_pieces`, `sewing_max_stage`, `sewing_ramp_steps`, `shear_constraint_count`, `fold_constraint_count`, `tack_constraint_count`, and the existing counts/metrics). `frames_captured` is the number of stored frames. The response also returns `avatar_measurements`, `pose_blend`, and `piece_fabrics` at the top level so callers can confirm the overrides that were applied.

### `edit_piece` actions

| Action | Required fields | Optional fields | Effect |
| --- | --- | --- | --- |
| `rename` | `name` | | Change the piece display name. |
| `set_point` | `field` (`start`, `to`, `c1`, `c2`), `x`, `y` | `segment` (required unless `field` is `start`) | Move an outline point. Moving the closing vertex of a closed outline also updates the outline start. |
| `add_point` | `segment` | `t` (0.001..=0.999, default 0.5) | Split a segment and insert a point. |
| `remove_point` | `segment` | | Remove the vertex at the end of the segment. |
| `set_segment_kind` | `segment`, `kind` (`line` or `cubic`) | | Convert segment geometry. |
| `add_seam` | `seam_id`, `segments` (array of segment ids) | `seam_name` | Add a seam line naming a contiguous chain of outline segments. |
| `remove_seam` | `seam_id` | | Remove a seam line (fails if a sewing relation or pin still uses it). |
| `add_internal_line` | `line_id`, `start_x`, `start_y`, `end_x`, `end_y` | `line_name`, `line_kind` (`guide` default, `dart`, `grainline`) | Add a straight internal line. |
| `remove_internal_line` | `line_id` | | Remove an internal line. |
| `add_dart` | `line_id`, `apex_x`, `apex_y`, `leg_a_x`, `leg_a_y`, `leg_b_x`, `leg_b_y` | `line_name` | Add a full two-leg dart (internal line of kind `dart`). |
| `set_dart` | `line_id` (and any of `intake_mm`, `apex_x`, `apex_y`, `leg_a_x`, `leg_a_y`, `leg_b_x`, `leg_b_y`) | `line_name` | Update a full dart; `intake_mm` scales the legs around the apex. |
| `rotate_dart` | `line_id`, `degrees` | | Rotate a full dart about its apex (counter-clockwise). |
| `transfer_dart` | `line_id`, `apex_x`, `apex_y`, `mouth_x`, `mouth_y` | | Move a full dart to a new apex and mouth centre. |
| `set_layer` | `layer` (integer -1000..=1000) | | Set the piece's layer order; higher sits outside lower. |
| `remove_piece` (alias `delete_piece`) | none | | Delete the piece and every sewing relation, pin, tack, and pleat that references it. |
| `add_tack` | `tack_id`, `point_x`, `point_y`, `target_piece`, and either `target_x`+`target_y` or `line_start_x`+`line_start_y`+`line_end_x`+`line_end_y` | `tack_name` | Pin a point on `piece` to a point or line on `target_piece`. |
| `remove_tack` | `tack_id` | | Remove a tack. |
| `add_pleat` | `pleat_id`, `start_x`, `start_y`, `end_x`, `end_y`, `width_mm`, `depth_mm` | `pleat_name` | Add a pleat fold line on `piece`. |
| `remove_pleat` | `pleat_id` | | Remove a pleat. |

### Notes on the v1.3.0 dart edits

`edit_piece` adds four full-dart actions on a piece:

- `add_dart`: `line_id`, `apex_x`, `apex_y`, `leg_a_x`, `leg_a_y`, `leg_b_x`, `leg_b_y`; optional `line_name`. Creates an internal line of kind `dart` with a full `DartSpec`; rejects zero intake or degenerate legs.
- `set_dart`: `line_id`; optional `line_name`, `intake_mm` (scales the legs around the apex), `apex_x`/`apex_y`, `leg_a_x`/`leg_a_y`, `leg_b_x`/`leg_b_y`.
- `rotate_dart`: `line_id`, `degrees` (positive is counter-clockwise about the apex).
- `transfer_dart`: `line_id`, `apex_x`, `apex_y`, `mouth_x`, `mouth_y` (moves the dart to a new apex and mouth centre, keeping its intake).

Legacy straight `dart` internal lines (created with `add_internal_line line_kind: "dart"`) still add fold constraints and have no `dart` spec. `add_tack` accepts an optional `release_step` (>= 1); `set_pin_release` takes `pin_id` plus `release_step` or `clear: true`; `set_tack_release` takes `tack_id` plus `release_step` or `clear: true`. See [CLI.md](CLI.md) for the matching commands.

### Notes on the v1.1.0 tools

- **`set_sewing_stage`** sets a sewing relation's stage (0 is sewn first, up to 999), validates the pattern, marks an existing simulation stale, and returns `{ sewing, pattern }`. An unknown id or a stage above 999 is a tool error.
- **`set_sewing_timing`** sets explicit 1-based `start_step` and/or `release_step` on a sewing relation, validates that release is greater than start and both are >= 1, marks an existing simulation stale, and returns `{ sewing, pattern }`. `clear: true` removes both values so the relation follows its stage again. Pin and tack release steps use the `edit_piece` actions `set_pin_release` and `set_tack_release` (`clear: true` removes the release step); both validate the id and step, mark the simulation stale, and return `{ piece, action, detail, pattern }`.
- **`auto_fit_pattern`** runs the automatic fit loop on the active pattern (not only design drafts): baseline plus up to `max_iterations` candidates that widen width ease about X = 0 and scale length about the Y origin, keeps the highest heuristic fit score (ties keep the earlier run), commits the best pattern as active, stores its result with `stale: false`, and returns `{ pattern, fit_report, summary, sewing, frames_captured, stale: false }`. It forces the avatar on. `fit_report` has the same shape as `simulate_design`'s report.

### Notes on the v1.0.0 tools

- **`validate_pattern`** runs `validation_issues` on the active pattern and returns every issue with `piece_id` and `segment_id` when the issue is tied to geometry. It does not fail on an invalid pattern; `valid: false` and the issue list are the result.
- **`pattern_library`** uses the folder in `dir`, else `MUSLIN_LIBRARY`, else `~/.muslin/patterns`. `save` slugifies `name` (default: the active pattern name) to `<slug>.muslin` and fails if the file exists unless `overwrite` is true. `open` accepts a display name, slug, or file name and replaces the active pattern (the simulation becomes stale). `remove` deletes the file and returns its path.
- **`remove_sewing`** removes a sewing relation by id and returns the updated pattern summary; an unknown id is a tool error.

### Design workflow tools

The design tools call the same offline rule-based generator, sketch tracer, sewing matcher, and fit loop as `muslin design`, `muslin sketch`, `muslin sewing-proposal`, and `muslin design-to-mesh`. Nothing leaves the machine and no API key is used. See [AI.md](AI.md) for the grammar, spec enum values, sketch rules, fit scoring, and limits.

- **`design_from_prompt`** parses a plain-text garment prompt (for example `"pleated midi skirt in denim"`) and returns the field-by-field understanding, validated pattern, automatic sewing plan with length mismatches, validation report, and review lines. A prompt without a supported garment fails with `isError: true`.
- **`design_from_spec`** accepts a structured garment spec directly from the agent. The schema enum values are `snake_case` ids: garments `tshirt`, `shirt`, `dress`, `skirt`, `trousers`, `hoodie`, `jacket`, `coat`; fits `fitted`, `regular`, `straight`, `relaxed`, `oversized`, `aline`, `pleated`; lengths `cropped`, `waist`, `hip`, `short`, `knee`, `midi`, `long`, `ankle`, `maxi`; sleeves `sleeveless`, `short`, `elbow`, `three_quarter`, `long`; necklines `not_applicable`, `crew`, `v_neck`, `scoop`, `boat`, `square`, `mock`, `halter`; collars `none`, `shirt`, `stand`, `lapel`, `hood`; fabrics `cotton_poplin`, `denim`, `silk`, `knit_jersey`, `wool`, `leather`, `organza`, `neoprene`. Omitted fields default; values are sanitised and repairs recorded.
- **`design_from_sketch`** traces an SVG or PNG sketch into a closed cubic-Bezier piece, scaled so its longest side is `target_mm` (default 560 mm), and proposes a mirrored back piece by default (`propose_back: false` disables it). `trace` reports the source format, contour/simplified point counts, segment counts, closed flag, area and width/height in mm, and whether a back was proposed.
- **`review_design`** returns the same draft object without changing anything.
- **`accept_design`** is the review gate: until it is called, the active pattern, sewing, and simulations are untouched. It validates before committing and rejects missing/invalid drafts. After acceptance, `simulate_design` runs the fit loop.
- **`propose_sewing`** classifies seams from their ids/names (side, shoulder, armhole, sleeve cap, underarm, outseam, inseam, open edges), matches compatible opposite sides across pieces or within a piece by length within tolerance, and returns pairs with lengths and length difference percent, `mismatches` outside tolerance, `unpaired` sewable seams, and `open_edges`. With `apply: true` it adds the matched relations to the active pattern; otherwise the preview does not modify anything.
- **`simulate_design`** runs the baseline plus up to `max_iterations` automatic retries (default 2, max 4). It forces avatar placement, uses the garment's fabric preset unless `fabric` overrides it, adjusts ease and length based on the critique (mean/max cloth strain, body penetration count/share/depth, body gap mean/min, same-piece collision-pair proxy, silhouette coverage, stitch gap, ground contact), keeps the highest-scoring iteration, and stores that pattern as active and its result as the latest result. `fit_report` contains every iteration (ease, length scale, length mm, adjustment and reason, metrics, notes, run ms, `selected_as_best`), `best_iteration`, `best_fit_score`, `best_fit_ok`, `simulation` settings, and `decision`. The result is stored, so `export_mesh` (`obj`, `retopo`, `gltf`, `glb`), `render_preview`, and `render_viewport` work immediately afterwards.

A typical agent design loop:

```text
design_from_prompt { "prompt": "pleated midi skirt in denim" }
review_design {}
accept_design {}
simulate_design { "max_iterations": 2 }
export_mesh { "path": "skirt.glb", "format": "glb" }
export_mesh { "path": "skirt-retopo.obj", "format": "retopo" }
```

For a sketch, replace the first step with `design_from_sketch { "path": "examples/sketch-dress.png" }`; for a structured garment, use `design_from_spec` with the spec object. If the agent wants to edit after `accept_design`, call `edit_piece`/`add_sewing` and then `simulate_design`; the loop iterates the edited pattern instead of rebuilding the original prompt.

### Notes on individual tools

- **`create_pattern`** names default to the template name ("Two-panel drape", "Single-panel drape", "T-shirt on avatar", or "Layered outfit"). Unknown template names fail the tool call. The new pattern is validated before it replaces the current one. `tshirt` creates four pieces and ten sewing relations; `layered` creates eight pieces, twelve sewing relations, six pleats, and four tacks. Use `run_simulation` with `avatar: true` for both.
- **`open_pattern`** validates the file and its schema, so a malformed or self-intersecting outline fails with `isError: true` and leaves the current session unchanged.
- **`save_pattern`**, **`export_obj`**, **`export_mesh`**, **`render_preview`**, and **`render_viewport`** create missing parent directories.
- **`add_panel`** requires positive finite `width_mm` and `height_mm`. A duplicate `id` or non-finite coordinate fails and leaves the pattern unchanged. The panel has no pin group; add it to a pinned template or expect it to fall onto the ground under gravity.
- **`edit_piece`** validates the whole pattern after each edit; a failed edit leaves the pattern unchanged. Moving cubic control points on a line segment fails with a message to convert it to cubic first. Unknown actions fail with a list of valid actions.
- **`add_sewing`** checks that both pieces and both seam lines exist. Use `reverse_b: true` when two adjacent counter-clockwise pieces traverse their shared edge in opposite directions (as in the drape template and the right armhole of the T-shirt). `stage` (optional, default 0) sets sewing order; a pattern whose stages are all 0 behaves exactly as before.
- **`run_simulation`** starts from `SimConfig::default()` and overrides only the arguments supplied. Unlisted parameters keep their defaults: `dt_s = 1/120`, `gravity_m_s2 = 9.81`, `drag_per_s = 0.8`, `areal_density_g_m2 = 150`, `stretch_stiffness = 1.0`, `flatten_tolerance_mm = 0.2`, `ground_y_m = 0.0`, `self_collision = true`, `self_collision_margin_mm = 4.0`, `layer_gap_mm = 2.0`, `wind_direction = [0, 0, 1]`, `wind_gust_hz = 0.8`, `body_size = medium`, `body_pose = a_pose`, `pressure_mode = direct`, `solver = pbd`. Validation errors (for example `steps: 0`, `spacing_mm: 0.1`, out-of-range measurements, or a `piece_fabrics` key that is not a piece id) come back as tool errors. Set `avatar: true` to wrap the garment around the mannequin and collide it with the body.
- **`run_regression`** runs every `*.scene.json` in `dir` (default `examples/regression`) `runs` times per scene (default 2). Each scene file has `name`, optional `description`, `pattern` (resolved relative to the scene file), and a partial `config` where `fabric` applies a preset first and other fields override it; `body_size` uses `small`/`medium`/`large`. It checks deterministic hashes (FNV-1a 64 over nanometre-quantised final positions and counts) and stability bounds (finite, max abs coordinate <= 25 m, final max speed <= 100 m/s, mean stretch error < 0.5), and returns `{ report, all_deterministic, all_stable }`. It does not change session state.
- **`export_obj`**, **`export_mesh`**, **`render_preview`**, and **`render_viewport`** fail if no simulation has been run in the session.
- **`export_mesh`** writes `obj` (triangle OBJ with seam-aware UVs, `usemtl` fabric names, a sidecar `<stem>.mtl`, and a `mtllib` line), `retopo` (all-quad retopology OBJ with UVs, zero leftover triangles, and optional `retopo_quads` budget), `fbx` (ASCII FBX 7.4), `gltf` (embedded buffer, per-piece fabric PBR materials with `KHR_materials_sheen`), `glb` (binary glTF), `obj_frames` (directory of per-frame OBJs; needs frames), or `animation_cache` (JSON cache; needs frames). glTF/GLB include baked morph-target animation when the result has frames, `include_animation` is true, and the mesh is not decimated/remeshed. `detail` carries format-specific counts (`vertices`, `triangles`, `frames`, or `particle_count`), `uv_method`, and the `uv_shelf`/`uv`/`mesh` diagnostics from `export_diagnostics`. `decimate` and `remesh` use the same seam/boundary-preserving processing as the CLI; the target triangle count is a goal and the report records the actual output count. With `retopo_quads`, the budget is a target: seam constraints can keep the actual quad count above it, and `detail.quads` reports the real count.
- **`import_mesh`** reads `.obj` (positions, UVs, normals, triangles/convex polygons, `g`/`o`, `usemtl`; no `.mtl` parsing), ASCII FBX 7.4 (Muslin subset), or `muslin-mesh` JSON, validates the document, and returns a summary. With `output`, it rewrites the mesh as JSON, OBJ, or ASCII FBX (format inferred from the output extension unless `format` is given). Binary FBX, FBX animation/skinning/textures, and general FBX files are not supported; see [EXPORT.md](EXPORT.md).
- **`render_viewport`** uses the wgpu 3D studio renderer (avatar, cloth, procedural fabric materials, lighting/background/floor presets, overlays) and writes a PNG headlessly. It works without a display server and uses software Vulkan (lavapipe) when no GPU is present. If no Vulkan adapter is available, the tool returns an `isError: true` result explaining that no graphics adapter was found. Avatar size and pose come from the saved result config. `camera_preset` sets fixed front/back/side/three-quarter framing; `orthographic` toggles projection; `fit_to_garment` fits the camera to the cloth bounds. `lighting`, `background`, and `floor_style` set the studio look; a clean render uses `background: "clean"`, `floor_style: "plain"` or `"none"`, and no overlays. `fabric` overrides the result fabric for material preview (patterns are generated in WGSL, not image textures). `overlays` and `selected_piece` draw inspection overlays. `turntable_frames` (1..=240) writes `PREFIX_000.png` ... into `turntable_dir` (default `turntable` next to `path`) and also writes the first frame to `path`; the result includes a `turntable` summary.

### v1.8.0 tools and arguments

- **`import_pattern`** requires `path` (`.svg` or `.dxf`); optional `output` saves the imported pattern, `name` overrides the pattern name, `scale` (>= 0.001, default 1) is an extra multiplier after unit conversion, `layer` (default 0) sets the piece layer, and `sew_matching_edges` (default true) creates seam lines and sewing relations from matching piece edges within 0.5 mm. Holes are stored as closed internal cut lines (`InternalLineKind::Hole`), grain lines as grain internal lines. Replaces the active pattern and clears the last simulation; returns the import report (`format`, `source_units`, `mm_per_unit`, `piece_count`, `hole_count`, `grainline_count`, `seam_count`, `sewing_relation_count`, `elapsed_ms`).
- **`run_simulation`** accepts `layer_settings` (array of `{ layer, fabric?, pressure_scale? }`, `pressure_scale` 0..=2), `body_motion` (`none`/`walk`/`turn`), and `body_motion_cycles` (1..=100). Body motion requires `avatar: true` and no imported avatar; the summary reports motion start/end step, cycle count, and peak centroid displacement. Response includes `layer_settings` and the motion fields.
- Measured v1.8.0 import time on host `k11fifbu5e` (release CLI, median of 10 runs): SVG 0.069 ms, DXF 0.048 ms. MCP protocol tests cover the `tools/list` count of 50 and the protocol tool suite; core v1.8 tests are in `crates/muslin-core/tests/v18.rs`.

### v1.7.0 tools and arguments

- **`sew_seams`** requires `piece_a`, `seam_a`, `piece_b`, `seam_b`; optional `name` and `reverse_b` (default false). It sews any seam line to any other seam line on any pieces (including the same piece), returns the added relation, and marks any existing simulation stale. **`unsew_seams`** requires `id` and removes a relation created by `sew_seams` (also marks stale). **`list_sewing`** takes no arguments and lists every sewing relation with both seam lines, stage, timing, and whether both seams exist.
- **`edit_rig`** requires `action` (`list`, `add_joint`, `remove_joint`, `move_joint`, `rename_joint`, `set_parent`, `add_ik`, `solve_ik`) and operates on the rig attached to the last simulation result. Optional arguments: `joint` (name or index), `name`, `parent`, `root`, `x`, `y`, `z`, `id` (IK handle), `chain_root`, `clip`. Joint removal remaps skin weights, clip tracks, and handles and keeps skin indices valid; IK solve writes the pose into the clip.
- **`retarget_rig`** requires `clip` and one of `source_path` (result JSON with embedded rig or rig JSON) or `source_rig` (inline rig object); optional `name` sets the new clip name on the target. Joints match by name.
- **`export_rig`** accepts optional `json_path`, `gltf_path`, and/or `glb_path` and exports the skinned rig/clips from the last simulation result.
- Result JSON for simulations includes `trims[].bodies[]` and `trims[].teeth[]` (`ResultTrimBody`, `ResultZipperTooth`), slider/pull travel, and summary counts `trim_body_count`, `trim_body_collision_count`, `zipper_tooth_count`, `zipper_open_tooth_count`. Rig data includes `ik_handles` (serde default).
- v1.7 tests: core `crates/muslin-core/tests/v17.rs` (six tests); MCP protocol tests cover `tools/list` count 49 and the tool suite.

### v1.6.0 tools and arguments

- **`add_buttonhole`** requires `piece`, `x_mm`, `y_mm`; optional `id`, `name`, `angle_deg` (default 0), `length_mm` (default 22). **`list_buttonholes`** filters by optional `piece`; **`remove_buttonhole`** requires `id` and clears any button trim link to that hole.
- **`fasten_button`** requires `id` (button trim) and optional `buttonhole` (link a hole; omit to keep the existing link); **`unfasten_button`** requires `id`. **`set_zipper`** requires `id` (zipper trim) and `open_fraction` in 0..=1.
- **`sew_block`** requires `piece` and optional `target`; returns added relation ids. **`unsew_block`** requires `piece` and returns removed relation ids. Failure leaves the pattern unchanged.
- **`run_simulation`** accepts `rig_animation: true` to force frame capture and build `rig`; the response includes `rig` (joints, weights, clips) when present, and result JSON has `buttonholes`, trim closure fields, and summary counts (`buttonhole_count`, `fastened_button_count`, `zipper_constraint_count`, `zipper_open_count`, `trim_collision_count`, `trim_collider_count`).
- v1.6 tests: `crates/muslin-mcp/tests/protocol.rs::v16_buttonholes_fastened_buttons_zipper_sew_and_rig_tools_work`.

### v1.5.0 tools and arguments

- **`add_trim`** requires `id`, `piece`, and exactly one of `seam` or `line`; the edge must exist on the piece. `kind` defaults to `button`, `spacing_mm` to 60, `size_mm` to 18, `offset_mm` and `start_mm` to 0, `material` to `cotton_poplin` (any fabric preset id). Uses `add_trim`.
- **`list_trims`**, **`move_trim`**, and **`remove_trim`** operate on `Pattern.trims`; `move_trim` requires at least one change argument. All trim edits mark an existing simulation stale.
- **`list_blocks`** filters by `kind` (`bodice`, `sleeve`, `skirt`) and/or `size` (`xs`, `s`, `m`, `l`, `xl`) and returns the same `BlockInfo` rows as the CLI.
- **`insert_block`** inserts at `x_mm`, `y_mm` (default 0) with an optional piece id prefix and rejects duplicate ids.
- **`edit_piece add_pleat`** now accepts `pleat_kind` (`knife` default, `box`) and `pleat_count` (1..=64, default 1).
- **`create_pattern`** accepts `ensemble` (alias not needed; CLI aliases are not MCP templates) and `stack`.
- v1.5 tests: `crates/muslin-mcp/tests/protocol.rs::v15_trim_and_block_tools_work`.

### v1.4.0 tools and arguments

- `search_fabrics` (`query`, optional `limit`): searches the built-in 20-preset fabric library by name, category, tags, description, and aliases; returns matching preset metadata and parameters.
- `run_simulation` accepts `avatar_obj`, `avatar_gltf`, and `avatar_animation`; responses include `avatar_mesh` (format, vertices, triangles, clips) and `body_frames` when an animated avatar is posed. `create_pattern` accepts template `stack`.
- v1.4 tests: `crates/muslin-mcp/tests/protocol.rs::v14_fabric_search_and_avatar_animation_tools_work`.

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
  '{"jsonrpc":"2.0","id":2,"method":"tools/call","params":{"name":"create_pattern","arguments":{"template":"layered","name":"MCP layered"}}}' \
  '{"jsonrpc":"2.0","id":3,"method":"tools/call","params":{"name":"run_simulation","arguments":{"avatar":true,"steps":30,"spacing_mm":60,"iterations":6,"fabric":"cotton-poplin","wind_speed_m_s":4,"wind_direction":[1,0,0.2],"pressure_pa":25,"pressure_pieces":["jacket_front","jacket_back"],"body_size":"m","body_pose":"a_pose","frame_stride":10}}}' \
  '{"jsonrpc":"2.0","id":4,"method":"tools/call","params":{"name":"export_mesh","arguments":{"path":"layered.glb","format":"glb"}}}' \
  '{"jsonrpc":"2.0","id":5,"method":"tools/call","params":{"name":"render_viewport","arguments":{"path":"layered.png","width":600,"height":750,"yaw_deg":26,"pitch_deg":8}}}' \
  | muslin mcp
```

Abridged responses:

```json
{"jsonrpc":"2.0","id":1,"result":{"protocolVersion":"2025-06-18","capabilities":{"tools":{"listChanged":false}},"serverInfo":{"name":"muslin","version":"1.7.0"},"instructions":"..."}}
```

```json
{"jsonrpc":"2.0","id":2,"result":{"content":[{"type":"text","text":"..."}],"structuredContent":{"created":true,"pattern":{"name":"MCP layered","units":"mm","piece_count":8,"seam_line_count":40,"internal_line_count":8,"sewing_count":12,"pin_count":0,"tack_count":4,"pleat_count":6,"total_area_m2":1.6739}},"isError":false}}
```

The `notifications/initialized` message has no `id`, so no line is printed for it. `export_mesh` writes `layered.glb` and returns `path`, `format`, `bytes`, `detail`, and `stale`. `render_viewport` writes `layered.png` and returns `format: "png"`, `width`, `height`, `bytes`, `adapter`, and `stale`.

A typical agent loop is: `get_state` -> `create_pattern` or `open_pattern` -> `add_panel` / `edit_piece` / `add_sewing` -> `run_simulation` -> `render_preview` / `render_viewport` -> `export_obj` / `export_mesh` -> `save_pattern`. The pattern name, summary fields, and sewing report returned by `run_simulation` give the agent enough feedback to decide whether to adjust the pattern and run again.

## Headless limits

- `render_preview` is a software SVG projection with flat shading. `render_viewport` is the wgpu 3D viewport renderer writing PNG; it needs a Vulkan-capable adapter (lavapipe works) but no display server.
- Simulation is synchronous; a long `steps` value blocks the server until it finishes. Reasonable values for interactive use are a few dozen to a few hundred steps on small patterns.
- No GUI windows or interactive retopo editing exist to expose as tools. Custom body measurements, pose blending, per-piece fabric overrides, pressure mode, and the solver option are exposed through `run_simulation`; use `run_regression` to check determinism/stability over the scene pack.
- Retopology is automatic and limited: default retopo output is all quads (three quads per source triangle from one linear Catmull-Clark step) with zero triangles, plus an optional seam-preserving QEM quad budget; it is linear, not field-aligned edge-loop retopology. UVs are seam-aware by default (shelf remains available with `uv_mode: "shelf"`); decimation and uniform remesh are optional export-time processing, not interactive editing. ASCII FBX is not accepted by Blender 4.2.9; glTF/GLB and FBX materials are factors only, while OBJ writes a `.mtl` sidecar with generated procedural diffuse/roughness PNG maps.
- Fabric values are tuned starting points, not lab-measured data; see [FABRIC.md](FABRIC.md).

## Security

The server is a local stdio process. It does not open network ports, does not authenticate, and reads or writes any file path a tool argument specifies, including paths outside the pattern folder. Run it only from a client you trust, and grant the client only the filesystem access you intend. Do not pipe it across a network.

## Tests

```sh
cargo test -p muslin-mcp
cargo test -p muslin-cli mcp_subcommand_speaks_stdio_and_drives_the_core
```

The MCP crate tests cover protocol negotiation, notification handling, tool schemas (22 protocol tests in v2.0.0, including the six new tools, stored generation state, and textured export), a full edit/simulate/export/render flow, `edit_piece` actions and errors, the T-shirt avatar simulation, the layered physics/edit/export flow (`v03_layered_physics_edits_and_exports_work`), the v0.4 design review/accept/simulate/export flow for prompt, structured spec (including `aline`), and sketch (`v04_design_prompt_sketch_review_accept_loop_and_exports_work`), `render_viewport` (PNG assertions when a Vulkan adapter is available; otherwise only the clear no-adapter error is accepted), the v0.5 custom avatar measurements/pose blend/per-piece fabric/pressure mode/solver and `run_regression` test (`v05_custom_avatar_fabric_pressure_solver_and_regression_tool_work`), the v0.7 FBX/decimation/materials/UV-mode/import round-trip test (`v07_fbx_decimate_materials_uv_modes_and_import_mesh_round_trip`), the v1.3 dart/sewing-timing/quad-retopo/MTL test (`dart_manipulation_sewing_timing_and_quad_retopo_tools_work`), staleness, argument and execution errors, and in-memory streaming. The CLI test spawns the real `muslin mcp --load` binary, writes JSON-RPC lines to stdin, and checks the responses and the exported OBJ file.

## v1.9.0 tools (58 total)

- `grade_table` -> size measurement table (XS-XXL: bust, waist, hip, shoulder, back length in cm).
- `grade_rules {base}` -> per-size grading rules from the base size.
- `grade_pattern {base, size?, sizes?, spacing_mm?, save_path?, export_path?, apply?}` -> graded pattern or nest; returns the rule, table row, and pattern summary; optionally saves `.muslin` and/or writes SVG/DXF; `apply` replaces the server pattern.
- `export_pattern {path, format?}` -> writes the current pattern as SVG or ASCII DXF with outlines, seams, internal lines, darts, pleats, and embedded metadata.
- `import_motion {path, name?, retime?, clip_name?, result_path?, output_path?, save_path?}` -> imports BVH or ASCII FBX motion, retimes it, and optionally retargets it onto a result's rig and writes the result JSON; returns clip and retime summary.
- `retime_motion {input, output, speed?, start_s?, duration_s?, sample_fps?}` -> retimes a BVH/FBX/clip JSON and writes MotionClip JSON.
- `blend_motion {path_a, path_b, weight, name?, output?}` -> blends two clips by weight and writes the blended MotionClip JSON.
- `apply_motion_to_rig {motion_path, result_path, output_path?, clip_name?, speed?, start_s?, duration_s?, sample_fps?}` -> loads a result with a rig, retimes and retargets the motion clip onto it, and writes the updated result.
- `edit_piece` adds actions `move_dart`, `resize_dart`, `remove_dart`, `move_pleat`, `resize_pleat`, `set_pleat_spacing`, `set_pleat_fold`; `add_pleat` accepts `pleat_spacing` and `pleat_fold_direction`.

## v2.0.0 tools (64 total)

Six tools cover the offline end-to-end workflow, target-edge retopology, UV checking, texture baking, and textured export:

- `generate_garment {prompt? | spec?, ...}` -> full offline pipeline; returns eight steps with metrics plus retopo, UV overlap, texture, fit, and timing; stores pattern/result/retopo/UV/texture. Defaults: 110 steps, 30 mm spacing, 2 fit retries, target edge 25 mm, seam-aware UV, plain texture, 512 px texture.
- `generate_from_sketch {path, target_mm?, propose_back?, ...}` -> same full report plus sketch trace; two-contour sheets become front and back pieces, one contour mirrors back unless `propose_back: false`.
- `retopologize_mesh {target_edge_mm? | target_quads?, uv_method?}` -> target-edge quad-dominant retopo of the current result; returns retopo stats and real UV overlap report; stores retopo + UV layout.
- `unwrap_uv {uv_method?}` -> seam-aware or shelf UV layout + overlap report; stores layout.
- `bake_fabric_texture {pattern?, size?, base_color?, accent_color?, stripe_width?, stripe_spacing?, uv_method?}` -> deterministic fabric-paint PNG atlas from the stored or recomputed UV layout; stores texture.
- `export_textured_mesh {path, format, ...}` -> textured OBJ+MTL+PNG, textured retopo OBJ+MTL+PNG, ASCII FBX + PNG, or glTF/GLB with embedded PNG `baseColorTexture`.

Tool names are listed in `TOOL_NAMES` in `crates/muslin-mcp/src/lib.rs`; schema tests assert 64 tools. New tools use `uv_method` (`seam_aware`/`shelf`); the older `export_mesh` keeps its `uv_mode` (`seam-aware`/`shelf`) argument. `generate_garment` takes fabric from the prompt or spec (no separate fabric override), and `unwrap_uv`/`retopologize_mesh`/`bake_fabric_texture`/`export_textured_mesh` fail with a clear error when no simulation result is stored.

Example agent flow:

1. `generate_garment {"prompt":"long sleeve wrap dress, relaxed fit, knee length, denim","steps":40,"spacing_mm":40,"fit_iterations":0,"target_edge_mm":25,"texture_pattern":"denim_twill","texture_size":512}` -> inspect `steps`, `retopo.quads`, `uv.overlap_free`, `texture.png_bytes`.
2. `export_textured_mesh {"path":"out/dress.glb","format":"glb"}` -> writes `out/dress.glb` with the baked PNG embedded as `baseColorTexture`.
3. Optional: modify the texture with `bake_fabric_texture {"pattern":"checks","size":512}` then export `format:"obj"` (writes OBJ, MTL, and `_texture.png`) or `format:"retopo"`.

## v2.1.0 tools (80 total, 16 new)

Manual UV seam and packing editor:

| Tool | Purpose |
| --- | --- |
| `uv_mark_seam` | Mark a source-mesh edge as a UV seam (vertex indices). |
| `uv_unmark_seam` | Remove a previously marked UV seam edge. |
| `uv_list_islands` | List UV islands with their bounds and stats. |
| `uv_move_island` | Move an island by `dx`, `dy` in UV units. |
| `uv_rotate_island` | Rotate an island by degrees. |
| `uv_scale_island` | Scale an island by a factor. |
| `uv_repack` | Re-pack all islands into the atlas with padding. |
| `uv_overlap` | Report island overlap (overlap-free or overlapping pairs). |
| `uv_undo` | Undo the last UV edit action. |
| `uv_redo` | Redo the last undone UV edit action. |

Pattern notches and seam allowance:

| Tool | Purpose |
| --- | --- |
| `add_notch` | Add a single, double, or V notch on an outline segment at arc-length `t`. |
| `set_notch` | Change a notch's segment, position, kind, depth, or label. |
| `remove_notch` | Remove a notch by id. |
| `list_notches` | List notch marks on the pattern. |
| `set_seam_allowance` | Set a per-piece or per-edge seam allowance in mm (`0` removes it). |
| `list_seam_allowances` | List seam allowance rules on the pattern. |

`retopologize_mesh` now accepts `mode` (`target-edge` or `field-aligned`, default `field-aligned`) and `relax_iterations` (0-16, default 2); field-aligned results include `loop_count`, `boundary_edges`, `surface_distance_mean_mm`, `surface_distance_max_mm`, and `field_alignment_deg`. UV edit state and markings are saved in the pattern document. Benchmarks: `docs/benchmarks/v2.1.0-workflows.{json,md}` on VM `w8f40yayit`.
