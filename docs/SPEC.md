# Muslin v0.2.0 specification

Status: **implemented desktop release**, 2026-12-17. Sections 1-10 describe the v0.1.0 foundation and remain accurate for the core, CLI, and MCP contracts unless amended below. Section 11 describes the v0.2.0 additions: desktop app, renderer, avatar, T-shirt template, pattern editing, and extended CLI/MCP tools. Where the code and this document disagree, the code is wrong for the release and the docs must be fixed.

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
InternalLine { id, name, kind: guide|dart|grainline, path: BezierPath }

SewingRelation { id, name, a: {piece, seam}, b: {piece, seam}, reverse_b: bool }
PinGroup { id, piece, target }
  target = seam { seam: String } | point { at: Vec2 }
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

Internal lines are validated as paths but are not cut, sewn, or simulated in v0.1.0.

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
- UI tokens follow Meridian v1.1 (see [BRAND.md](BRAND.md)); icons are Lucide SVGs parsed and stroked in code; Inter and JetBrains Mono are bundled under the SIL OFL.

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
