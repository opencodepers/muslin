# Muslin specification (through v2.0.0)

Status: **implemented GitHub Primer UI release**, 2026-12-20. Sections 1-10 describe the v0.1.0 foundation, section 11 describes the v0.2.0 additions, section 12 describes the v0.3.0 additions, section 13 describes the v0.4.0 additions, section 14 describes the v0.5.0 additions, section 15 describes the v0.6.0 additions, section 16 describes the v0.7.0 additions, section 17 describes the v1.0.0 additions, section 18 describes the v1.1.0 additions, and section 19 describes the v1.2.0 UI additions. Where the code and this document disagree, the code is wrong for the release and the docs must be fixed.

## 1. Scope

v0.1.0 shipped a headless toolkit for garment-pattern data and cloth draping. v0.2.0 adds two crates (`muslin-render` and `muslin-app`) and keeps the original three:

| Crate | Type | Purpose |
| --- | --- | --- |
| `muslin-core` | library | Pattern model, validation, templates, cloth meshing, solver, OBJ and SVG export |
| `muslin-mcp` | library | Model Context Protocol server over stdio, using `muslin-core` |
| `muslin-cli` | binary `muslin` | Command line, batch runner, and MCP entry point |
| `muslin-render` | library | wgpu 3D viewport renderer (avatar, cloth, floor, camera, PNG readback) |
| `muslin-app` | binary `muslin-editor` | Desktop editor: egui UI, 2D pattern canvas, 3D viewport, worker simulation, timeline |

The core requires no GPU, display server, network, or async runtime. `muslin-core` has no dependency on the CLI, MCP, renderer, or app crates; `muslin-mcp` depends only on `muslin-core`; the CLI depends on core, MCP, and renderer; the app depends on core and renderer. `wgpu` 24 is used by `muslin-render` and `muslin-app`.

## 2. Conventions

- Pattern coordinates are **millimetres** in 2D: X right, Y up.
- Simulation and export coordinates are **metres** in 3D: X right, Y up, Z toward the viewer. Pattern `(x, y)` maps to `(x / 1000, start_height, -y / 1000)`.
- Counter-clockwise outlines in pattern space become upward-facing (+Y) triangles after mapping to 3D.
- Default ground plane: `y = ground_y_m`, with `ground_y_m = 0.0`.
- Mass is derived, not stored: piece area (m²) x areal density. Area comes from the resampled boundary polygon.
- The `.muslin` file, simulation result file, and the pattern schema are all versioned with `schema_version: 1`.

## 3. Pattern model (`muslin-core::pattern`)

```text
Pattern
  schema_version: u32         must be 1
  name: String                non-empty
  units: String               must be "mm"
  pieces: Vec<PatternPiece>   at least one
  sewing: Vec<SewingRelation>
  pins: Vec<PinGroup>
  tacks: Vec<Tack>
  pleats: Vec<Pleat>
  trims: Vec<Trim>

PatternPiece
  id, name
  outline: BezierPath         closed
  seam_lines: Vec<SeamLine>
  internal_lines: Vec<InternalLine>

BezierPath
  start: Vec2
  segments: Vec<PathSegment>
  closed: bool
  PathSegment { id, geometry }
    geometry = line  { to }
             | cubic { c1, c2, to }

SeamLine   { id, name, segment_ids: Vec<String> }
InternalLine { id, name, kind: guide|dart|grainline|hole, path: BezierPath }

SewingRelation { id, name, a: {piece, seam}, b: {piece, seam}, reverse_b: bool }
PinGroup { id, piece, target }
  target = seam { seam: String } | point { at: Vec2 }
Tack { id, name, piece_a, at_a: Vec2, target: point{piece, at} | line{piece, start, end}, release_step? }
Pleat { id, name, piece, start: Vec2, end: Vec2, width_mm, depth_mm, kind: knife|box, count }
Trim { id, name, piece, kind: button|zipper|piping, attachment: seam{seam} | internal_line{line},
       spacing_mm, size_mm, offset_mm, start_mm, material: FabricKind }
```

`Vec2` serialises as `[x, y]`; `Vec3` serialises as `[x, y, z]`. `PathSegment` flattens its geometry into the segment object: `{ "id": "right", "kind": "line", "to": [0.0, 500.0] }` or `{ "id": "neck", "kind": "cubic", "c1": [...], "c2": [...], "to": [...] }`.

### 3.1 Validation rules

`Pattern::validate` rejects:

- schema versions other than 1 and units other than `"mm"`; empty names; a pattern with no pieces.
- duplicate piece, seam-line, sewing-relation, pin-group, outline-segment, or internal-line identifiers.
- non-finite coordinates, zero-length segments (end within 1e-6 mm of start), or an empty segment list.
- an outline that is not closed, or a closed path whose last point is more than 1e-6 mm from `start`.
- an outline polygon (flattened at 0.25 mm, duplicate points removed) with fewer than 3 points, area at most 1e-3 mm², or a self-intersection.
- a seam line with no segments, an unknown segment, a repeated segment, or a chain whose consecutive segments do not meet end-to-start within 1e-6 mm.
- a sewing reference to an unknown piece or seam.
- a pin group referencing an unknown piece or seam, or a non-finite pin point.
- unknown JSON fields (deserialisation is strict).

Internal lines are validated as paths but are not cut, sewn, or simulated in v0.1.0. From v1.8.0, `kind: hole` must be a closed simple path with at least three points; it is archived as a pattern cut line, the mesh ignores the cutout, and the editor draws it in the danger colour.

### 3.2 Seam direction and `reverse_b`

A seam line is a contiguous chain of outline segments in outline order. Its direction is the outline direction. Sewing relations pair seam A with seam B by relative arc position:

- `reverse_b = false`: start of A pairs with start of B.
- `reverse_b = true`: start of A pairs with the end of B.

In the drape template the front's right edge runs bottom-to-top while the back's left edge runs top-to-bottom, so the relation uses `reverse_b: true` to pair bottom with bottom and top with top.

## 4. Built-in templates (`muslin-core::templates`)

Rectangles are counter-clockwise, starting at the bottom-left, with outline segment ids `bottom`, `right`, `top`, `left`. Each edge is also a seam line with the same id.

| Template | Geometry | Pins | Sewing | Default name |
| --- | --- | --- | --- | --- |
| `drape` | `front`: x -300..0, y 0..500 mm; `back`: x 0..300, y 0..500 mm | seam `top` on both pieces | `centre-seam`: `front.right` to `back.left`, `reverse_b = true` | Two-panel drape |
| `panel` | `panel`: x -150..150, y 0..400 mm | seam `top` on `panel` | none | Single-panel drape |

In the drape, both top edges are pinned at the start height. The sewn 600 x 500 mm sheet hangs, folds, and pools on the ground. With the default parameters it reaches the ground and the centre seam stays joined. The panel template hangs like a single curtain from its top edge.

## 5. Mesh generation (`muslin-core::mesh`)

`build_topology(pattern, MeshConfig { spacing_mm, flatten_tolerance_mm })` produces the solver topology. Defaults: `spacing_mm = 25`, `flatten_tolerance_mm = 0.2`. Validation requires spacing in 2..=200 mm and tolerance in 0.01..=2 mm, with tolerance at most one quarter of spacing.

### 5.1 Boundary

For each outline segment:

1. Flatten the segment into a polyline with the configured tolerance. Cubic curves use recursive de Casteljau subdivision with a flatness test: `|3c1 - 2p0 - p3|² <= 16 tol²` and `|3c2 - p0 - 2p3|² <= 16 tol²`, recursion capped at depth 18.
2. Compute arc length `L` and sample count `n = max(1, ceil(L / spacing))`.
3. Append samples `k = 0..n` at arc length `L * k / n`. The end point is the first sample of the next segment.

Every segment contributes at least one boundary particle unless the segment is zero-length. The resulting closed boundary is checked for simplicity, positive area, and CDT validity.

### 5.2 Interior points

Lattice points at integer multiples of `spacing_mm` inside the piece bounding box are added when they are strictly inside the boundary and at least `0.4 * spacing_mm` away from every boundary edge. This keeps interior points away from constrained boundary edges and avoids duplicates. A guard rejects more than 4,000,000 candidate lattice points for one piece.

### 5.3 Triangulation

Points are triangulated with `spade` 2.15 `ConstrainedDelaunayTriangulation`; every boundary edge is added as a constraint. Faces are kept when their centroid is inside the boundary polygon. Each kept triangle is oriented counter-clockwise in pattern space, rotated so its smallest vertex index comes first, and the triangle list is sorted. Every input point must be used and the triangle area must match the polygon area within `max(1e-3 mm², 1e-5 * area)`.

### 5.4 Constraints

- **Stretch**: every unique triangle edge, stored as `[min, max]` with rest length from the initial 3D distance.
- **Bend**: for every triangle edge shared by exactly two triangles, the two opposite vertices form a bend pair with rest length equal to their initial 3D distance.
- **Stitch**: from each sewing relation (below), with rest length 0.

### 5.5 Seams and stitch pairs

A seam line maps to the boundary particles of its segments plus the end point of its last segment. Its polyline is the sequence of those boundary particles in seam direction.

For a sewing relation:

- `len_a`, `len_b` are the seam polyline lengths.
- `intervals = max(2, round(min(len_a, len_b) / spacing_mm))`.
- For `i = 0..=intervals`: `t_a = i / intervals`, `t_b = t_a` or `1 - t_a` when `reverse_b` is true.
- Sample each seam polyline at `t * length`, pick the nearest boundary particle on each seam, and add the pair as a zero-rest stitch constraint. Duplicate pairs across the whole pattern are ignored. If seam lengths differ, points are matched proportionally (fabric ease).

The mesh report stores each relation's seam lengths, `reverse_b`, and number of new unique stitch constraints it contributed.

### 5.6 Pins

- `PinTarget::Seam`: every boundary particle on that seam line is pinned.
- `PinTarget::Point`: the single particle nearest to the pattern-space point (boundary or interior) is pinned.

Pins are held at their initial positions. Pinned particles have infinite mass.

## 6. Cloth solver (`muslin-core::sim`)

The solver is position-based dynamics (PBD), not XPBD and not a continuum/Finite Element model. It uses distance constraints with stiffness factors, Gauss-Seidel projection, and a fixed, deterministic order.

### 6.1 Configuration defaults

| Field | Default | Validation |
| --- | --- | --- |
| `steps` | 180 | 1..=1,000,000 |
| `dt_s` | 1/120 s | finite, `(0, 0.05]` |
| `substeps` | 2 | 1..=64 |
| `iterations` | 8 | 1..=256 |
| `spacing_mm` | 25 | 2..=200 |
| `flatten_tolerance_mm` | 0.2 | 0.01..=2, at most `spacing / 4` |
| `drop_height_m` | 0.22 | finite, absolute value at most 100 |
| `ground_y_m` | 0.0 | finite, absolute value at most 100 |
| `gravity_m_s2` | 9.81 | 0..=100, applied along -Y |
| `friction` | 0.35 | 0..=1 |
| `drag_per_s` | 0.8 | 0..=100 |
| `areal_density_g_m2` | 150 | `(0, 10000]` |
| `stretch_stiffness` | 1.0 | 0..=1 |
| `bend_stiffness` | 0.15 | 0..=1 |

Default simulated time is 180 / 120 = 1.50 s. The start height is `max(drop_height_m, ground_y_m)`. Initial velocity is zero.

### 6.2 Mass

For each piece:

```text
piece_mass = piece_area_m2 * areal_density_g_m2 / 1000        (kg)
particle_mass = piece_mass / particle_count
inverse_mass = 0 if pinned else 1 / particle_mass
```

Every particle in a piece gets the same mass. This is a simple approximation, not an area-weighted or FEM mass matrix.

### 6.3 Substep

For each step and each substep with `dt = dt_s / substeps`:

1. Save `previous = position` for every particle.
2. For unpinned particles: `v.y -= gravity * dt`; `v *= 1 / (1 + drag_per_s * dt)`; `position += v * dt`.
3. Project constraints `iterations` times, in this order: all stretch constraints, all bend constraints, all stitch constraints. After the three constraint lists, clamp to the ground. Each projection uses:

```text
delta = pos_a - pos_b
len = |delta|                       ; skip if len <= 1e-12 or a == b
C = len - rest
lambda = (C / len) * stiffness / (w_a + w_b)   ; skip if w_a + w_b <= 0
pos_a -= delta * lambda * w_a
pos_b += delta * lambda * w_b
```

   Stretch uses `stretch_stiffness`, bend uses `bend_stiffness`, stitch uses stiffness 1.0 and rest 0.0. Pinned particles have weight 0 and never move.
4. Ground clamp every particle: `pos.y = max(pos.y, ground_y_m)`.
5. Recompute velocity from positions: `v = (pos - previous) / dt` for unpinned particles. If `pos.y <= ground_y_m + 1e-5`, multiply `v.x` and `v.z` by `clamp(1 - friction, 0, 1)` and clamp `v.y` to at least 0. Pinned particle velocity is zero.

This is a velocity-less PBD step with post-step velocity reconstruction. Ground friction is a tangential velocity multiplier, not a Coulomb law. There is no self-collision, body collision, wind, pressure, or air-flow coupling.

### 6.4 Result and summary

`SimulationResult` stores `schema_version: 1`, `muslin_version`, `pattern_name`, the full `SimConfig`, per-piece `particle_range` and `triangle_range`, sewing reports, the summary, final positions, and triangle indices. `SimulationResult::validate` checks versions, config, finite positions, triangle indices, contiguous piece ranges, and count consistency.

Deterministic summary metrics:

- `ground_contact_particle_count`: particles with `y <= ground_y_m + 1e-4`.
- `bounds_min_m`, `bounds_max_m`: component-wise min/max of final positions.
- `mean_drop_m`: `start_height - mean(final y)`.
- `stretch_error_max_ratio`, `stretch_error_mean_ratio`: `|len - rest| / rest` over stretch constraints.
- `stitch_gap_max_mm`, `stitch_gap_mean_mm`: distance between stitched particles, in mm. If there are no stitch pairs, both are 0.
- `max_speed_m_s`, `kinetic_energy_j`: from final velocities and particle masses.
- Counts for particles, triangles, pins, stretch/bend/stitch constraints, and sewing relations.
- `fabric_mass_kg`, `total_area_m2`, step/time settings.

The summary does not contain wall-clock time. The CLI adds a separate summary report with output paths and measured timings.

### 6.5 Determinism

There is no random number generator, no time-dependent input, no parallel reduction, and no hash-map iteration in the solver or mesher. Constraint lists and triangles have fixed sorted order. With the same input file, configuration, and build target, outputs are byte-identical. This was verified over five CLI runs on the measurement machine and is covered by tests.

Bit-identical results across different CPU architectures or standard libraries are **not** claimed: floating-point `sqrt` and rounding may differ between platforms. Cross-platform tests check behavior and validation, not byte equality.

## 7. Exports (`muslin-core::export`)

### 7.1 Wavefront OBJ

- Header comments give Muslin version, pattern name, units, vertex and triangle counts.
- Object `o muslin_cloth`.
- Positions: `v x y z` in metres, six decimal places.
- Normals: `vn x y z`, area-weighted smooth vertex normals from adjacent triangles, normalised, six decimal places. Degenerate zero normals fall back to `(0, 1, 0)`.
- One `g <piece_id>` group per piece; whitespace and control characters in ids become underscores.
- Triangles are emitted in stored order as `f a//a b//b c//c`, 1-based. Triangle orientation is counter-clockwise in pattern space, which maps to +Y normals.
- No UV coordinates, material references, or skeletons in v0.1.0.

### 7.2 Software SVG preview

`render_preview_svg(result, PreviewOptions { width, height })` draws a headless preview; width must be 320..=4096 and height 240..=4096. Default 1200 x 800.

- Camera: orthographic, looking from direction `normalize(0.52, 0.42, 0.74)` toward the centre of the final bounds, world up +Y. The cloth is scaled to fit the scene area.
- Lighting: two-sided flat shading per triangle. The normal is flipped toward the camera when needed. `intensity = 0.27 + 0.62 * max(0, n·L) + 0.16 * (0.5 + 0.5 n.y)`, with light direction `normalize(0.25, 0.85, 0.45)`, plus a white specular term `0.10 * max(0, n·H)^24` using the half vector between light and eye.
- Palette: piece 0 muslin warm `(216, 197, 168)`, piece 1 steel `(170, 186, 196)`, piece 2 thread `(201, 164, 122)`, piece 3 sage `(157, 173, 160)`, repeating.
- Triangles are painted back to front by centroid depth. Faint floor grid lines at 0.1 m steps are drawn first on the ground plane. Background is a dark radial gradient.
- SVG text labels: `MUSLIN`, pattern name, `SOFTWARE PREVIEW / v<version>`, particle/triangle/time/spacing line, and `HEADLESS RENDER / v<version>`, using `Inter, Helvetica Neue, Helvetica, Arial, sans-serif`.
- Pattern name is XML-escaped. No scripts or external resources are embedded.

This is a software preview of real solver output, not a PBR renderer and not a GUI screenshot.

## 8. CLI and MCP contracts

The CLI and MCP server are defined in [CLI.md](CLI.md) and [MCP.md](MCP.md). Both are thin layers over the same core functions: template creation, pattern loading/saving, simulation, OBJ export, and SVG preview.

## 9. File schema and compatibility

- `.muslin` files: schema version 1, UTF-8 JSON, millimetres. Unknown fields are rejected.
- Result files: schema version 1, UTF-8 JSON. Positions are metres. Unknown fields are rejected. Reading requires a result whose piece ranges cover all particles and triangles.
- `serde_json` is built with `float_roundtrip` so parsed numbers retain the exact bit pattern of written numbers. This keeps "save result, export later" byte-identical and makes JSON result files deterministic.
- Adding a required field, changing a default that alters output, or changing index meanings is a breaking change and requires a schema version bump and a migration note.

## 10. Known limitations (v0.1.0)

- No GUI, avatar, self-collision, body collision, layering, wind, pressure, or calibrated material presets. (v0.2.0 adds a GUI, avatar, and body collision; the rest still applies.)
- Internal lines, darts, and grain lines are data-only.
- PBD with 8 iterations can leave measurable stretch error under load (0.833% max in the measured demo); it is not a production garment-fitting solver.
- Bending is a simple opposite-vertex distance constraint, not a dihedral-angle or bending-stiffness model.
- Sewing matches points proportionally by arc length and does not model ease distribution, seam allowance, puckering, or stitch type.
- OBJ has no UVs or materials; SVG is a headless preview only.
- The MCP server reads and writes whatever local paths a client requests. Run it only with trusted local clients.


## 11. v0.2.0 additions

### 11.1 Desktop app (`muslin-app`)

- Binary `muslin-editor`, built with `eframe`/`egui` 0.31.1 and `wgpu` 24. `muslin-editor [pattern.muslin]` opens a native window; `--screenshot <out.png>` runs the real UI through an offscreen `egui_wgpu` target without a display server.
- Screenshot options: `--mode studio|3d|2d`, `--frame last|mid|first`, `--width`, `--height`, `--yaw`, `--pitch`, `--distance`, `--pattern`.
- The app opens with the built-in T-shirt template and starts the simulation in a worker thread on startup. Simulation runs in `std::thread` with an `mpsc` channel and a cancel flag; frames are captured through `simulate_with_frames` for timeline playback.
- 2D view: pan/zoom, grid, piece and vertex selection, point dragging, add/remove point, segment line/cubic conversion, seam toggle, internal guide/dart/grainline drawing, rectangle piece creation, sewing relation creation, undo/redo.
- 3D view: orbit camera, avatar toggle, floor toggle, shaded cloth, timeline play/pause/frame-step/scrub.
- UI tokens followed Meridian v1.1 in v0.2.0-v1.1.0; since v1.2.0 they follow GitHub Primer light/dark (section 19, [BRAND.md](BRAND.md)); icons are now Octicon SVGs parsed and rasterised in code; Inter and JetBrains Mono are bundled under the SIL OFL as font stand-ins.

### 11.2 3D viewport renderer (`muslin-render`)

- Headless wgpu 24 device using `Backends::PRIMARY`; offscreen `Rgba8Unorm` target; readback to RGBA8 and PNG encoding with the `png` crate.
- Draws a dark studio background gradient, floor grid and soft shadow, avatar mannequin meshes (ellipsoids and capsules), and cloth triangles with per-piece palette colours and PBR-ish shading.
- Camera: orbit yaw/pitch/distance, look-at target height, vertical FOV. Defaults: yaw 24°, pitch 7°, distance 3.55 m, target y 0.96 m, FOV 30°.
- Used by the app viewport, CLI `render-3d`, and MCP `render_viewport`. Works on software Vulkan (llvmpipe/lavapipe) without a display server.

### 11.3 Avatar and collision (`muslin-core::avatar`, `sim`)

- `SimConfig::avatar: bool` (default false). When true, garment pieces are wrapped around the torso ellipse (`torso_rx = 0.19 m`, `torso_rz = 0.13 m`, `y_top = 1.46 m`), arms are placed at shoulder `(±0.205, 1.39, 0)`, elbow `(±0.27, 1.11, 0)`, wrist `(±0.285, 0.86, 0)` with radii 0.045/0.038 m, and particles collide against `avatar::inflated_mannequin(0.005)` (5 mm inflation).
- The mannequin is one fixed neutral body (head, neck, torso, arms, legs, feet). No sizes, poses, or measurement presets.
- `simulate_with_frames(pattern, config, frame_stride, callback)` captures timeline frames; `simulate` remains the non-frame API.

### 11.4 T-shirt template

- `TemplateKind::Tshirt` (`--template tshirt`, MCP `template: "tshirt"`): four pieces `front`, `back` (480 x 652 mm) and `sleeve_right`, `sleeve_left` (480 x 190 mm), with ten sewing relations (side seams, shoulder seams, armholes, sleeve underarm seams).
- Sleeve caps wrap as a loop matching the armhole: front cap `fx 0..0.5` underarm-to-top, back cap `0.5..1` top-to-underarm, blending linearly to the arm ring. Left armhole relations use `reverse_b = false`; right armhole relations use `reverse_b = true`.
- Measured at 240 steps, 25 mm spacing, 12 iterations: 1410 particles, 2518 triangles, 115.0 g fabric, stitch gap max 0.650 mm / mean 0.031 mm, mean stretch error 0.938%, max stretch error 65.968% (local sleeve-cap short edges; see [DECISIONS.md](DECISIONS.md#d-22-stretch-metric-caveat-for-the-t-shirt)).

### 11.5 Pattern editing (`muslin-core::edit`)

- Operations: `set_outline_point` (start, to, c1, c2; moving the closing vertex of a closed outline also updates `outline.start`), `set_segment_kind` (line/cubic), `add_point` (split at `t` in 0.001..=0.999), `remove_point`, `add_seam`, `remove_seam`, `add_internal_line`, `remove_internal_line`, `add_sewing`, `upsert_piece`, `rename_piece`.
- Every edit validates the whole pattern and leaves it unchanged on error.

### 11.6 CLI and MCP extensions

- CLI: `new --template tshirt`, `simulate --avatar`, `render-3d`, `add-piece`, `rename-piece`, `set-point`, `add-point`, `remove-point`, `set-segment`, `add-seam`, `add-internal-line`, `add-sewing`. Negative numeric values use `--flag=-value`. See [CLI.md](CLI.md).
- MCP: 12 tools; adds `edit_piece` (actions `rename`, `set_point`, `add_point`, `remove_point`, `set_segment_kind`, `add_seam`, `remove_seam`, `add_internal_line`, `remove_internal_line`) and `render_viewport`; `create_pattern` accepts `tshirt`; `run_simulation` accepts `avatar`. See [MCP.md](MCP.md).
- Batch keeps seven commands; `new` accepts `template=tshirt`; batch has no `avatar` or `render3d` option yet.

### 11.7 Known limitations (v0.2.0)

- No self-collision, layering, wind, pressure, calibrated fabric presets, body sizes/poses, tacks, or pleats.
- Internal lines, darts, and grain lines are data-only for the solver.
- T-shirt max stretch error is high on short sleeve-cap edges (65.968%); mean is 0.938%.
- The windowed app was verified through its headless screenshot path on software Vulkan; live window interaction was not manually tested on a display in the cloud VM.
- CLI lacks `remove-seam`, `remove-internal-line`, and piece deletion; batch lacks `avatar` and `render3d`.
- No retopology, UV unwrap, FBX/glTF, or AI workflow. macOS release binaries are not signed or notarised.


## 12. v0.3.0 additions

### 12.1 Pattern schema additions

All new fields are optional in JSON with defaults, so pattern files from v0.1.0 and v0.2.0 still load unchanged.

- `PatternPiece.layer: i32` (default `0`, range -1000..=1000). Higher layers sit outside lower layers.
- `Pattern.tacks: Vec<Tack>` (default empty):
  - `Tack { id, name, piece_a, at_a: Vec2, target: TackTarget }`
  - `TackTarget` is `{ "kind": "point", "piece": ID, "at": [x, y] }` or `{ "kind": "line", "piece": ID, "start": [x, y], "end": [x, y] }`.
  - Validation rejects duplicate tackle ids, unknown pieces, non-finite points, and zero-length target lines.
- `Pattern.pleats: Vec<Pleat>` (default empty):
  - `Pleat { id, name, piece, start: Vec2, end: Vec2, width_mm, depth_mm }`.
  - Validation rejects duplicate ids, unknown pieces, non-finite points, overlapping start/end, non-positive width, or negative depth.
- `PatternSummary` adds `tack_count` and `pleat_count`.

### 12.2 Layered template

`TemplateKind::Layered` (`--template layered`, MCP `template: "layered"`) creates eight pieces in four layers:

| Piece | Layer | Shape |
| --- | ---: | --- |
| `shirt_front`, `shirt_back` | 0 | Sleeveless T-shirt body block with shoulders, armholes, neckline, grainline, waist dart |
| `skirt_front`, `skirt_back` | 1 | Rectangles below the waist with three pleats each (width 64 mm, depth 28 mm) |
| `jacket_front`, `jacket_back` | 2 | The same body block shortened toward the shoulder line (factor 0.78 around y = 652 mm) |
| `collar_front`, `collar_back` | 3 | Narrow rectangles at the neckline |

It has 12 sewing relations (shirt and jacket side + shoulder seams; skirt and collar side seams), 4 tacks (skirt front/back waist point-to-line tacks onto the shirt, collar front/back point-to-point tacks onto the shirt), and 6 pleats. No pins. Tests assert the counts, layer order, and tack target distance.

### 12.3 Fabric presets and configuration defaults

`FabricKind` values: `cotton_poplin` (default), `denim`, `silk`, `knit_jersey`, `wool`, `leather`, `organza`, `neoprene`. Each preset supplies density, thickness, stretch stiffness, bend stiffness, shear stiffness, friction, and linear drag. The values and their measured/tuned status are documented in [FABRIC.md](FABRIC.md); density and thickness are typical commercial reference values, and stiffness/friction/drag are tuned by eye, not lab-measured.

`SimConfig` adds:

| Field | Default | Validation / meaning |
| --- | --- | --- |
| `fabric` | `cotton_poplin` | Preset that supplied material defaults |
| `thickness_mm` | 0.25 | 0.01..=20 mm; overrides preset |
| `shear_stiffness` | 0.35 | 0..=1; overrides preset |
| `self_collision` | true | Spatial-hash cloth self-collision toggle |
| `self_collision_margin_mm` | 4.0 | 0..=50 mm base separation |
| `layer_gap_mm` | 2.0 | 0..=50 mm extra separation per layer difference |
| `wind_speed_m_s` | 0 | 0..=100 m/s constant wind |
| `wind_direction` | `[0, 0, 1]` | Finite vector; normalised by solver; must be non-zero when wind is enabled |
| `wind_gust_m_s` | 0 | 0..=100 m/s peak gust |
| `wind_gust_hz` | 0.8 | 0..=20 Hz; 0 means constant gust |
| `wind_drag_coefficient` | 1.2 | 0..=5 |
| `pressure_pa` | 0 | -200000..=200000 Pa |
| `pressure_pieces` | `[]` | Empty means all pieces; unknown ids are rejected |
| `body_size` | `medium` | `small` / `medium` / `large` |
| `body_pose` | `a_pose` | `a_pose` / `t_pose` / `arms_down` / `sitting` |

The legacy `friction`, `bend_stiffness`, `areal_density_g_m2`, `stretch_stiffness`, and `drag_per_s` fields still exist; `apply_fabric` sets them to the preset values, and later CLI/MCP overrides win.

### 12.4 Solver additions

1. **Shear constraints.** Edges classified as bias-oriented relative to the piece grainline (default pattern X) are collected as `shear_edges` and projected with `shear_stiffness` after stretch. Grainline internal lines set the grain direction per piece.
2. **Crease/fold constraints.** Internal darts become folds with depth `clamp(0.25..1.2 * spacing, length * 0.12)`, guides become zero-depth crease lines, and pleats become folds with the user's width and depth. Particles on the positive side of the fold line receive in-plane pattern offsets and out-of-plane lifts; crease pairs on opposite sides are projected with `crease_stiffness = clamp(0.30 + 0.70 * bend_stiffness, 0, 1)`. On the avatar, pleat/dart lifts become radial flutes during the initial wrap.
3. **Self-collision.** A spatial hash with cell size `margin + thickness + layer_gap * min(max_layer - min_layer, 8)` and a deterministic FNV-1a hasher visits the 27 neighbouring cells. Candidate pairs exclude 1-ring neighbours, 1-ring pairs around stitch pairs, stitch pairs, tack pairs, and pieces joined by a sewing relation. The separation target is `margin + thickness + layer_gap * min(|layer_i - layer_j|, 8)`. Equal layers split correction by inverse mass; different layers move the inner particle 85% and the outer particle 15% of the correction (a pinned particle takes the whole correction). Fallback separation for coincident particles is ±Y by layer order. The hash iteration order is deterministic.
4. **Cloth-to-cloth friction.** Whenever a self-collision correction is applied, the contact normal is recorded. After the velocity update for that substep, relative tangential velocity at each contact is reduced by the `friction` factor, distributed by inverse-mass weights. This tangential damping is what lets an outer layer rest on an inner layer; friction is a velocity damping factor, not a calibrated Coulomb model.
5. **Wind and gust.** For each particle with wind speed > 0, `v_rel = wind_velocity - v`; acceleration is `0.5 * 1.225 * wind_drag_coefficient * particle_area * |v_rel| * v_rel / mass`. The gust waveform is `gust * (0.5 - 0.5 * cos(2π f t))` when `wind_gust_hz > 0`, and constant `gust` when it is 0. Wind velocity is `wind_direction_normalised * (wind_speed + gust)`.
6. **Pressure.** Vertex normals are area-weighted triangle normals, oriented outward from the torso axis in avatar layouts and +Y in flat layouts. Acceleration for particles on pressure-selected pieces is `pressure_pa * particle_area / mass` along the normal; negative pressure reverses it (deflates). Normals are recomputed each substep while pressure is active.
7. **Tacks.** Point targets project the owning particle to the target particle with zero rest distance. Line targets project the owning particle to the closest point on the target particle pair's segment. Tack pairs are excluded from self-collision against the target.
8. **Avatar sizes and poses.** `AvatarSpec::resolve(size, pose)` supplies scale and measurements:
   - S: scale 0.94, 167 cm height, 88/72/94 cm chest/waist/hip.
   - M: scale 1.00, 178 cm, 98/82/100 cm.
   - L: scale 1.06, 189 cm, 108/92/108 cm.
   - Poses: A-pose, T-pose (arms horizontal), arms down, sitting (body lowered 0.30 m with bent legs and feet forward). Torso wrap uses the resolved torso ellipse and top height; sleeve wrap follows the arm joints for the pose. Collision uses `inflated_mannequin_for(size, pose, 0.005)`. The renderer uses `mannequin_for(size, pose)`, so the visible avatar and collider match. These are demo presets, not graded tailoring blocks.
9. **Layered avatar wrap.** Each piece gets radial offset `(layer - min_layer) * (margin + thickness + layer_gap)` plus its pleat/dart radial lift. This starts outer layers outside inner layers.

### 12.5 Result additions

`SimulationResult` keeps `schema_version: 1` and adds defaulted fields:

- `pattern_positions_mm: Vec<Vec2>`: pattern-space position for every particle (used by retopo UVs and export).
- `frames: Vec<SimulationFrame>`: captured frames `{ step, simulated_time_s, positions_m }`. Frame 0 is the initial state; when `frame_stride > 0`, frames are captured at multiples of the stride and at the final step. `simulate_with_frames` exposes the same frames through a callback.
- `SimulationSummary` adds `fabric`, `body_size`, `body_pose`, `self_collision`, `self_collision_margin_mm`, `layer_gap_mm`, `thickness_mm`, `shear_stiffness`, `wind_speed_m_s`, `wind_direction`, `wind_gust_m_s`, `wind_gust_hz`, `pressure_pa`, `pressure_pieces`, `shear_constraint_count`, `fold_constraint_count`, `tack_constraint_count`, and `frames_captured`.

### 12.6 Export formats (`muslin-core::gltf`, `retopo`, `export`)

- **Triangle OBJ:** metres, Y up, smooth area-weighted normals, one `g` group per piece, `vt` UVs from the selected layout (seam-aware by default), and `usemtl` fabric names. Faces use `v/vt/vn` indices. `ObjOptions { uv_method, process }` selects UV mode and optional decimation/remesh.
- **OBJ per frame:** `write_obj_frames(result, dir, prefix)` writes `<prefix>_0000.obj`, ... using the same triangle OBJ layout with each frame's positions and seam-aware UVs. Needs frames; errors if none were captured. Frame export does not decimate.
- **Animation cache (`muslin-animation-cache` v1):** JSON object with `format: "muslin-animation-cache"`, `version: 1`, `muslin_version`, `pattern_name`, `fps` (1/dt_s, i.e. 120 for default dt), `dt_s`, `units: "metres"`, `up_axis: "Y"`, `particle_count`, `triangles`, `pieces`, and `frames` (each `{ step, simulated_time_s, positions_m }` with positions as `[x, y, z]` triples in metres). It is a documented simple JSON cache chosen over Alembic because it is deterministic, human-inspectable, dependency-free, and headless-safe; see DECISIONS.md D-28.
- **glTF 2.0 / GLB:** `GltfOptions { include_uvs, include_animation, include_colors, include_materials, uv_method, process }`, all includes true and seam-aware/no processing by default. One primitive per piece with its own index buffer and fabric material; attributes `POSITION`, `NORMAL`, `TEXCOORD_0` (seam-aware or shelf layout when pattern positions exist), `COLOR_0` (per-piece vertex colour). Materials are PBR factors (`baseColorFactor`, `metallicFactor` 0, `roughnessFactor`) plus `KHR_materials_sheen` (`sheenColorFactor`, `sheenRoughnessFactor`); no textures. One `TARGETS` morph target per captured frame with STEP-interpolated weights when animation is included and the mesh is not decimated/remeshed; processed exports are static. `.gltf` embeds the binary buffer as a base64 data URI; `.glb` writes a standard 12-byte header, JSON chunk, and BIN chunk.
- **Retopology OBJ:** `retopologize_with_options(result, RetopoOptions { uv_method })` pairs adjacent triangles across interior edges inside each piece deterministically, producing quads oriented consistently; leftover triangles stay triangles. Vertices and positions are unchanged (no decimation or smoothing). Normals are smooth area-weighted. UVs use the seam-aware layout by default (shelf remains available); the header records UV method and distortion stats. Output has `vt` and `vn` entries and faces with 3 or 4 vertex/texture/normal indices.
- **Seam-aware UVs and mesh processing:** `muslin-core::uv` cuts islands along seam lines, piece boundaries, and mesh boundaries, flattens with an LSCM-style solve with pattern-projection fallback, uniformly rescales islands, and packs into one padded atlas. `muslin-core::decimate` provides seam/boundary-preserving QEM edge-collapse decimation and optional uniform remesh with UV interpolation. `export_diagnostics` reports shelf vs selected UV distortion and mesh quality before/after; `--mesh-report PATH` writes it as JSON. Details and measured numbers: [EXPORT.md](EXPORT.md).
- **ASCII FBX 7.4 and mesh import:** `muslin-core::fbx` writes/reads ASCII FBX 7.4 with one Geometry/Model per piece, normals, UVs, and Lambert material factors (`UnitScaleFactor = 100`, metres). `muslin-core::meshio` defines `MeshDocument` (`muslin-mesh` v1) and imports/exports OBJ meshes (`v`, `vt`, `vn`, `f`, `g`/`o`, `usemtl`). `import-mesh` / MCP `import_mesh` accept OBJ, ASCII FBX, and mesh JSON and can rewrite them. Binary FBX, FBX animation/skinning/textures, and `.mtl` parsing are not supported; see [EXPORT.md](EXPORT.md).
- **CLI and MCP:** `simulate` and `export` have `--obj`, `--obj-retopo`, `--fbx`, `--gltf`, `--glb`, `--obj-frames`, `--animation-cache`, `--uv-mode`, `--decimate`, `--remesh`, `--remesh-edge-mm`, and `--mesh-report`; `export` also has `--no-animation`, `--no-uvs`, `--no-colors`, `--no-materials`. MCP `export_mesh` supports formats `obj`, `retopo`, `fbx`, `gltf`, `glb`, `obj_frames`, `animation_cache` with the same options and returns UV/mesh diagnostics; MCP adds `import_mesh` (22 tools total).

### 12.7 CLI, batch, MCP, and app additions

- CLI commands added: `remove-piece`, `remove-seam`, `remove-internal-line`, `set-layer`, `add-tack`, `remove-tack`, `add-pleat`, `remove-pleat`; `simulate` gains all solver and export flags; `new --template layered`.
- Batch adds `avatar` and all solver options, export output options, `render3d`, and `export ... format=obj|retopo|gltf|glb`.
- MCP has 13 tools; `run_simulation` gains all solver options and `frame_stride`; `edit_piece` gains `set_layer`, `remove_piece`/`delete_piece`, `add_tack`, `remove_tack`, `add_pleat`, `remove_pleat`; `create_pattern` accepts `layered`; `render_viewport` uses avatar size/pose from the result config.
- App: new focused `AppSimSettings` for fabric, wind speed/gust/azimuth, pressure and pressure-selected-only, layer gap, body size/pose, self-collision; inspector sections for physics, layers/tacks/pleats, avatar presets with measurement readout; modals for adding tacks and pleats; layered template button; v0.3.0 version pill. `HeadlessSettings` and screenshot flags expose the same overrides plus `--steps`.
- App UI limitations are listed in the README: triangle OBJ export only; azimuth-only wind; one fabric per simulation; pressure all-or-selected-piece; S/M/L and four pose presets only; coordinate-entry tacks/pleats; no live window interaction test in the cloud VM.

### 12.8 Known limitations (v0.3.0)

- The UI was verified through the headless screenshot path on llvmpipe; live window interaction still needs manual QA on a display.
- No custom avatar measurements, pose blending, per-piece fabric overrides, numeric vector wind UI, vertical wind control in the UI, or UI export for glTF/GLB/retopo/frames/cache.
- Fabric values are tuned starting points; density and thickness are typical reference values, not lab-measured. No fabric test validation has been done.
- Retopology is pairing-only with shelf-packed UVs; no decimation, smoothing, seam-aware unwrap, or UV packing controls.
- Pressure above tens of pascals on very light, low-stretch presets can destabilise the explicit pressure step; start with moderate values (10–40 Pa) on the layered showcase and tune with substeps/iterations. This is a solver-stability limit, not a calibrated pressure range.
- Max stretch error remains a local short-edge artifact on seams and caps; check the mean too.
- No FBX, import support, materials/textures in glTF, or AI workflow. macOS release binaries are not signed or notarised.

## 13. v0.4.0 additions

### 13.1 Design assistant scope (`muslin-core::design`)

An offline, deterministic design assistant: a rule-based prompt grammar plus parametric garment blocks, a sketch contour tracer, a sewing proposal, and a fit/retry loop. It is not a neural model or LLM, makes no network calls, and needs no API keys. No new crates are added.

- `parse_prompt(prompt) -> Result<(GarmentSpec, DesignUnderstanding)>` normalises text, matches synonyms, and parses garment type (`tshirt`, `shirt`, `dress`, `skirt`, `trousers`, `hoodie`, `jacket`, `coat`), length (`cropped`, `waist`, `hip`, `short`, `knee`, `midi`, `long`, `ankle`, `maxi`), fit (`fitted`, `regular`, `straight`, `relaxed`, `oversized`, `aline`, `pleated`), sleeves (`sleeveless`, `short`, `elbow`, `three_quarter`, `long`), neckline (`not_applicable`, `crew`, `v_neck`, `scoop`, `boat`, `square`, `mock`, `halter`), collar (`none`, `shirt`, `stand`, `lapel`, `hood`), pleats (0..=24), fabric (`cotton_poplin`, `denim`, `silk`, `knit_jersey`, `wool`, `leather`, `organza`, `neoprene`), and colour (named colour normalised to a small palette). Each field records `value` and `source` (`prompt`, `inferred`, `spec`). Defaults are listed in `assumptions`; unrecognised words are listed in `unrecognized`. A prompt without a supported garment returns `InvalidPattern`.
- `GarmentSpec` serialises with `#[serde(default, deny_unknown_fields)]` in `snake_case` ids. `sanitize()` clamps pleats 0..=24, ease 0..=420 mm, length scale 0.75..=1.35, replaces empty colour with the fabric default, and clears irrelevant fields for skirts/trousers (sleeveless, not-applicable neckline, no collar), recording repairs. `describe()` gives a short name such as `8-pleat midi skirt in indigo denim`; `length_mm()` returns nominal garment length after scaling.
- `build_from_spec(&spec) -> Result<BuiltDesign>` builds parametric front/back pieces and family-specific pieces from the avatar block. Blocks use front `x` in `-w..0` and back `0..w`; sleeves are 500 mm wide; skirts use ids `skirt_front`/`skirt_back`; trousers use `leg_left`/`leg_right`; pleats are added to body pieces (pleated skirt defaults to 8 knife pleats). Every draft runs `repair_and_validate`.
- `DesignDraft` fields: `schema_version` (1), `source` (`{kind: "prompt", prompt}`, `{kind: "spec"}`, or `{kind: "sketch", path, format}`), `spec: Option<GarmentSpec>` (None for sketches), `understanding`, `pattern`, `sewing_plan`, `validation`, `repairs`. `DesignUnderstanding` has `prompt`, `summary`, `fields`, `assumptions`, `unrecognized`, and `lines()` formatting.
- Structured specs supplied through CLI `--spec` or MCP `design_from_spec` bypass the prompt parser. Full field list and enum ids are in `docs/AI.md`.

### 13.2 Sketch tracing (`muslin-core::sketch`)

- `SketchOptions { target_mm: 560, propose_back: true, simplify_px, curve_tension }`; `sketch_to_draft(path, &options) -> Result<(DesignDraft, SketchTrace)>` dispatches on the file extension (`.svg` or `.png`); `sketch_from_svg` and `sketch_from_png` return traced source contours.
- SVG: parses XML tags for `path` (`M/L/H/V/C/S/Q/T/Z` absolute and relative), `polygon`, `polyline`, `rect`, `circle`, `ellipse`; ignores one full-canvas background rectangle; picks the largest closed subpath.
- PNG: built-in PNG decoder and zlib inflate (no external image crate), tonal thresholding (and Sobel-gradient mask fallback when tonal thresholding finds nothing), boundary-edge contour following choosing the largest closed loop, Ramer-Douglas-Peucker simplification, Catmull-Rom cubic Bezier fitting with tolerance `max(target_mm * 0.0015, 0.3)` mm; falls back to coarser simplification or straight segments if the result is not a simple polygon. Errors with a clear message when no visible outline or shape is found.
- Scaling maps the longest source side to `target_mm` (default 560 mm), preserving aspect ratio, with y up in pattern coordinates. The outline is closed and oriented counter-clockwise. A single piece (`front`, name "Front piece") gets four arc-length-quarter seam chains (`bottom`, `side_right`, `top`, `side_left`) averaging one quarter each (when non-empty) and a vertical grainline. If `propose_back` is true, a mirrored `back` piece ("Back piece (mirrored)") is created with mirrored segment geometry, rotated to its lowest-left vertex so quarter chain lengths match the front; sewing matches left/right side chains across front and back with `reverse_b = true`. `SketchTrace` reports `format`, source dimensions, contour/simplified point counts, cubic/line segment counts, `closed`, `area_mm2`, `width_mm`, `height_mm`, `back_proposed`.
- Limits: geometric tracing only; no semantic interpretation of sleeves, seams, darts, pockets, or multiple pieces; PNG needs a plain background and single dark silhouette/outline; back is a mirror, not a drafted block.

### 13.3 Validation and repair gate (`muslin-core::patch`)

- `ValidationReport { validated, piece_count, sewing_count, repairs }`.
- `repair_and_validate(&mut Pattern) -> Result<Vec<String>>` repairs the pattern in place and returns repair messages: it checks each piece alone against core validation and removes invalid pieces (recording the reason), then removes sewing relations, pins, tacks, and pleats that reference missing/invalid pieces or fail validation (recording each removal), then validates the whole pattern. `DesignDraft` wraps this with a `ValidationReport { validated, piece_count, sewing_count, repairs }`. Every path (prompt, spec, sketch, pipeline candidate) uses this gate before returning or simulating; if no valid pattern remains, the operation returns an error and writes nothing.

### 13.4 Sewing proposal (`muslin-core::sewing`)

- `SewingPlan { tolerance_percent, pairs: Vec<SeamPair>, mismatches: Vec<LengthMismatch>, unpaired: Vec<UnpairedSeam>, open_edges: Vec<OpenEdge> }`; a pair carries piece/seam ids and names, both flattened seam lengths, signed diff in mm/percent, and `reverse_b`.
- Seam classification uses id and name tokens: `armhole`/`armscye`; `cap` with sleeve; `underarm`; `shoulder`; `outseam`; `inseam`; `side`; otherwise open edges (`hem`, `waist`, `neck`, `neckline`, `top`, `bottom`, `collar`) or other. Side and front/back tokens set side; back pieces have physical left/right flipped relative to outline coordinates.
- Compatibility: armhole↔cap by physical side and front/back (sleeve right cap maps back via `reverse_b`); side↔side opposite sides across different pieces; shoulder opposite sides across front/back; underarm opposite sides within a sleeve; outseam opposite sides across legs (closing the leg tube); generic side edges pair opposite sides across pieces. Open edges and other seams are never sewn.
- Greedy matching by category compatibility and closest length within `tolerance_percent` (default 15). Pairs beyond tolerance go to `mismatches`; unmatched sewable seams go to `unpaired`; open edges are reported separately. `apply_sewing_plan(pattern, plan)` adds relations with deterministic ids, skipping duplicates.

### 13.5 Fit critique and retry loop (`muslin-core::fit`, `muslin-core::pipeline`)

- `FitMetrics`: `strain_mean`, `strain_max` (from stretch error ratios), `stitch_gap_mean_mm`, `stitch_gap_max_mm`, `body_penetration_count`, `body_penetration_ratio`, `body_penetration_max_mm`, `body_gap_mean_mm`, `body_gap_min_mm`, `cloth_collision_pair_count` (same-piece particle pairs close in 3D but far apart in pattern space, a fold-interpenetration proxy), `ground_contact_particle_count`, `silhouette_coverage` (share of avatar silhouette in the garment bounding box covered by cloth), `particle_count`, `triangle_count`, `fit_score` (0..100), `fit_ok`, `notes`.
- Score: 100 minus capped penalties: mean strain ×500 (max 30), max strain ×100 (max 15), penetration ratio ×100×0.6 (max 30), penetration max metres ×1000×0.25 (max 10), missing coverage ×30 (max 30, avatar only), stitch gap max ×0.2 (max 10), collision pairs ×0.1 (max 10). `fit_ok` requires penetration ≤ `max(n/200, 2)` particles, mean strain ≤ 0.02, coverage ≥ 0.80 (avatar), and max stitch gap ≤ 8 mm.
- Adjustment rules (given previous best metrics, ease, length scale, nominal length): strain > 0.02 or any penetration → ease += clamp(max(strain×500, penetration_mm×1.5), 12, 60) mm; coverage < 0.80 → length ×= 1.04 and at least +8 mm ease; stitch gap > 8 mm with no ease increase yet → +6 mm ease; if no change yet: when `fit_ok`, try −8 mm ease if ease > 12 else length ×1.02; else if collision pairs > 0 → +10 mm ease; else length ×1.03. Ease clamps 0..=420 mm, length scale 0.75..=1.35. If nothing changes, the loop stops.
- `DesignFlowOptions { max_iterations: 2, sim: SimConfig { avatar: true, steps: 110, spacing_mm: 30.0, substeps: 2, iterations: 8, .. }, frame_stride: 0 }`; `max_iterations` is clamped to 4. The pipeline forces avatar placement and applies the garment fabric preset (unless overridden by MCP `fabric`). Baseline plus up to `max_iterations` retries; a later run replaces the best only if its score is > best + 0.001; ties keep the earlier run; stop early when the selected run has `fit_ok`. Sketches are transformed (ease scales horizontally about the centre, length stretches vertically) instead of rebuilt from spec. `FitReport { pattern_name, design, max_iterations, iterations, best_iteration, best_fit_score, best_fit_ok, simulation, decision, fitting_time_ms, simulation_time_ms }`; each `FitIteration` has `iteration`, `label`, `ease_mm`, `length_scale`, `length_mm`, `adjustment`, `metrics`, `run_ms`, `selected_as_best`. If `frame_stride > 0` the selected pattern is simulated once more with frames captured. Output is the best pattern with sewing applied, the deterministic end-state simulation, and the report. `DesignFlowResult { draft, pattern, sewing_plan, result, fit_report }`.

### 13.6 CLI, MCP, and app additions

- CLI adds `design`, `sketch`, `sewing-proposal`, and `design-to-mesh` (flags and examples in [CLI.md](CLI.md)). Preview is the default for draft/proposal commands; `--accept` or `--apply` writes. `design-to-mesh --accept` writes `pattern.muslin`, `result.json`, `report.json`, `preview.svg`, `mesh.obj`, `mesh-retopo.obj`, `mesh.gltf`, `mesh.glb`, plus `animation.json` with `--frames N`, and refuses overwrites unless `--force`. `report.json` is `DesignRunReport { muslin_version, source, understanding, spec, pattern: PatternSummary, sewing_plan, fit_report, simulation: SimulationSummary, outputs: [{label, path, bytes}], timings_ms }`.
- MCP adds `design_from_prompt`, `design_from_spec`, `design_from_sketch`, `review_design`, `accept_design`, `propose_sewing`, `simulate_design` (20 tools total). Drafts are separate from the active pattern until `accept_design`; edited accepted patterns make `simulate_design` iterate edited geometry with `spec = None`; `simulate_design` stores the selected result so existing export/render tools work after it.
- App: `MuslinApp` Design assistant panel (prompt, sketch path, Generate draft, draft badge, understanding/pieces/seams/mismatches, Accept and simulate / Edit first / Discard). Accepting with a prompt fabric applies the parsed preset before simulation. `HeadlessSettings` gains `design_prompt` and `design_sketch`; `muslin-editor --design-prompt TEXT` or `--design-sketch FILE` renders the unaccepted draft preview and skips simulation (about 70 ms on llvmpipe). Version pill v0.4.0.
- Sim avatar wrap additions: `leg_left`/`leg_right` pieces wrap around the leg capsules; piece ids starting `skirt` anchor at waist height `y_at(1.04)`; sleeves and legs are skipped in torso bounds.
- Example files: `examples/sketch-dress.svg`, `examples/sketch-dress.png`, `examples/pleated-skirt.spec.json`. Showcase renders: `assets/showcase/design-prompt-draft.png`, `design-prompt-render.png`, `design-sketch-draft.png`, `design-sketch-render.png`.

### 13.7 Known limitations (v0.4.0)

- The design assistant is rule-based and deterministic, not a neural model; arbitrary prose is rejected or falls back to defaults, with ignored words listed.
- Parametric blocks are simple garment studies, not tailored production patterns; no darts, grading, lining, closures, or pockets.
- Sketch tracing is geometric and single-contour; PNG needs a plain background and dark filled silhouette/outline; no sleeves, darts, pockets, or multi-piece extraction; back is mirrored.
- Sewing proposal depends on seam naming conventions and is greedy; no partial seams or ease distribution.
- Fit score/thresholds are transparent heuristics; the loop changes only ease and length; collision count is a particle-pair proxy; the tested pleated skirt ends at 74.3/100 with mean strain 2.14% (just over the 2% target) and the sketch dress keeps its baseline at 80.75/100.
- Retopology remains pairing-only with shelf UVs; glTF has no materials/textures; colour is recorded in the name/report, not painted.
- Pattern and result schemas remain version 1 with no new required fields; v0.1-v0.3 files still load.
- Windowed app interaction, including the Design assistant panel buttons, was not manually tested in the cloud VM (no display server); verification used headless screenshots and tests. macOS release binaries are still unsigned and unnotarised.

## 14. v0.5.0 additions

### 14.1 Custom avatar measurements and pose blending (`muslin-core::avatar`)

- `AvatarMeasurements { height_cm, chest_cm, waist_cm, hip_cm }` is a full override of the size preset measurements. Validation ranges: height 120..=230, chest 60..=170, waist 45..=160, hip 65..=180 cm. `for_size(size)` returns the preset values; partial CLI values merge with `for_size` of the selected size.
- Geometry derives vertical scale from height, chest/waist/hip scales from the circumferences relative to the preset, and adds waist and hip collision ellipsoids sized from the custom values. Collision ellipsoids stay inside the wrap radius (chest `torso_rx*0.155/0.19`, `0.30*s`, `torso_rz*0.095/0.13`; waist `waist_rx*0.145/0.165`, `0.12*s`, `waist_rz*0.085/0.105`; hip `hip_rx*0.165/0.175`, `0.15*s`, `hip_rz*0.105/0.11`) so the initial garment starts outside the collider. `resolve_with(measurements, pose_blend)` resolves wrap and `mannequin_custom`/`inflated_mannequin_custom` render and collide the same geometry.
- `PoseBlend { from, to, t }` with pose enums `a_pose`, `t_pose`, `arms_down`, `sitting` and `t` in 0.0..=1.0 linearly interpolates arm angles, body offset, and sitting state. It validates finite values and non-equal or equal poses; `pose_blend` overrides `body_pose` when set.
- `SimConfig` fields `avatar_measurements: Option<AvatarMeasurements>` and `pose_blend: Option<PoseBlend>` are defaulted; summary reports them when set. CLI `--height-cm --chest-cm --waist-cm --hip-cm --pose-blend FROM:TO:T`; MCP `avatar_measurements`, `pose_blend`; app inspector fields and blend slider.

### 14.2 Per-piece fabric overrides

- `SimConfig::piece_fabrics: BTreeMap<String, FabricKind>` maps piece ids to fabric presets. Unknown piece ids fail validation with an error at simulate/config parse time. For each piece the preset supplies density (mass), stretch/shear/bend stiffness, friction, and drag; pieces without an override keep the top-level fabric/material values. CLI repeatable `--piece-fabric PIECE=FABRIC`; MCP `piece_fabrics`; scene config object; editor per-piece rows.

### 14.3 Pressure modes

- `PressureMode::{Direct, Implicit}` (default `Direct`). Direct behaviour is unchanged from v0.3.0: acceleration `pressure_pa * particle_area / mass` along the area-weighted vertex normal (outward from the torso axis on the avatar, +Y in flat layouts).
- Implicit mode computes the pressure impulse implicitly on the normal velocity and caps the velocity change per substep: `cap = max(0.35 * spacing_m / dt, 0.05)` m/s, updating the normal velocity toward the pressure-driven target without exceeding the cap. It is a velocity-limited CFL-capped update, not a closed-volume gas model. It applies the same piece filtering and normal orientation as direct.
- Exposed as CLI `--pressure-mode`, MCP `pressure_mode`, app inspector select, and scene config `pressure_mode`; summary reports `pressure_mode`.

### 14.4 Optional XPBD solver

- `SolverKind::{Pbd, Xpbd}` (default `Pbd`). XPBD uses per-constraint Lagrange accumulators for stretch, shear, bend, and crease constraints, reset to zero at each substep, with `compliance = (1 - stiffness).clamp(0, 1) * 1e-4`, `alpha_tilde = compliance / dt^2`, and `delta_lambda = (-C - alpha_tilde * lambda) / (w + alpha_tilde)` where `w` is the inverse-mass sum along the constraint gradient. Stitch constraints use stiffness 1.0. PBD projection is unchanged.
- Exposed as CLI `--solver`, MCP `solver`, app inspector select, and scene config `solver`; summary reports `solver`. PBD remains the default after the v0.5 evaluation (D-42); XPBD is an opt-in evaluation path.

### 14.5 Seam length report, regression runner, and hardening fixes

- `muslin-core::sewing::seam_length_report(pattern, tolerance_percent) -> Vec<SeamLengthReport>` reports for each mapped sewing relation: relation id/name, piece and seam ids, both flattened seam lengths in mm, signed difference `length_a - length_b`, difference percent, and whether it exceeds tolerance. The editor uses tolerance 2%.
- `muslin-core::regression` loads scene JSON `{ name, description?, pattern, config? }` where `pattern` resolves relative to the scene file and `config` is a partial `SimConfig` JSON; a `config.fabric` string applies `SimConfig::with_fabric` first and remaining config fields override it. `run_regression_dir(dir, runs)` runs each `*.scene.json` in sorted filename order `runs` times. `result_hash(result)` is FNV-1a 64 over nanometre-quantised final positions (`(coord_m * 1e9).round() as i64`) and particle/triangle counts, printed as 16 hex digits. Stability requires finite positions, max absolute coordinate <= 25 m, final max speed <= 100 m/s, and mean stretch error ratio < 0.5. `RegressionReport { schema_version: 1, muslin_version, runs_per_scene, all_deterministic, all_stable, total_elapsed_ms, scenes }`; each `RegressionSceneResult` carries runs, booleans, hash, run hashes, run_ms, particle/triangle counts, max speed, max abs coordinate, mean stretch ratio, and optional error.
- Hardening: wind drag uses backward Euler `v_new = (v + wind_drag * wind_velocity) / (1 + wind_drag)`; self-collision grid cells clamp to +/-1,000,000 with saturating neighbour indices; body collision ellipsoids stay inside the wrap radius as in 14.1. `examples/regression/` contains 8 scene files (T-shirt cotton, layered wool T-pose, pleated skirt denim, high-wind silk, high-pressure organza implicit, stretchy knit custom pose, fast/tight silk, layered per-piece fabric). CLI `muslin regression`; MCP `run_regression`.

### 14.6 Editor additions and exports

- 2D canvas: live seam labels show pair lengths and signed mismatch for tolerance 2%, coloured by pass/warn; labels are hidden when the canvas is narrower than 700 px. Tack handles (anchor, point target, line start/end) and pleat handles (start/end) draw and drag with the pointer, updating the pattern through the same edit API and history path as point edits. `muslin-core::edit` adds `set_tack` and `set_pleat`.
- Inspector: custom measurement DragValue fields with reset to preset, pose blend checkbox/From/To/slider/readout, per-piece fabric override rows, pressure mode select, solver select, and seam pair length/mismatch list.
- Export modal: format selector for `obj` (triangle OBJ), `retopo` (retopo OBJ), `gltf`, `glb`, `obj-frames` (frame directory), and `animation-cache`, with destination path and format-specific hint. Uses the same core export writers as CLI/MCP. Frame formats need captured frames.
- Headless editor: flags `--height-cm`, `--chest-cm`, `--waist-cm`, `--hip-cm`, `--pose-blend FROM:TO:T`, repeatable `--piece-fabric PIECE=FABRIC`, `--pressure-mode`, `--solver`, `--export-format`, `--export-out`, and `--ui-demo sewing|mismatch|measurements|export-dialog|tack-drag|pleat-drag`. UI demo states set real app state: `mismatch` moves one outline point via `set_outline_point`, the drag demos call the same handle drag function as pointer input, and `measurements` scrolls the inspector to the avatar section. The screenshot path runs one warm-up egui pass and merges texture updates from both passes so anchored modals and scroll requests settle.
- Pattern and result schemas remain version 1; all new config and summary fields are defaulted or optional, and v0.1-v0.4 files still load.

### 14.7 Known limitations (v0.5.0)

- Windowed pointer drag, modal clicks, and keyboard focus were not manually tested on a display; headless screenshots and Rust tests verify real UI state and drag/edit logic.
- Implicit pressure is not a closed-volume gas model; direct pressure still destabilises high pressure on light fabric.
- XPBD is evaluated with one compliance mapping and is not the default; regression hashes are deterministic on one machine/build, not across CPU architectures bit-for-bit.
- The fast/tight scene is a stress test, not continuous collision detection.
- Seam hints are hidden below 700 px canvas width; wind vector/gust frequency and arbitrary pressure piece lists remain CLI/MCP-only; glTF still has no materials or textures; macOS binaries are unsigned and unnotarised.


## 15. v0.6.0 3D studio additions

### 15.1 Fabric material previews

- `FabricMaterial` in `muslin-render` maps each `FabricKind` to a base colour, roughness, sheen, specular, and procedural pattern id: 0 plain weave (cotton poplin), 1 denim twill, 2 knit rib, 3 wool, 4 leather grain, 5 organza weave, 6 neoprene matte, plus silk with its own sheen/specular. Patterns are generated in WGSL from pattern-space millimetre coordinates; no image files, normal-map PNGs, or external textures are loaded. The shader perturbs normals and shading analytically.
- `RenderSettings.fabric` overrides the result's fabric for preview; `piece_fabrics` overrides per piece. CLI `--fabric`, editor `--fabric`, MCP `fabric`, and batch `fabric=...` accept the same fabric names (CLI clap values are hyphenated, with underscore aliases; editor/MCP accept both).
- These are stylised procedural approximations, not scan-accurate textures or measured BRDFs. glTF/GLB export still has no materials or textures.

### 15.2 Inspection overlays

- `SimulationResult` (schema 1) gains optional `seam_lines` (`ResultSeamLine` with piece index, particle indices, and points), `pinned_particles`, and `tacks` (`ResultTack` with anchor/target particle indices and points); all are defaulted and skipped when empty. Validation checks particle and piece indices. `ClothFrame` carries the same overlay geometry.
- Renderer overlays: selected piece highlight (shader tint plus outline), seam lines, pins, tacks, collision points, wireframe toggle, and a measurements readout. The app draws the readout with egui and the 2D canvas draws pin markers plus a readout; headless renders draw the readout with a built-in 5x7 bitmap font.
- CLI `--overlay selection,seams,pins,tacks,collision,wireframe,measurements|all|none` and `--selected-piece N`; editor `--overlay` and `--selected-piece`; MCP `overlays` (array) and `selected_piece`; batch `overlay=...` and `selected_piece=...`. `--ui-demo studio-overlays` enables all overlays and the front camera for screenshots.
- Overlays are render-only and are not exported to OBJ/glTF. Collision points are sampled from the final result.

### 15.3 Camera controls

- `CameraPreset::{Front, Back, Side, ThreeQuarter}` sets fixed yaw/pitch/distance/target framing. `Camera.orthographic` switches to an orthographic projection with an ortho scale derived from distance and FOV. `Camera::fit_to_bounds` fits the camera to the cloth bounds; `focus` targets a selected piece. Reset restores the default orbit.
- App: 3D toolbar buttons (reset, fit, ortho, wireframe, avatar, floor) and Studio inspector controls. CLI: `--camera-preset`, `--ortho`, `--fit`; editor: `--camera-preset`, `--ortho`/`--perspective`, `--fit`; MCP: `camera_preset`, `orthographic`, `fit_to_garment`; batch: `camera_preset=...`, `ortho=true`, `fit=true`.
- Presets are fixed bookmarks; user-saved camera bookmarks are not implemented. Fit uses the last simulation result's cloth bounds.

### 15.4 Studio look and turntable

- `LightingPreset::{Studio, Dusk, Neutral}` (analytic key/fill/rim plus ambient, no HDRI/IBL), `BackgroundStyle::{Studio, Neutral, Clean}`, and `FloorStyle::{Grid, Plain, None}`. A clean render uses `clean` background, `plain` or `none` floor, and no overlays.
- Turntable rendering takes `N` frames (1..=240) around the garment at a fixed elevation and writes `PREFIX_000.png` ... deterministically. CLI `--turntable N --turntable-dir DIR --turntable-prefix PREFIX`; editor and MCP equivalents; batch `turntable=...`, `turntable_dir=...`, `turntable_prefix=...`. Output is a PNG frame sequence, not a video encoder.
- App Studio inspector section exposes camera presets, orthographic toggle, lighting/background/floor selects, overlay checkboxes, and turntable frame count/render controls. The 3D toolbar has six Octicon icons (reset, fit, ortho, wireframe, avatar, floor); no glyphs or emoji.

### 15.5 CLI, MCP, and editor parity

- `muslin render-3d` adds `--camera-preset`, `--ortho`, `--fit`, `--lighting`, `--background`, `--floor-style`, `--fabric`, `--overlay`, `--selected-piece`, `--turntable`, `--turntable-dir`, `--turntable-prefix`.
- `muslin-editor` adds `--camera-preset`, `--ortho`/`--perspective`, `--fit`, `--lighting`, `--background`, `--floor-style`, `--overlay`, `--selected-piece`, `--turntable`, `--turntable-dir`, `--turntable-prefix`, and `--ui-demo studio|studio-overlays`.
- MCP `render_viewport` adds `camera_preset`, `orthographic`, `fit_to_garment`, `lighting`, `background`, `floor_style`, `fabric`, `overlays`, `selected_piece`, `turntable_frames`, `turntable_dir`, `turntable_prefix`. Tool count stays 21.
- `RenderSettings` is now `Clone` (not `Copy`). Pattern and result schemas remain version 1; older files still load.

### 15.6 Performance

- Release-profile wall times for single renders, overlay renders, turntable frames, headless editor simulation-while-viewing, and simulation-only runs are recorded in [PERFORMANCE.md](PERFORMANCE.md) with the machine named. No FPS value is derived and no hardware GPU or windowed frame-rate claim is made.

### 15.7 Known limitations (v0.6.0)

- Windowed pointer/modal interaction and live camera dragging were not manually tested on a display; headless screenshots and Rust tests verify real UI state and settings/camera mapping.
- Materials are procedural shader approximations; no HDRI/image-based lighting, no external texture assets, and glTF/GLB export still has no materials or textures.
- Camera presets are fixed bookmarks; no user-saved bookmarks. Fit uses the last simulation result's cloth bounds.
- Turntable output is a PNG frame sequence, not a video/GIF encoder.
- Overlays are render-only and not exported; collision points are sampled from the final result.
- Performance numbers are from one cloud VM with llvmpipe; no windowed FPS or hardware GPU claim is made. macOS binaries are unsigned and unnotarised.

## 16. v0.7.0 retopology, UVs, and export additions

### 16.1 Seam-aware UV unwrap (`muslin-core::uv`)

- `UvMethod::{SeamAware, Shelf}` (default `SeamAware`); `compute_uv_layout(result, method)` returns `UvLayout { uvs, method, island_count, seam_cut_edges, boundary_cut_edges, atlas_padding, atlas_coverage, fallback_count, islands, stats }`.
- Islands are connected triangle components after cutting seam edges (`result.seam_lines`), piece boundaries, and mesh boundaries. Each island is flattened with an LSCM-style least-squares conformal map solved by Jacobi-preconditioned conjugate gradient with two pinned boundary vertices, initialised from pattern-space coordinates. The conformal result is used only when both mean stretch error and mean area error are no worse than the pattern projection; otherwise the island falls back to the pattern projection, with a final planar projection as the guaranteed fallback.
- Islands are uniformly rescaled so UV area equals 3D area, then packed deterministically into one square atlas with 90-degree rotation and padding of 3% of the square root of total area. The old shelf-packed layout remains available through `shelf_uv_layout` and `--uv-mode shelf`.
- Distortion stats: per non-degenerate triangle, Jacobian singular values `s1 >= s2`; stretch error `|ln(s1/s2)|`; area error `|ln(s1*s2/g)|` with `g = sqrt(total UV area / total 3D area)`. `UvDistortionStats` reports mean/max stretch and area error and `texel_scale`.
- `export_diagnostics(result, ObjOptions)` returns `ExportDiagnostics { uv_shelf, uv, mesh }`: shelf layout stats (before), selected layout stats (after), and the mesh processing report. `--mesh-report PATH` writes it as JSON; MCP `export_mesh` returns it in `detail`.

### 16.2 Decimation and uniform remesh (`muslin-core::decimate`)

- `MeshProcessOptions { decimate_triangles: Option<usize>, remesh: RemeshMode::{None, Uniform}, target_edge_mm: Option<f64> }`; `process_mesh(result, uvs, options)` returns `ProcessedMesh { positions_m, normals, uvs, triangles, triangle_pieces, vertex_pieces, report }`.
- QEM edge collapse uses plane quadrics, chooses the collapse point along the edge to minimise the quadric, checks the link condition and normal flips, and interpolates UVs linearly. Seam vertices cannot collapse (seam edges preserved exactly); boundary vertices can collapse only along boundary edges. Uniform remesh splits edges longer than 1.35L and collapses edges shorter than 0.70L, keeping seam vertices fixed.
- `MeshProcessReport` records method, requested target, source/output triangle and vertex counts, before/after `MeshStats` (boundary/seam edges, mean edge length, surface area, mean UV stretch/area error), mean and p95 vertex normal deviation in degrees, area ratio, and `seam_preserved`/`boundary_preserved` flags. The triangle target is a goal; seam/boundary constraints can leave more triangles, and the report records the actual count.
- Decimation/remesh applies to OBJ, retopo, FBX, glTF, and GLB exports. glTF/GLB animation is omitted when processing changes topology; per-frame OBJ and the JSON animation cache remain available.

### 16.3 FBX, OBJ mesh import, and mesh documents (`muslin-core::fbx`, `meshio`)

- `MeshDocument` (`format: "muslin-mesh"`, `version: 1`, metres, Y up) stores positions, normals, UVs, triangles, per-triangle group/material indices, groups, PBR material factors, and stats. `mesh_document_from_processed` builds one group per piece and fabric materials from `piece_fabrics`/`fabric`.
- `export_fbx_string` / `import_fbx_string` implement ASCII FBX 7.4 with `FBXHeaderExtension`, `GlobalSettings` (`UnitScaleFactor = 100`), one `Geometry` + `Model` per piece, `Vertices`, `PolygonVertexIndex`, `LayerElementNormal` (`ByPolygonVertex`, `Direct`), `LayerElementUV` (`ByPolygonVertex`, `IndexToDirect`), `LayerElementMaterial` (`AllSame`), Lambert `Material` blocks with `DiffuseColor`/`SpecularColor`, and `Connections`. The reader parses this ASCII subset and converts coordinates with `UnitScaleFactor / 100`. Not supported: binary FBX, animation/takes, skinning, blend shapes, cameras, lights, textures, constraints, n-gons with holes, FBX 6.x/7.3 or older.
- `import_obj_string` accepts `v`, `vt`, `vn`, `f` (triangles and convex polygons fan-triangulated), `g`/`o`, and `usemtl`; it unifies vertices by position/UV/normal index, computes smooth normals when missing, and assigns neutral material factors to imported names. `.mtl` files are not parsed. `export_obj_document` writes the document as OBJ with `vt`, `vn`, groups, and `usemtl`.
- `import_mesh_file` accepts `.obj`, `.fbx` (ASCII), and `.json` (`muslin-mesh` v1). `write_mesh_document_json` writes mesh JSON. CLI `import-mesh` and MCP `import_mesh` print a summary and optionally rewrite to mesh JSON, OBJ, or ASCII FBX.

### 16.4 glTF/GLB materials and per-piece primitives

- `GltfOptions` adds `include_materials: bool` (default true), `uv_method: UvMethod` (default seam-aware), and `process: MeshProcessOptions` (default none).
- One primitive per piece, each with its own index buffer and material index. Materials are `fabric_<kind>` PBR factors: `baseColorFactor`, `metallicFactor = 0`, `roughnessFactor`, `doubleSided: true`, and `KHR_materials_sheen` with `sheenColorFactor`/`sheenRoughnessFactor`; `extensionsUsed` lists `KHR_materials_sheen`. No textures are embedded. `--no-materials` / `include_materials: false` writes one neutral material.
- Morph targets and the STEP weight animation are written only when frames exist and `process` is identity; processed exports are static.

### 16.5 Third-party load check

- Blender 4.2.9 LTS (build `a10f621e649a`, headless) loaded the T-shirt GLB and OBJ with 648 vertices, 1,092 triangles, `UVMap`, materials `fabric_denim` and `fabric_knit_jersey`, and (for GLB) 7 shape keys and the `cloth_baked_muslin_cloth` action; sheen inputs were populated. Blender rejected the ASCII FBX with `ASCII FBX files are not supported`. Full details, format matrix, measured UV/mesh stats, and limits: [EXPORT.md](EXPORT.md).

### 16.6 CLI, batch, MCP, and app parity

- CLI `simulate` and `export` add `--fbx`, `--uv-mode seam-aware|shelf`, `--decimate N`, `--remesh none|uniform`, `--remesh-edge-mm L`, and `--mesh-report PATH`; `export` adds `--no-materials`. New command `import-mesh INPUT [--output PATH] [--format json|obj|fbx] [--json]`.
- Batch adds `fbx=`, `uv_mode=`, `decimate=`, `remesh=`, `remesh_edge_mm=`, `mesh_report=`, `materials=`, `format=fbx`, and `import <input> <output> [format=json|obj|fbx]`.
- MCP `export_mesh` adds `format: "fbx"`, `include_materials`, `uv_mode`, `decimate`, `remesh`, `remesh_edge_mm`, and returns `uv_shelf`, `uv`, and `mesh` diagnostics in `detail`; new tool `import_mesh` (22 tools total).
- The desktop app keeps its existing export formats and uses the new seam-aware UVs and glTF materials through the shared core writers.

### 16.7 Known limitations (v0.7.0)

- glTF/GLB materials are factors only; no textures or image baking. OBJ has material names only (no `.mtl`); FBX has Lambert diffuse/specular factors only.
- ASCII FBX is not accepted by Blender 4.2.9; binary FBX, FBX animation/skinning/textures, and general FBX files are not supported.
- Seam-aware UVs lower mean distortion on the test scenes, but max stretch can be higher than shelf on one island; shelf remains available.
- Decimation respects seams exactly and keeps boundaries as boundaries, but boundary edge count can decrease and the requested triangle target is not guaranteed under seam/boundary constraints. Normal deviation is high at coarse targets.
- glTF/GLB animation is omitted for decimated/remeshed exports.
- Windowed editor interaction and hardware GPU performance remain unverified in this cloud VM; macOS binaries are unsigned and unnotarised.

## 17. v1.0.0 core-loop additions

### 17.1 Validation and lenient load (`muslin-core::validation`)

- `ValidationIssue { message: String, piece_id: Option<String>, segment_id: Option<String> }` names the offending piece and outline segment when the issue is tied to geometry.
- `validation_issues(&Pattern) -> Vec<ValidationIssue>` runs the same checks as `Pattern::validate` but collects every issue instead of returning the first. `Pattern::validate` returns the first issue as an error, so existing callers keep the same behaviour.
- Checks cover schema/units, unique piece/seam/internal-line/sewing/tack/pleat ids, outline segment ids and finite points, zero-length outline segments, seam lines naming existing contiguous outline segments, sewing relations naming existing pieces/seams, pins, tacks, pleats, and layer ranges.
- `Pattern::from_json_lenient` / `Pattern::load_lenient` parse a pattern and keep geometry issues that `validate` would reject (for example a zero-length segment) so the editor can open the file and highlight the issue. Structural JSON errors still fail.

### 17.2 Pattern library (`muslin-core::library`)

- Library folder: `MUSLIN_LIBRARY` environment variable, else `~/.muslin/patterns` (`default_library_dir`). A flat folder of `<slug>.muslin` files.
- `slugify(name)` lowercases, replaces non-alphanumeric runs with `-`, and trims dashes; empty names fall back to `pattern`.
- `list_library(dir) -> Vec<LibraryEntry>` reads every `.muslin` file, skips unreadable or invalid files, and returns `LibraryEntry { name, file, path, piece_count, sewing_count, bytes }` sorted by name.
- `save_to_library(pattern, dir, name, overwrite) -> LibraryEntry` creates the folder, writes pretty JSON, and fails if the file exists unless `overwrite` is true. `load_from_library(dir, name)` accepts a display name, slug, or file name. `remove_from_library(dir, name)` deletes the file and returns its path.
- CLI `library list|save|open|remove [--dir DIR] [--json] [--force]`; MCP `pattern_library` with actions `list`, `save`, `open`, `remove`; editor Pattern library modal and Save As "Save to library".

### 17.3 Editor additions

- **Dirty state:** the app tracks `dirty` on every pattern edit, undo/redo, and load/save. New, Open, and window close request a `ConfirmDiscard` modal with Save, Discard changes, and Cancel; Save opens the Save modal and continues the pending action after saving.
- **Validation UI:** a validation banner lists every issue; clicking one selects the piece and segment. The offending piece outline draws in `DANGER`; the offending segment draws as a thick red line with an alert icon, or as a red ring and alert icon when the segment is zero length. Rejected edits set a transient issue naming the piece and segment.
- **Rulers and snapping:** millimetre rulers run along the top (18 px) and left (36 px) of the 2D canvas with adaptive tick spacing. The magnet button (or `N`) toggles 5 mm snapping for point drags, cubic c1/c2 handles, internal line drags, and tack/pleat handles.
- **Pattern library and Save As:** the Save modal has a destination path and a "Save to library" section; the Pattern library modal lists saved patterns with Open and Remove buttons and a Save current pattern field.
- **Piece and segment controls:** piece rename, delete button and Delete key (blocked when only one piece remains), layer −/+ controls, segment Line/Cubic toggle, cubic c1/c2 handle dragging, internal line list with delete, remove sewing button, and FBX in the export modal.
- **Fit readout:** after simulation, the inspector shows fit score, fit ok, body penetration, and silhouette coverage from `fit::critique`.
- **Headless states:** `--ui-demo validation|library|save-as|dirty` set up the real UI state for screenshots; `MUSLIN_LIBRARY` overrides the library folder. Opening a pattern with validation issues does not start a failing simulation.

### 17.4 CLI, batch, and MCP parity

- CLI adds `validate [--json]`, `remove-sewing --id ID`, and `library list|save|open|remove [--dir DIR] [--json] [--force]`.
- Batch adds `validate`, `library action=list|save|open|remove [name=...] [dir=...] [output=...] [force=true|false]`, and every pattern edit command: `add_piece`, `rename_piece`, `remove_piece`, `set_point`, `add_point`, `remove_point`, `set_segment`, `add_seam`, `remove_seam`, `add_internal_line`, `remove_internal_line`, `add_sewing`, `remove_sewing`, `set_layer`, `add_tack`, `remove_tack`, `add_pleat`, `remove_pleat` (underscore or hyphen names). Batch `simulate` adds `height_cm`, `chest_cm`, `waist_cm`, `hip_cm`, `pose_blend`, `piece_fabrics`, `pressure_mode`, `solver`; batch `render3d` adds `no_avatar`/`no_floor` aliases.
- MCP adds `remove_sewing`, `validate_pattern`, and `pattern_library` (25 tools total). `run_simulation` returns `avatar_measurements`, `pose_blend`, and `piece_fabrics` alongside `summary`.
- `muslin-core::edit::remove_sewing` removes a sewing relation by id and validates the result.

### 17.5 Core-loop verification

- `crates/muslin-cli/tests/cli.rs::v10_core_loop_without_json_edits_works` runs the full loop through CLI commands, a batch script, and 14 MCP stdio requests, asserting files, config values, materials, decimation counts, and library entries.
- `crates/muslin-mcp/tests/protocol.rs::v10_validate_library_and_remove_sewing_tools_work` covers the new MCP tools and error cases.
- `scripts/core-loop.sh` runs the loop with release binaries and the headless editor; recorded output is in [CORE_LOOP.md](CORE_LOOP.md).
- [MATRIX.md](MATRIX.md) records the task matrix (29 yes, 3 partial, 1 no) and the gap list.

### 17.6 Known limitations (v1.0.0)

- Windowed interaction (live dragging, keyboard shortcuts, modal clicks, window resizing) is unverified in the cloud VM; verification used headless screenshots and Rust tests.
- Darts are straight internal lines (partial); fit is measured but not auto-resized in the editor (partial); retopology is quad pairing plus decimation/remesh, not a true quad remesher (partial); sewing order is not implemented (no).
- ASCII FBX only; no image textures; no manual UV editor; no trim/hardware; no animation editor; no imported avatars or full measurement tables; flat pattern library without thumbnails or block libraries.

## 18. v1.1.0 sewing order and auto-fit additions

### 18.1 Sewing stages (`muslin-core::pattern`, `edit`, `mesh`, `sim`)

- `SewingRelation` gains `stage: u32` with `#[serde(default)]` (default 0) and a `pattern` validation rule `stage <= 999`. `PatternSummary` gains `sewing_stage_count: usize`, the number of distinct stages used (0 when there are no relations). Existing pattern files load unchanged and every relation starts at stage 0.
- `muslin_core::set_sewing_stage(pattern, sewing_id, stage) -> Result<()>` (exported at crate root) sets a relation's stage and validates the pattern; an unknown id or a stage above 999 is an error.
- Meshing records each stitch pair's stage in `ClothTopology.stitch_stage`; `SewingMeshReport` gains `stage` (serde default 0). When a pair could come from more than one staged relation, the earliest stage wins.
- `SimConfig` gains `sewing_ramp_steps: Option<usize>` (must be 1..=steps when set). Let `max_stage` be the highest stage in the pattern and `ramp = sewing_ramp_steps.unwrap_or(steps)`. A stitch with stage `k` is held active (distance constraint enforced) starting at step `1 + ceil(ramp * k / (max_stage + 1))`. Stage 0 is active from step 1, so a pattern whose stages are all 0 simulates bit-identically to v1.0.0. Inactive stitches stay in the mesh but are not constrained; both the PBD and XPBD loops use the same staged rule.
- `SimulationSummary` gains `sewing_max_stage: u32` and `sewing_ramp_steps: usize` (both serde default 0), recorded as the actual applied values.
- Editor: `SewingForm.stage` and a Stage field in the Add sewing modal; each sewing row shows `stage N`; the selected relation has Stage −/+ buttons that call `set_sewing_stage` through the normal undo/edit path. CLI: `add-sewing --stage N`, `set-sewing-stage --id ID --stage N [--output PATH]`, `simulate --sewing-ramp-steps N`. MCP: `add_sewing` `stage?`, new tool `set_sewing_stage`, `run_simulation` `sewing_ramp_steps?`.
- Batch: `add_sewing ... stage=N`, new command `set_sewing_stage id=ID stage=N`, and `simulate ... sewing_ramp_steps=N`.

### 18.2 Automatic fit resize (`muslin-core::pipeline::auto_fit_pattern`)

- `AutoFitOptions { max_iterations: usize, sim: SimConfig }` (serde default) has `max_iterations` default 2 (capped at 4) and a default `sim` with `avatar = true`, `steps = 110`, `spacing_mm = 30.0`, `substeps = 2`, `iterations = 8`. `auto_fit_pattern(&Pattern, &AutoFitOptions) -> Result<AutoFitResult>` validates the pattern and config, forces `sim.avatar = true`, and runs the same critique/retry loop as the design flow on any pattern.
- Iteration 0 is the unchanged pattern. Each retry calls `transform_pattern_ease(pattern, ease_mm, length_scale)` — the same transform the design pipeline uses, now also transforming pin points, tacks (at and target points/lines), internal lines, pleats (start/end), and sewing/pin references stay by id. Width ease is applied as a uniform scale about X = 0; length scale is applied about Y = 0, or about the pattern's minimum Y when the pattern starts within 100 mm of Y = 0. `auto_fit_pattern` then simulates, calls `fit::critique`, keeps the highest `fit_score` (ties keep the earlier run), and stops after `max_iterations` retries.
- `AutoFitResult { pattern, result, fit_report }` returns the best pattern, its `SimulationResult`, and the `FitReport` (every iteration with ease, length scale, length mm, adjustment, reason, metrics including fit score, fit ok, mean/max strain, body penetration count and depth, gap, collision pairs, stitch gap, ground contact, silhouette coverage, run times, and `selected_as_best`, plus `best_iteration`, `best_fit_score`, `best_fit_ok`, simulation settings, and decision).
- CLI `auto-fit <INPUT> [--max-iterations N] [--steps N] [--spacing MM] [--substeps N] [--iterations N] [--fabric NAME] [--body-size s|m|l] [--body-pose a-pose|t-pose|arms-down|sitting] [--output PATH] [--result PATH] [--report PATH] [--json]` writes the best pattern (input is overwritten unless `--output` is given), optional result and report JSON, and prints a fit summary or the report with `--json`. MCP `auto_fit_pattern` takes the same options (`max_iterations`, `steps`, `spacing_mm`, `substeps`, `iterations`, `fabric`, `body_size`, `body_pose`), commits the best pattern as the active pattern, stores its result as the last result with `stale: false`, and returns `{ pattern: PatternSummary, fit_report, summary, sewing, frames_captured, stale: false }`.
- Editor: an **Auto-fit pattern** button in the inspector starts a worker that runs the baseline plus up to 2 candidates (`max_iterations = 2`; steps are capped at 80 in the UI run). When it finishes, the best pattern replaces the current pattern through the normal undo/edit path, the result and fit metrics are applied, and the status line reports the chosen iteration and score. `--ui-demo auto-fit` runs the real worker path headlessly with `max_iterations = 1` and `steps = min(config.steps, 80)`.

### 18.3 Tests, matrix, and limitations (v1.1.0)

- Core tests: `sim::tests::staged_sewing_delays_later_stages` (stage 0 active from step 1, later stages activate at computed steps; all-zero stages keep every stitch active from step 1), `edit::tests::set_sewing_stage_validates_and_updates`, and `pipeline::tests::auto_fit_loop_reports_iterations_and_keeps_best`.
- CLI test `v11_sewing_order_and_auto_fit_work` covers `add-sewing --stage`, `set-sewing-stage`, staged `simulate` summary fields, `auto-fit` outputs, and the batch equivalents. MCP test `v11_sewing_stage_and_auto_fit_tools_work` covers `add_sewing` stage, `set_sewing_stage`, `auto_fit_pattern`, `run_simulation` `sewing_ramp_steps`, and state after auto-fit.
- [MATRIX.md](MATRIX.md) is now 31 yes, 2 partial, 0 no (33 rows); the gap list has darts and retopology only. Sewing order and fit moved to `yes`.
- Limitations: stages activate at computed step fractions, not exact per-relation frames, and sewn stages are never released; auto-fit resizes uniformly around X = 0 and the Y origin, and does not move individual points, transfer darts, or show fit pressure maps; windowed interaction (Stage −/+ buttons, Auto-fit button) is still unverified in the cloud VM.

## 19. v1.2.0 GitHub Primer UI additions

### 19.1 Primer tokens and theme (`muslin-app::primer`)

- `crates/muslin-app/src/primer.rs` ports GitHub Primer into the native egui editor. Token values come from `@primer/primitives` 11.10.1: `fgColor-*`, `bgColor-*`, `borderColor-*`, `control-bgColor-*`, `control-checked-bgColor-*`, `button-primary-*`, `button-danger-*`, `focus-outlineColor`, `selection-bgColor`, `overlay-backdrop-bgColor`, and `shadow-resting-*` for both light and dark palettes (`LIGHT`, `DARK`).
- Type scale constants follow Primer `text-*` at a 16 px root: `TEXT_CAPTION` / `TEXT_BODY_SMALL` 12, `TEXT_BODY_MEDIUM` 14, `TEXT_BODY_LARGE` / `TEXT_TITLE_SMALL` 16, `TEXT_TITLE_MEDIUM` / `TEXT_SUBTITLE` 20, `TEXT_TITLE_LARGE` 32, `TEXT_DISPLAY` 40, `TEXT_CODE_BLOCK` 13. `FONT_STACK_SANS` and `FONT_STACK_MONO` keep Primer's stack strings verbatim; bundled Inter and JetBrains Mono (SIL OFL) stand in at runtime because egui cannot query OS font stacks.
- Spacing constants `SPACE_XXS` 2, `SPACE_XS` 4, `SPACE_SM` 8, `SPACE_MD` 12, `SPACE_LG` 16, `SPACE_XL` 24 follow Primer's 4 px scale. Radii: `RADIUS_SMALL` 3, `RADIUS_DEFAULT` 6, `RADIUS_LARGE` 12, `RADIUS_FULL` pill. Control sizes: `CONTROL_SMALL` 28, `CONTROL_MEDIUM` 32, `CONTROL_LARGE` 40; `BORDER_DEFAULT` 1 px.
- Semantic accessors (`bg()`, `surface()`, `surface_2()`, `surface_3()`, `line()`, `line_strong()`, `text()`, `muted()`, `faint()`, `brand()`, `on_brand()`, `success()`, `warning()`, `danger()`, `info()`) read the active palette through a runtime `AtomicBool`; `primer::apply` resolves the mode and OS theme, rebuilds egui `Visuals` (window, panel, widget, selection, text cursor, widgets, popup shadow), and `primer::setup` installs fonts and applies once.
- `ThemeMode::{System, Light, Dark}`. `System` follows `ctx.system_theme()` and falls back to light when the OS reports nothing. A user pick persists to `~/.muslin/ui-theme` (`System`, `light`, or `dark`); parsing ignores case and whitespace and falls back to `System` on missing or unknown values. CLI `--theme system|light|dark` overrides the mode for one window or screenshot run without saving.
- Primer widgets: `icon_button` (32 x 32, 16 px octicon, 6 px radius, tooltip), `action_button`, `danger_button`, primary button paint with hover/active/border roles, `checkbox` (16 px box, 3 px radius, octicon check), `slider` (Primer track, accent fill, round ringed thumb), `segmented` (used for Theme), `pill`, `section_label`, and `draw_mark`. Settings adds a Theme section with the segmented `System`/`Light`/`Dark` control; `--ui-demo settings` and `--ui-demo physics` capture the settings and lower-inspector states.
- Every panel, menu, button, input, list, table, tab, toggle, slider, dialog, and modal uses Primer tokens and components. Layout: top bar 48 px, tool rail 48 px, inspector 320 px, timeline 48 px, status bar 32 px. Modals are opaque Primer cards with a dimmed backdrop, 12 px radius, 1 px border, header close octicon, and no fade-in animation. Seam hint chip widths are measured with the real layout and clamped inside the canvas.

### 19.2 Octicons (`muslin-app::icons`)

- `crates/muslin-app/assets/octicons/` holds 38 unmodified `@primer/octicons` 19.44.0 SVG files (MIT). `icons.rs` parses their real SVG path data (M/m, L/l, H/h, V/v, C/c, S/s, Q/q, T/t, A/a, Z/z; even-odd scanline fill), rasterises once per `(context, icon)` to a 64 x 64 alpha texture with 4 x 4 supersampling, caches it in a thread-local map, and tints it with the active theme foreground through `painter.image`. Old UI aliases map to real octicon names (for example `save` → `file-check-16`, `magnet` → `table-16`, `spline` → `graph-16`, `layers` → `stack-16`, `rotate-3d` → `sync-16`, `library` → `book-16`). Layer −/+ controls are octicon icon buttons; no typed glyph or emoji is used for a UI icon.

### 19.3 Tests, screenshots, and limitations (v1.2.0)

- Unit tests in `primer.rs`: theme mode resolution for System/Light/Dark under OS dark, OS light, and unknown OS preference; saved-preference parsing; body-text contrast at least 4.5:1 for `text()` on `bg()` and `surface()`, `muted()` on `bg()` and `surface()`, and `on_brand()` on all emphasis fills in both palettes.
- Real windowed captures: `muslin-editor --theme light` and `--theme dark` were run under Xvfb on llvmpipe and captured from the root window (`assets/showcase/v12-primer-light.png`, `v12-primer-dark.png`, 1440 x 900). Headless screenshots cover 2D light, settings dark, library light, and export light.
- v1.2.0 changes the UI only: pattern schema `1`, result schema `1`, solver, CLI commands (except editor `--theme`), batch, and MCP tools (27) are unchanged; the matrix stays 31 yes, 2 partial, 0 no.
- Limitations: live pointer/keyboard/modal interaction and clicking the Settings control were not manually tested in this VM; window rendering was captured under Xvfb. Inter and JetBrains Mono stand in for Primer's font stack. The 3D viewport scene, SVG software preview, and `render-3d` output keep their existing look. Windowed frame rate and hardware GPU performance remain unmeasured.

## 20. v1.3.0 full darts, all-quad retopology, sewing timing, and OBJ materials

### 20.1 Full darts (`muslin-core::pattern`, `edit`, `mesh`, `sim`)

- `InternalLine.dart: Option<DartSpec>` (serde default, skipped when none). `DartSpec { apex: Vec2, leg_a: Vec2, leg_b: Vec2 }` with `mouth_center()`, `intake_mm()`, `length_mm()`, and `validate()` (apex-to-mouth length > 0, intake > 0, non-degenerate wedge). Pattern schema remains `1`; old files load with `dart: None` and keep the legacy fold-line behaviour.
- Validation requires `kind == dart` when a spec is present and checks the dart geometry. `add_dart`, `update_dart`, `set_dart_intake`, `rotate_dart`, and `transfer_dart` are exported from `muslin-core`, validate the result, and roll back through `apply_edit` on error.
- Meshing closes the wedge between the legs in the rest shape: particles inside the wedge are mapped onto the dart axis with a lift and the two legs are tied with crease pairs. The solver uses those crease constraints, so the dart holds its intake at rest and folds along the apex-leg axis.
- Editor: the Dart tool creates a full dart from the drag axis (mouth width 30 mm, clamped to 35% of length); canvas handles drag apex (`DartApex`) and both legs (`DartLegA`, `DartLegB`); the selected piece inspector edits intake and rotates ±5°. CLI: `add-dart`, `set-dart`, `rotate-dart`, `transfer-dart`. MCP: `edit_piece` `add_dart`, `set_dart`, `rotate_dart`, `transfer_dart`.

### 20.2 All-quad retopology (`muslin-core::retopo`)

- `RetopoOptions { uv_method, target_quads: Option<usize> }`. `target_quads` must be at least 4; CLI `--retopo-quads`, MCP `retopo_quads`, and the editor Export modal Quad budget set it.
- Default: one linear Catmull-Clark subdivision on the source triangles; each triangle becomes three quads from its corners, edge midpoints, and centroid. Output has `3 * source_triangles` quads, `triangles` and `triangle_pieces` are empty, `quad_only` is true, `target_quads` is recorded, and `paired_triangle_count` equals the source triangle count. UVs are taken from the source UV layout and averaged onto edge and face points; normals are area-weighted on the quads.
- Budget: when `3 * source_triangles > target`, the source mesh is QEM-decimated with sealed seam vertices to `floor(target / 3)` triangles (minimum 4) before subdivision. The budget is a target, not a hard cap under seam/boundary constraints; reports give the actual quad count (`quad_count()`, OBJ `# quads:`, MCP `detail.quads`). Retopo OBJ header includes `# quad only: true`, `# leftover triangles: 0`, and `# target quads: N` when set.
- Not implemented: field-aligned/edge-loop remeshing, curvature alignment, hard face-count guarantee, interactive retopology.

### 20.3 Explicit sewing timing (`muslin-core::pattern`, `edit`, `mesh`, `sim`)

- `SewingRelation.start_step: Option<usize>` and `release_step: Option<usize>` (serde default, skipped when none). Validation requires each present value >= 1 and, when both are present, `release_step > start_step`. `set_sewing_timing(pattern, sewing_id, start, release)` sets or clears them and validates; CLI `set-sewing-timing`, MCP `set_sewing_timing`.
- `ClothTopology` records `stitch_start_step` and `stitch_release_step` per pair; `SewingMeshReport` includes `start_step` and `release_step`. In PBD and XPBD a pair with explicit timing is inactive before `start_step`, active from `start_step` through `release_step - 1`, and released from `release_step`; pairs without explicit timing keep the v1.1 stage ramp. `add_sewing` in CLI/MCP/batch accepts the timing values; the editor Add sewing form and selected-relation timing editor (with Clear) edit them.
- `PinGroup.release_step: Option<usize>` and `Tack.release_step: Option<usize>` (serde default, skipped when none; validation requires >= 1 when present). `set_pin_release(pattern, pin_id, release)` and `set_tack_release(pattern, tack_id, release)` set or clear them. `ClothTopology` records `pin_release_steps` and `tack_release_steps` (`usize::MAX` for never release). A pin with release step R holds its particles for steps `< R` and frees them from step `R`; a tack with release step R projects for steps `< R` and is skipped from step `R`. Editor timeline draws green ticks for sewing starts and amber ticks for seam, pin, and tack releases, with a cue count in the frame readout. CLI `set-pin-release`, `set-tack-release`; MCP `edit_piece` actions `set_pin_release`, `set_tack_release`, and `add_tack` `release_step`.

### 20.4 OBJ material sidecar (`muslin-core::export`)

- `export_mtl_string` writes a Wavefront `.mtl` with one material per fabric used (`newmtl fabric_<name>`, `Kd` diffuse colour, `Ks` specular, `Ns` shininess, `d` opacity, `Pr` roughness). `write_obj` and `write_obj_with_options` write `<stem>.mtl` beside the OBJ and insert `mtllib <stem>.mtl`. Retopo OBJ is geometry-only. OBJ import still ignores `.mtl`.

### 20.5 Tests, screenshots, and limitations (v1.3.0)

- New tests: `edit.rs::full_dart_edits_validate_and_manipulate`, `edit.rs::sewing_timing_validates_and_updates`, `edit.rs::pin_and_tack_release_timing_validates_and_roundtrips`, `sim.rs::full_dart_closes_intake_in_rest_shape_and_drives_solver`, `sim.rs::explicit_sewing_start_and_release_change_stitch_timing`, `sim.rs::pin_release_frees_cloth_and_changes_final_positions`, `export.rs::obj_writer_emits_sidecar_mtl_with_fabric_materials`, retopo tests, CLI `darts_sewing_timing_quad_retopo_and_mtl_work`, MCP `dart_manipulation_sewing_timing_and_quad_retopo_tools_work`, editor dart handle drag in `dragging_tack_and_pleat_handles_updates_the_pattern`.
- v1.3.0 captures: `assets/showcase/v13-dart-light.png`, `v13-dart-dark.png`, `v13-sewing-timing-dark.png`, `v13-export-retopo-light.png` (headless real UI). Matrix is 33 yes, 0 partial, 0 no; MCP has 28 tools.
- Limitations: darts are straight and transfer is CLI/MCP only; retopology is linear and its budget can stay above target under seam constraints; live pointer interaction with the new handles/fields was not manually tested in this VM; OBJ textures are generated procedural 64 x 64 maps (glTF/GLB and FBX are factor-only), no `.mtl` import, binary FBX, manual UV editor, trim/hardware, or animation editor.


## 21. v1.4.0 avatar import, animation, multi-layer, fabric library, and solver

### 21.1 Imported avatars (`muslin-core::body`)

`ImportedAvatar` holds `source_format` (`obj`, `gltf`, `glb`), vertices (metres), triangles, normals, optional UVs, skin joints/weights, and animation clips (`AvatarAnimation { name, duration_s, channels }`). `load_avatar_file(path)` and `load_avatar_file_with_clip(path, option)` parse OBJ, glTF 2.0 JSON, and binary GLB, including base64 data-URI buffers. Meshes are normalized to a standing avatar scale in metres. Imported triangles must have outward winding; `AvatarCollider` uses a BVH and pseudo-normal inside/outside projection, with cloth pushed to the outward side. `SimConfig::imported_avatar` replaces the built-in mannequin; `SimulationResult::avatar_mesh` reports the imported mesh and `SimulationFrame::body_positions_m` stores the posed body vertices per captured frame.

### 21.2 Animated drape

During each simulation step, a skinned avatar is posed from the selected clip's translation and rotation channels at simulation time; joint matrices are computed, skinned vertices replace the body positions, and the collider is updated before cloth projection. Captured frames keep the body pose at that step so the editor timeline and renderer draw the drape over the moving body. The clip plays linearly, not looped.

### 21.3 Multi-layer collision

Each piece has `layer: u8` (0 innermost). Cross-layer pairs use per-piece thickness, `config.layer_gap_mm`, and symmetric mass-weighted position correction; `layer_gap_mm` is part of `SimConfig`. Layer order is preserved in a three-layer stack (`TemplateKind::Stack`, pieces `base`/`middle`/`top` on layers 0/1/2). Collision is particle-based, so matching lattices collide reliably; offset lattices may miss contact.

### 21.4 Fabric preset library

`FabricKind` has 20 presets (`cotton_poplin`, `denim`, `silk`, `knit_jersey`, `wool`, `leather`, `organza`, `neoprene`, `linen`, `chiffon`, `satin`, `crepe`, `flannel`, `corduroy`, `canvas`, `tweed`, `velvet`, `nylon`, `fleece`, `tulle`). `FabricPresetInfo` exposes name, category, description, tags, and `FabricParams`. `search_fabrics(query)` matches name, category, tags, description, and aliases case-insensitively. CLI `fabric list/show` and MCP `search_fabrics` expose the library.

### 21.5 Solver performance changes

Self-collision reuses `SelfCollisionScratch` (vertex grid, pair set with FNV `GridHasher`, candidate lists). Contacts reject on squared distance and on the max-target bound before grid lookups; ellipsoid and capsule collider rejection compare squared lengths without `sqrt`. No schema change is claimed; measured results are in [PERFORMANCE.md](PERFORMANCE.md#v140-measurements-2026-12-21).

### 3.3 v1.5.0 trim, block, and pleat rules

- `Pattern.trims` is optional and defaults to an empty list; existing v0.1-v1.4 files deserialise unchanged.
- Each trim needs a non-empty unique id, an existing piece, and an existing seam line or internal line on that piece. `spacing_mm` is in 0.5..=1000, `size_mm` in 0.5..=200, `offset_mm` in -200..=200, and `start_mm >= 0`. `material` is any fabric preset and supplies the rendered material; it does not change the cloth solver. In JSON the attachment is flattened: `{ "attachment": "seam", "seam": "hem" }` or `{ "attachment": "internal_line", "line": "centre_front" }`.
- `Pleat.kind` defaults to `knife` and `Pleat.count` defaults to 1; count must be 1..=64. Knife folds to one side of the fold line; box folds spread symmetrically on both sides.
- Trims are meshed after the cloth: each trim vertex is bound to the nearest cloth triangle with barycentric weights and a local rest-space offset `[along, across, normal]`. The result JSON stores `trims` with evaluated `vertices`, `triangles`, `thread_triangles`, and `bindings`; result validation checks triangle indices, binding weights, finite values, and counts.
- Block insertion is an edit operation (`insert_block`): it adds the block's pieces at an offset as normal pieces and validates the whole pattern; duplicate piece ids are rejected. There is no separate block object in the saved pattern.
- OBJ, FBX, glTF, and GLB exports append trim geometry under groups/nodes `trim_<id>` and `trim_<id>_thread`, using the trim's fabric material plus a `trim_thread` accent material.

### 3.4 v1.6.0 closure, sewing, rig, and benchmark rules

- **Buttonholes.** `Pattern.buttonholes` is a list of `Buttonhole { id, name, piece, at, angle_deg, length_mm }`; ids are unique, the piece must exist, `at` must be inside the piece, `angle_deg` finite, and `length_mm` in 2..=200. A `Trim` of kind `button` may set `buttonhole` (must exist, unique link across button trims) and `fastened` (default true). Removing a hole clears the link. `PatternSummary.buttonhole_count` reports the count.
- **Trim collision.** `TrimMesh.colliders` holds `TrimCollider::Sphere` for buttons and `TrimCollider::Capsule` for zippers. After each solver step, cloth particles not on the trim's owning piece are projected out of each volume with a 0.4 mm margin; the count is `trim_collision_count` and `trim_collider_count` is the number of volumes. Result `trims[]` records `buttonhole`, `fastened`, `open_fraction`, and `collides`; `buttonholes[]` records id, name, piece, linked button trim, fastening state, evaluated vertices/triangles, and bindings.
- **Button closures.** A linked, fastened button creates a `ButtonClosure { trim_id, buttonhole_id, button, hole, fastened }` constraint that projects the button-bound particle to the hole-bound particle with rest 0; that particle pair is excluded from self-collision. Unfastening removes the closure. Summary `fastened_button_count` counts active closures.
- **Zipper opening.** `Trim.open_fraction` is 0..=1. Zipper stations with `fraction > 1 - open_fraction` are open; consecutive opposite-side stations get rest gap `size_mm * 0.65` mm instead of 0, changing the simulated shape. Summary fields: `zipper_constraint_count`, `zipper_open_count`.
- **Block sewing.** `sew_block(pattern, piece_id, target)` requires an existing block-derived piece and a different target piece; it adds ordinary sewing relations and returns their ids. Sleeve `cap_front` maps to the target front armhole, `cap_back` to the back armhole, and underarm seams pair; generic blocks pair side then shoulder seams by matching names. `unsew_block` removes relations created by sewing that block. Darts and seam lines are never modified; failures leave the pattern unchanged.
- **Rig.** `SimulationResult.rig` is `Some(RigData)` when `rig_animation` is enabled: 13 joints fitted to garment bounds, per-vertex two-nearest-joint inverse-square weights, and `clip` tracks (`walk`, `turn`) keyed on solver frame times. `export_rig` and glTF/GLB export (`include_animation && identity`) write `JOINTS_0`/`WEIGHTS_0`, joint nodes, skin inverse bind matrices, and animations `cloth_baked`, `walk`, `turn`.
- **Benchmark.** `muslin bench` runs `tshirt_avatar_60`, `layered_outfit_avatar_40`, `ensemble_trims_avatar_60`, and `stack_three_layer_flat_60` for `--runs` repeats; JSON schema version 1 carries machine `{hostname, cpu_count, cpu_model, os, arch}`, `peak_rss_mb`, `memory_metric`, `cpu_time_metric`, and per-scene runs, medians, particle/triangle counts, and hash.

### 3.5 v1.7.0 rigid trim, seam, rig, and live-check rules

- **Rigid trim bodies.** `TrimMesh.bodies` holds `TrimBodySpec { kind: TrimBodyKind, ... }` bodies for buttons, zipper sliders, and pulls; each body is bound to cloth triangles and solved each step with gravity, a tether spring, cloth-triangle collision/friction, and push-out on nearby cloth particles. Result JSON `trims[].bodies[]` (`ResultTrimBody`) reports body kind, position, contacts, and state; summary adds `trim_body_count`, `trim_body_collision_count`, and validation checks finite values and counts.
- **Per-tooth zipper.** `TrimMesh.teeth` holds generated zipper teeth with side and open flags; `open_fraction` drives slider travel and teeth open in order from the slider position (fully open marks all teeth open). Result JSON `trims[].teeth[]` (`ResultZipperTooth`), slider travel, and pull travel report the state; summary adds `zipper_tooth_count` and `zipper_open_tooth_count`.
- **Arbitrary seam sewing.** `sew_seams(pattern, piece_a, seam_a, piece_b, seam_b, name, reverse_b)` accepts any existing seam line on any existing piece, including both seams on one piece, and adds a normal `SewingRelation` with a unique id; validation rejects missing pieces/seams and self-referential seams that do not exist, and failure leaves the pattern unchanged. `unsew_seams(pattern, id)` removes the relation. `list_sewing(pattern)` returns every relation with both seam lines, stage, timing, and whether both seams exist. Schema stays `1`.
- **Rig editing.** `RigData` carries `ik_handles` (serde default empty) and optional clip tracks; `add_joint`, `remove_joint`, `move_joint`, `rename_joint`, `set_joint_parent`, `ik_chain`, `add_ik_handle`, `solve_ik_handle` (CCD), `apply_ik_handle`, and `retarget_clip` preserve validity: joint indices in skin weights, clip tracks, and handles are remapped on removal, weights renormalized, skin joint indices kept `0..n` in order, and validation rejects invalid parents, duplicate names, cycles, non-finite coordinates, or out-of-range joints. Retargeting matches joints by name from a source rig/result and writes a target clip. glTF/GLB export after editing stays valid.
- **Live check and UI.** `muslin-editor --ui-demo trim|blocks|rig` configures the live window for those panels; `--theme light|dark` selects Primer palettes. Icons remain Octicon SVGs only (no typed glyphs or emoji), and panels fit at 1440 x 900 with nothing below the fold. Xvfb + xdotool verification is recorded in `docs/releases/v1.7.0.md` and `assets/showcase/v17-live-*.png`.

## 22. v1.8.0 pattern import, layered pressure, body motion, and spatial hash

### 22.1 Pattern import (`muslin-core::pattern_import`)

`import_pattern_file(path, &PatternImportOptions)` and `import_pattern_str(text, format, name, &options)` return `(Pattern, PatternImportReport)`. Options are `scale` (extra multiplier after unit conversion, default 1.0), `layer` (piece collision layer, default 0), and `sew_matching_edges` (default true). SVG reads `viewBox`/width/height user units as millimetres and supports `path`, `polygon`, `polyline`, `line`, `circle`, and `rect`; DXF reads LINE, LWPOLYLINE, and CIRCLE entities and converts with `$INSUNITS`. Closed outlines become pieces; holes become closed `InternalLineKind::Hole` cut lines; grain lines become `InternalLineKind::Grainline` internal lines. Matching piece edges within 0.5 mm create seam lines and then ordinary v1.7 arbitrary-seam sewing relations. SVG `muslin-notch` and `muslin-seam-allowance` entities (attributes `data-notch-id`, `data-piece-id`, `data-segment-id`, `data-kind`, `data-t`, `data-depth-mm`, `data-label`, `data-allowance-mm`, `data-edge-allowances`) and DXF `MUSLIN_NOTCH` / `MUSLIN_SEAM_ALLOWANCE` XDATA (`MUSLIN_NOTCH ...`, `MUSLIN_SA ...`, `MUSLIN_PIECE ...`) restore `Pattern.notches` and `Pattern.seam_allowances`; `scale` also scales notch depth and allowance millimetres. Plain external entities without embedded metadata are accepted as fallbacks, such as QCAD notches/allowance polylines, and without geometry only the metadata is restored. `PatternImportReport` carries `format`, `source_units`, `mm_per_unit`, `piece_count`, `hole_count`, `grainline_count`, `notch_count`, `seam_allowance_count`, `seam_count`, `sewing_relation_count`, `ignored_metadata`, and `elapsed_ms`. `ignored_metadata` lists each dropped item by exact label (`SVG element title`, `SVG element text`, `SVG attribute <name>`, `SVG presentation attribute <name>`, `DXF header <VAR>`, `DXF entity <TYPE>`, `DXF group code <N>`, `DXF layer <name>`); SVG `<title>`/`<text>`, unknown `data-*`, presentation attributes and DXF header variables other than `$INSUNITS`, unsupported entities and extra group codes are never silently applied. Samples: `examples/patterns/muslin_sample_tee.svg` and `.dxf` (2 pieces, 1 hole, 2 grain lines, 2 sewing relations) and `examples/patterns/metadata_sample.svg` and `.dxf` (2 pieces, 1 grain line, 1 V notch, 3 seam allowance rules; round-trip test `crates/muslin-core/tests/v27_pattern_import_metadata.rs`). Measured import time on host `k11fifbu5e` (release CLI, median of 10 runs): SVG 0.069 ms, DXF 0.048 ms; `elapsed_ms` is 0 in the wasm browser build (no wall clock).

### 22.2 Layers and pressure

`SimConfig.layer_settings: Vec<LayerSetting>` where `LayerSetting { layer: i32, fabric: Option<FabricKind>, pressure_scale: f64 }`. `pressure_scale` is clamped to 0..=2 and multiplies `pressure_pa` for particles on that layer; a layer fabric applies to pieces on that layer unless `piece_fabrics` overrides the piece. Existing layer-difference self-collision (`layer_gap_mm` and per-piece thickness) keeps the inner layer from passing through the outer layer through a full drape. CLI uses repeatable `--layer-fabric LAYER=FABRIC` and `--layer-pressure LAYER=SCALE`; MCP uses `run_simulation.layer_settings`.

### 22.3 Body motion

`BodyMotion { None, Walk, Turn }` plus `SimConfig.body_motion_cycles` (>= 1). Walk applies deterministic limb-swing rotations and root bob; turn applies a yaw oscillation (±0.85 rad). Motion is applied once per simulation step, requires `avatar = true` and `imported_avatar = None`. Summary fields: `body_motion`, `body_motion_start_step`, `body_motion_end_step`, `body_motion_cycles`, `body_motion_peak_displacement_m`. CLI flags: `--body-motion walk|turn`, `--motion-cycles N`. On host `k11fifbu5e` (release, 45 steps, spacing 40, avatar, frames every 15 steps), captured frames are steps 0, 15, 30, 45, motion runs steps 1..=45 for one cycle, max stitch gaps are 0.65 mm (walk) and 3.80 mm (turn), and peak centroid displacements are 1.48 mm (walk) and 6.67 mm (turn).

### 22.4 Self-collision and UI

The solver self-collision broad phase uses a compact packed-key open-addressed spatial hash with contiguous, index-ordered particle buckets. Pair visit order is preserved, so the v1.7 reference scene hashes are unchanged: `tshirt_avatar_60` `3ab2837072a18f9a`, `layered_outfit_avatar_40` `70f381628236a3d7`, `ensemble_trims_avatar_60` `2ece042284727d65`, `stack_three_layer_flat_60` `e97757c3dc0e5c79`. The editor adds an SVG/DXF import modal (top-bar upload button), a Layer stack panel at the top of the inspector (per-layer fabric combo, pressure drag value 0..2x, Body motion combo and Cycles), and timeline playback controls (play/pause, previous/next, loop, speed 0.5x/1x/2x). New demo states are `--ui-demo pattern`, `layer-stack`, and `motion`; screenshots are `assets/showcase/v18-*.png`.

## 20. v1.9.0 additions

- **Grading (`grading.rs`):** sizes XS, S, M, L, XL, XXL with table values in cm (bust, waist, hip, shoulder, back length): 82/64/88/38/39, 88/70/94/39.5/40, 94/76/100/41/41, 102/84/108/43/42, 110/92/116/45/43, 118/100/124/47/44. `GradingRule` stores deltas and `scale_x` (bust ratio) / `scale_y` (back-length ratio). `grade_pattern` scales about each piece's outline bounds centre and transforms all piece-owned entities; `grade_nest` lays copies along X with `@{size}` ids and `[SIZE]` names and remaps every reference. Graded patterns validate and save as schema `1`.
- **Darts and pleats:** full dart edits are `add_dart`, `update_dart`, `set_dart_intake`, `rotate_dart`, `transfer_dart`, `move_dart`, `resize_dart`, `remove_dart`. `Pleat` gains `spacing_mm` (0..=500; 0 uses `width_mm`) and `fold_direction` (-1, 0, 1; +1/-1 knife side, box folds both sides); edits are `add_pleat`, `set_pleat`, `move_pleat`, `resize_pleat`, `set_pleat_spacing`, `set_pleat_fold`, `remove_pleat`. Default spacing 0 and fold 1 keep v1.8 mesh output unchanged.
- **Pattern export:** SVG and ASCII DXF exports include outlines, seams, internal lines, full darts, and pleats plus embedded JSON metadata; `import_pattern_str` restores exported files exactly (serde fields, `Pattern` schema `1`).
- **Motion clips:** `MotionClip { name, source_format, source_joint_count, source_frame_count, fps, duration_s, joint_names, times_s, tracks }` where tracks hold local quaternion rotations and optional translations. `MotionRetime { speed, start_s, duration_s, sample_fps }`; retime resamples at `sample_fps`; blend uses quaternion slerp with normalized name matching; `retarget_motion_to_rig` adds a `RigClip` to `RigData.clips`. BVH supports standard hierarchy and all six channel types; FBX supports ASCII 7.x animation curves on Lcl Rotation/Translation with Euler XYZ; binary FBX is rejected.

## 23. v2.0.0 additions: offline generation, target-edge retopo, UV overlap, and fabric textures

- **Workflow (`generate.rs`):** `GenerateOptions { flow, target_edge_mm (default Some(25.0)), uv_method, texture }`; `generate_from_prompt`, `generate_from_spec`, `generate_from_sketch`, `generate_from_draft`; `GeneratedDesign { draft, spec, trace, flow, retopo, texture, uv_overlap, steps, total_ms }`. `WorkflowStep { id, label, status, summary, metrics }` and `WorkflowMetric { label, value }`. Step ids are `input`, `pattern`, `sew`, `simulate`, `retopo`, `uv`, `texture`, `export`; the first seven are `done` and `export` is `ready` because files are written by the caller. The generator is offline, deterministic, rule-based, and procedural (no neural model, cloud call, API key, or runtime model download). Sketch tracing reads up to two closed contours from a clean SVG/PNG sheet as `front` and `back` pieces with sewing; a single contour mirrors the back (`SketchTrace.front_back_sheet`, `piece_count`, serde defaults).
- **Target-edge retopo (`retopo.rs`):** `retopologize_with_edge_length(result, target_edge_mm, uv_method)`, `retopo_obj_string_with_edge_length`, `write_retopo_obj_with_edge_length`; `RetopoMesh` adds `target_edge_mm` and `mean_edge_mm`. Seam-preserving uniform remesh feeds the existing linear Catmull-Clark quad step; output is quad-only on tested scenes, deterministic, with UVs and normals. The target is a goal and mean edge can fall below it; no-target behavior is unchanged.
- **UV overlap check (`uv.rs`):** `uv_overlap_report(result, layout) -> UvOverlapReport { overlap_free, overlapping_pairs, overlapping_islands, checked_islands }` runs a real island-pair triangle separating-axis test. Seam-aware and shelf layouts are tested overlap-free on panel/T-shirt, and a shifted island is detected.
- **Fabric textures (`texture.rs`, `export.rs`, `gltf.rs`):** `FabricPattern { Plain, Stripes, Checks, DenimTwill }`, `FabricPaint { pattern, base_color, accent_color, stripe_width, stripe_spacing, size }` (defaults plain, `[86,112,148]`, `[232,226,212]`, 0.30, 0.60, 1024), `BakedTexture { width, height, pattern, base_color, accent_color, pixels, png_rgb, covered_fraction }`, `bake_fabric_texture`, `bake_fabric_texture_with_layout`, `write_texture_png`, `fabric_paint_mtl`, `textured_retopo_obj_string`, `write_textured_retopo_obj`. Textured OBJ via `export_obj_with_texture`/`write_obj_with_texture` (`.mtl` `map_Kd`, `<stem>_texture.png`), ASCII FBX via `export_fbx_with_texture` (references `muslin_fabric_texture.png`), glTF/GLB via `export_gltf_string_with_texture`, `export_glb_bytes_with_texture`, `write_gltf_with_texture`, `write_glb_with_texture` (embedded PNG image bufferView + `baseColorTexture` + `TEXCOORD_0`). Older non-textured exports are unchanged.
- **Surfaces:** CLI `generate` and `generate-sketch` write 14 files and `report.json`; MCP adds `generate_garment`, `generate_from_sketch`, `retopologize_mesh`, `unwrap_uv`, `bake_fabric_texture`, `export_textured_mesh` (64 tools total); editor `--mode ai` adds AI Studio with eight real step previews, a background generation worker live, a wgpu cyan quad-edge retopo overlay, and an 11-file export action. Pattern schema and result schema remain `1`.
- **Measured on `k11fifbu5e` (release 2.0.0):** default prompt workflow 5,399.2 ms wall median (3 runs), lean prompt workflow 787.5 ms (10 runs), lean sketch workflow 110.8 ms (10 runs), default sketch workflow 688.2 ms (3 runs); fixed scenes in `docs/benchmarks/v2.0.0.json`; 246 workspace tests pass. No solver change and no speedup claim. Limits: procedural generator and clean two-contour sketch only; target edge is a goal; automatic UVs without a manual editor; procedural atlas paint; ASCII FBX only; hardware GPU and live window not retested.

## 24. v2.1.0 additions: manual UV seams and packing, field-aligned edge loops, notches and seam allowance

### 24.1 Manual UV edit document
`Pattern.uv_edit: Option<UvEditDocument>` (serde default) stores hand-marked seam edges as vertex index pairs on the simulated source mesh, island edits, and bounded undo/redo snapshots. `UvEditDocument::apply` returns the source-mesh `UvLayout` (with `corner_uvs` when vertices are split) and an overlap report. Islands can be moved (`dx`, `dy` UV units), rotated (degrees), scaled (factor), or repacked; overlap is recomputed after every action. `pick_uv_edge` resolves a UV-space point to a source edge through triangle corner UVs. CLI `uv-edit`; MCP `uv_mark_seam`, `uv_unmark_seam`, `uv_move_island`, `uv_rotate_island`, `uv_scale_island`, `uv_repack`, `uv_undo`, `uv_redo`, `uv_list_islands`, `uv_overlap`.

### 24.2 Field-aligned edge-loop retopology
`RetopoMode::{TargetEdge, FieldAligned}`. Field mode builds a curvature direction field over the source surface, traces and relaxes edge loops (`field_relax_iterations`, default 2), and projects vertices back onto the source surface. `RetopoMesh` carries `quad_coverage` (quad ratio), `loop_count`, `boundary_edges`, `surface_distance_mean_mm`, `surface_distance_max_mm`, and `field_alignment_deg` (reported only for field mode). Target-edge mode keeps its previous behavior. CLI `retopologize --mode field-aligned|target-edge` and `generate --retopo-mode`; MCP `retopologize_mesh` accepts `mode` and `relax_iterations`.

### 24.3 Pattern markings
`Pattern.notches: Vec<NotchMark>` (`id`, `piece`, `segment`, `t` in [0,1] by arc length, `kind` single/double/v, `depth_mm`, optional `label`) and `Pattern.seam_allowances: Vec<SeamAllowance>` (`piece`, optional `segment`, `mm`; piece-level with per-edge overrides, `0` removes). 2D pattern draws the offset as a dashed outline and notches as slits, dots, and labels. Simulation uses the seam-allowance-offset cut outline and matches notches as seam constraints. Pattern SVG/DXF export emits `muslin-seam-allowance` and `muslin-notch` geometry plus metadata, and `import_pattern_str` restores those notches and allowance rules (plus grain lines, outlines, darts, pleats and sewing) from both embedded metadata and plain exported entities; `PatternImportReport.ignored_metadata` names every dropped field. CLI `add-notch`, `set-notch`, `remove-notch`, `list-notches`, `set-seam-allowance`, `list-seam-allowances`; MCP `add_notch`, `set_notch`, `remove_notch`, `list_notches`, `set_seam_allowance`, `list_seam_allowances`.

### 24.4 Editor
AI Studio adds retopo mode and Field relax controls, *Manual UV seams & packing* (island list, Move/Rotate/Scale rows, Repack, Undo/Redo, overlap badge, seam click hint), *Notches & seam allowance* (piece allowance, edge allowance, notch fields, notch list), preview seam picking, and demos `generate-uv-edit`, `generate-retopo`, `pattern-markings`. All panels use Primer light/dark tokens and existing Octicon SVGs.
