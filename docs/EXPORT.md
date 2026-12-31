# Export and import

This page documents what Muslin v2.0.0 writes and reads, how the seam-aware UV layout, target-edge
retopology, UV overlap check, and baked fabric-paint textures work, what was checked in a
third-party tool, and the limits. All formats are offline, deterministic, and written by
dependency-free Rust code in `muslin-core`. Older non-textured export APIs remain unchanged;
the v2.0.0 textured variants and `muslin generate` outputs are described in
[v2.0.0 textured exports, target-edge retopo, UV overlap, and fabric paint](#v200-textured-exports-target-edge-retopo-uv-overlap-and-fabric-paint).

## Format matrix

| Format | Export | Import | Units / axes | UVs | Normals | Groups / pieces | Materials | Animation |
| --- | --- | --- | --- | --- | --- | --- | --- | --- |
| Wavefront OBJ (triangle) | yes (`--obj`, `export_mesh format=obj`) | yes (`import-mesh`, `import_mesh`) | metres, Y up | seam-aware or shelf (`--uv-mode`) | smooth area-weighted | `g` per piece | `usemtl` fabric names + sidecar `<stem>.mtl` (`mtllib`) with `map_Kd`/`map_Pr` PNG maps | no |
| Retopology OBJ (all quads, 0 leftover triangles) | yes (`--obj-retopo`, `--retopo-quads N`); v2 target edge via `--retopo-edge`/`retopologize_with_edge_length` | yes (triangulated on import) | metres, Y up | seam-aware or shelf | smooth area-weighted | `g` per piece | legacy no `usemtl`; textured retopo variant has `usemtl` + `.mtl` + baked PNG | no |
| Textured OBJ/MTL/PNG (v2.0.0) | yes (`generate`, `export_obj_with_texture`, `write_obj_with_texture`, MCP `export_textured_mesh format=obj`) | OBJ geometry yes; `.mtl` not parsed | metres, Y up | seam-aware or shelf | smooth area-weighted | `g` per piece | `.mtl` with `Kd` and `map_Kd <stem>_texture.png`; baked fabric-paint PNG | no |
| Textured retopo OBJ/MTL/PNG (v2.0.0) | yes (`generate`, `write_textured_retopo_obj`, `export_textured_mesh format=retopo`) | OBJ geometry yes (triangulated on import) | metres, Y up | seam-aware or shelf | smooth quad normals | `g` per piece | `.mtl` with `map_Kd <stem>_texture.png`; baked PNG | no |
| ASCII FBX 7.4 | yes (`--fbx`, `export_mesh format=fbx`); v2 textured via `export_fbx_with_texture`/`export_textured_mesh format=fbx` | yes (Muslin ASCII subset) | metres, Y up; `UnitScaleFactor = 100` | per-polygon-vertex, `IndexToDirect` | per-polygon-vertex, `Direct` | one `Geometry` + `Model` per piece | Lambert `DiffuseColor` factors; textured variant adds a `Texture` block referencing `muslin_fabric_texture.png` | no |
| glTF 2.0 `.gltf` | yes (`--gltf`); v2 textured via `export_gltf_string_with_texture`/`write_gltf_with_texture` | no | metres, Y up (glTF convention) | seam-aware or shelf | smooth | one primitive per piece | PBR factors + `KHR_materials_sheen`; textured variant embeds PNG image bufferView + material `baseColorTexture` + sampler | morph targets + STEP weights when frames exist and mesh is not decimated/remeshed |
| Binary glTF `.glb` | yes (`--glb`); v2 textured via `export_glb_bytes_with_texture`/`write_glb_with_texture` | no | same as glTF | same as glTF | smooth | same as glTF | same as glTF; textured variant embeds the baked PNG | same as glTF |
| OBJ per frame | yes (`--obj-frames`, `--obj-frames-dir`) | yes | metres, Y up | seam-aware | smooth | `g` per piece | `usemtl` names | one file per frame |
| JSON animation cache | yes (`--animation-cache`) | no | metres, Y up | no | no | piece ranges | no | positions per frame |
| Mesh JSON (`muslin-mesh` v1) | yes (`import-mesh --output x.json`) | yes (`import-mesh x.json`) | metres, Y up | yes | yes | groups + per-triangle group | PBR factors | no |

`import-mesh` / MCP `import_mesh` accept `.obj`, `.fbx` (ASCII), and `.json` (`muslin-mesh` v1),
print a validated summary, and can rewrite the mesh as mesh JSON, OBJ, or ASCII FBX. OBJ import
accepts `v`, `vt`, `vn`, `f` (triangles and convex polygons, fan-triangulated), `g`/`o` groups,
and `usemtl` names. It does not read `.mtl` files: imported material names get neutral default
factors.

## All-quad retopology

`muslin-core::retopo` converts the simulated cloth triangles into an all-quad mesh with UVs and
smooth normals:

- **Default (no budget):** each source triangle becomes three quads using one linear
  Catmull-Clark step (the three original corners plus one midpoint per edge and one face point
  per triangle). The output has `3 * source_triangles` quads, `triangles` is always empty, and
  the OBJ header reports `# quad only: true` and `# leftover triangles: 0`. Source vertices and
  their UVs are reused; edge and face point UVs are averaged from the selected UV layout.
- **Budget (`--retopo-quads N`, MCP `retopo_quads`, editor export modal Quad budget):** when the
  default count exceeds `N`, the source mesh is first reduced with seam-preserving QEM
  decimation to `floor(N / 3)` triangles, then converted to quads. `N` must be at least 4. The
  budget is a target, not a hard cap: seam-pinned boundaries can stop decimation above it, so
  always read the reported quad count (`RetopoMesh::quad_count()`, MCP `detail.quads`, and the
  OBJ `# quads:` header).
- **Normals and UVs:** smooth area-weighted normals on the quad mesh; UVs come from the
  seam-aware layout by default (or shelf with `--uv-mode shelf`). UV islands stay as they were on
  the source surface. Seams and piece boundaries stay open.
- **Limits:** the remesher is linear and not field-aligned. It does not create edge loops,
  curvature-aligned quad flow, or a hard guaranteed face count. There is no interactive
  retopology brush or manual UV editor.

### Measured all-quad retopology (T-shirt on avatar)

Scene: T-shirt on the avatar, 20 steps, 60 mm spacing, 1 substep, 6 iterations, 292 vertices, 451 triangles. Measured 2026-12-20 in the release profile on Freebuff cloud VM host `67qoucsytw` (same machine as [PERFORMANCE.md](PERFORMANCE.md)); export is CPU-only, no GPU is used. Each command ran three times; wall time is `date +%s%N` around the whole process, including process startup and OBJ writing.

| Run | Quads | Vertices | Leftover triangles | Mean UV stretch | Mean UV area error | Wall median (runs) |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| Default (`--obj-retopo`) | 1,353 (3 x 451) | 1,482 | 0 | 0.140836 | 0.137139 | 5 ms (4, 5, 6 ms) |
| `--obj-retopo --retopo-quads 600` | 600 | 712 | 0 | 0.140836 | 0.137139 | 26 ms (25, 26, 26 ms) |

The default output is exactly `3 * source_triangles` quads; the budget run hit the 600-quad target (seam constraints did not stop it on this scene). UV statistics are for the source seam-aware layout and are the same in both headers. No speedup claim is made against v1.2.0 retopo, which wrote a different mesh.


## Seam-aware UV unwrap

`muslin-core::uv` builds UV islands from the simulated mesh:

1. Cut edges are seam edges from `result.seam_lines`, piece boundaries, and mesh boundaries.
   Connected triangle components after cutting are the islands.
2. Each island is flattened with an LSCM-style least-squares conformal map (normal equations
   solved by Jacobi-preconditioned conjugate gradient, pinned at the farthest boundary vertex
   pair), initialised from the pattern-space layout.
3. The conformal result is kept only when both mean stretch error and mean area error are no
   worse than the pattern-space projection; otherwise the island falls back to the pattern
   projection. A final planar projection is the guaranteed fallback if an island cannot be
   flattened.
4. Each island is uniformly rescaled so UV area equals 3D area (uniform texel density), then
   packed into one square atlas with 90-degree rotation allowed and padding of 3% of the square
   root of total area. The packer is deterministic.

Distortion is measured per non-degenerate triangle from the 2x2 Jacobian between the triangle's
3D plane and UV space, with singular values `s1 >= s2`:

- stretch error: `|ln(s1 / s2)|` (zero for a conformal map);
- area error: `|ln(s1 * s2 / g)|`, where `g = sqrt(total UV area / total 3D area)`.

The legacy shelf-packed atlas (`--uv-mode shelf`) remains available. The default is
`--uv-mode seam-aware`. `--mesh-report PATH` writes JSON with `uv_shelf` (before), `uv`
(selected), and `mesh` (before/after processing) statistics. MCP `export_mesh` returns the same
diagnostics in `detail`.

### Measured UV comparison (T-shirt on avatar, 648 vertices, 1,092 triangles)

Command: `muslin simulate tshirt.muslin --avatar --steps 40 --spacing 38 --frames 8 --fabric denim --piece-fabric sleeve_right=knit_jersey --piece-fabric sleeve_left=knit_jersey --save-result tshirt.sim.json`, then `muslin export tshirt.sim.json --mesh-report uv-report.json --obj tshirt.obj`.

| Metric | Shelf (before) | Seam-aware (after) |
| --- | ---: | ---: |
| Islands | 4 | 4 |
| Seam edges cut | 0 | 132 |
| Boundary edges cut | 0 | 196 |
| Fallback islands | 4 | 0 |
| Atlas coverage | 0.683 | 0.434 |
| Atlas padding (UV units) | 0.0248 | 0.0198 |
| Mean stretch error | 0.3084 | **0.1464** |
| Max stretch error | 3.6432 | 4.2336 |
| Mean area error | 0.2831 | **0.1609** |
| Max area error | 3.7859 | **2.5612** |
| Texel scale (UV per metre) | 0.9231 | 0.5689 |

The seam-aware layout has lower mean stretch and mean/max area error on this scene. Max stretch
is higher on one island, so the claim is "mean distortion is not worse on the test scenes", not
"every triangle is better". The unit tests check that seam-aware mean stretch and mean area error
are never worse than shelf on the test scenes (T-shirt, drape, panel) and that the layout is
deterministic and valid.

## Decimation and uniform remesh

`muslin-core::decimate` provides optional mesh processing shared by OBJ, retopo, FBX, glTF, and
GLB exports:

- **QEM edge-collapse decimation** (`--decimate N`): plane quadrics, collapse point chosen along
  the edge to minimise the combined quadric, link condition and normal-flip checks. Seam vertices
  cannot collapse, so seam edges are preserved exactly. Boundary vertices can collapse only along
  boundary edges, so the boundary stays a boundary but its edge count can decrease. UVs are
  interpolated linearly with the collapse parameter.
- **Uniform remesh** (`--remesh uniform` with `--remesh-edge-mm L` or `--decimate N`): splits
  edges longer than 1.35L, collapses edges shorter than 0.70L, and keeps seam vertices fixed.
  The target length is `L` or derived from the triangle target.
- The triangle target is a goal, not a hard guarantee: seam and boundary constraints can stop
  decimation above the requested count. The report always records the actual output count. This
  applies to `--decimate` and to the `--retopo-quads` budget, which is converted to a triangle
  target of `floor(quads / 3)` before subdivision.
- When decimation or remeshing changes topology, glTF/GLB export is static (no morph animation)
  because captured frames no longer map to the output vertices. Use the JSON animation cache or
  per-frame OBJ for motion in that case.

### Measured mesh processing (same T-shirt scene)

| Run | Method | Triangles | Vertices | Mean edge (m) | Surface area (m²) | Mean UV stretch | Mean UV area error | Mean / p95 normal deviation | Seam edges kept |
| --- | --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | --- |
| Source | none | 1,092 | 648 | 0.0425 | 0.7607 | 0.1464 | 0.1609 | 0° / 0° | 132 |
| `--decimate 250` | `qem_decimate` | 250 | 207 | 0.0871 | 0.7347 | 0.2393 | 0.2206 | 26.6° / 114.7° | 132 |
| `--decimate 250 --remesh uniform --remesh-edge-mm 50` | `uniform_remesh` | 359 | 265 | 0.0688 | 0.7127 | 0.2583 | 0.2064 | 22.6° / 108.4° | 132 |

`seam_preserved` is true in both runs (132 seam edges before and after). `boundary_preserved` is
false because boundary edges are simplified along the boundary (196 -> 156 and 196 -> 163); the
boundary is not opened or moved off itself. Normal deviation is measured against the nearest
source surface and is high on this coarse target; use a larger triangle budget for smoother
silhouettes. The decimation run took 0.97 s wall time for all five outputs including the report
on the machine named in [PERFORMANCE.md](PERFORMANCE.md).

## Materials in glTF/GLB

Each piece gets its fabric material from `SimConfig.piece_fabrics` (falling back to
`SimConfig.fabric`). glTF writes one primitive per piece with its own index buffer and material
index, so viewers show the fabric assignment. Materials are artist-facing PBR factors, not
measured BRDFs:

- `pbrMetallicRoughness.baseColorFactor`: fabric base colour (linear RGB + alpha 1);
- `pbrMetallicRoughness.metallicFactor`: `0.0`;
- `pbrMetallicRoughness.roughnessFactor`: fabric roughness;
- `extensions.KHR_materials_sheen`: `sheenColorFactor` and `sheenRoughnessFactor`;
- `extensionsUsed: ["KHR_materials_sheen"]` when materials are included;
- `doubleSided: true`.

No texture images are embedded or generated for glTF/GLB; materials are factors only. Use
`--no-materials` (or MCP `include_materials: false`) to write a single neutral material.

OBJ exports write a sidecar material library named by the OBJ stem (`cloth.obj` -> `cloth.mtl`)
and reference it with `mtllib cloth.mtl`. The `.mtl` has one material per fabric used in the
export, named `fabric_<name>` (matching `usemtl`), with diffuse colour `Kd`, specular `Ks`,
shininess `Ns`, opacity `d`, roughness `Pr`, and texture paths `map_Kd`/`map_Pr`. Beside the OBJ
Muslin writes two 64 x 64 PNG maps per fabric: `<stem>_fabric_<name>_diffuse.png` (the fabric
colour modulated by a procedural weave) and `<stem>_fabric_<name>_roughness.png` (the fabric
roughness modulated by the same weave). The PNG encoder is dependency-free Rust in
`muslin-core::export`; the maps are deterministic procedural approximations, not measured scans.

To open the pair in Blender, use **File > Import > Wavefront (.obj)** and select `<stem>.obj`;
keep the `.mtl` and PNG maps in the same folder so Blender resolves them. In Autodesk Maya use
**File > Import > Wavefront (OBJ)**, select `<stem>.obj`, and keep material import enabled.
Retopo OBJ has no `usemtl` and no `.mtl` sidecar. FBX writes Lambert `DiffuseColor` factors. OBJ
and FBX import do not parse material factors from `.mtl`; imported names get neutral defaults.

## FBX support (ASCII 7.4)

Muslin writes ASCII FBX 7.4 project text (`FBXVersion: 7400`) with:

- `GlobalSettings` with Y up and `UnitScaleFactor = 100` (metres stored in an FBX centimetre
  unit scale);
- one `Geometry` and one `Model` per piece, so each piece is a separate object/group;
- `Vertices`, `PolygonVertexIndex` (triangles with the last index encoded negative),
  `LayerElementNormal` (`ByPolygonVertex`, `Direct`), `LayerElementUV` (`ByPolygonVertex`,
  `IndexToDirect`), and `LayerElementMaterial` (`AllSame`);
- one `Material` per fabric with `DiffuseColor` and `SpecularColor` factors;
- `Connections` linking geometry to model, model to root, and material to model.

Muslin's reader parses this ASCII subset (including `UnitScaleFactor` conversion to metres) and
round-trips positions, normals, UVs, groups, and material names. It is not a general FBX SDK.

Not supported: binary FBX, animation/takes, skinning/skeletons, blend shapes, cameras, lights,
textures/embedded media, constraints, n-gons with holes, and FBX 6.x/7.3 or older. Blender 4.2.9
does not import ASCII FBX at all (see below); use glTF/GLB or OBJ when importing into Blender.

## Third-party load check

Tool: **Blender 4.2.9 LTS** (build `a10f621e649a`, Linux x64 portable build, headless
`blender -b --factory-startup`), run in the same cloud VM. Assets: the T-shirt on avatar scene
above exported as `tshirt.glb`, `tshirt.obj`, and `tshirt.fbx` (648 vertices, 1,092 triangles,
4 pieces, 6 captured frames, denim body + knit jersey sleeves).

| Asset | Loaded? | Observed in Blender |
| --- | --- | --- |
| `tshirt.glb` | yes | 1 mesh object `muslin_cloth`, 648 vertices, 1,092 triangles, `UVMap` UV layer, materials `fabric_denim` and `fabric_knit_jersey`, 7 shape keys (Basis + 6 morph targets), action `cloth_baked_muslin_cloth` frame range 0..8. Principled BSDF sheen inputs were populated: denim sheen weight 1.0, roughness 0.7, tint `[0.35, 0.45, 0.6]`; knit jersey weight 1.0, roughness 0.65, tint `[0.7, 0.64, 0.58]`. |
| `tshirt.obj` | yes | 1 mesh object `muslin_cloth`, 648 vertices, 1,092 triangles, `UVMap` UV layer, materials `fabric_denim` and `fabric_knit_jersey`. No animation (OBJ has none). (This v0.7.0 load check used an OBJ without a `.mtl`; v1.3.0 now writes a sidecar `.mtl` with fabric colours and `map_Kd`/`map_Pr` PNG maps.) |
| `tshirt.fbx` | no | Blender 4.2.9 returns `Error: ASCII FBX files are not supported`. Muslin's own ASCII FBX reader round-trips the file; no binary FBX writer is implemented. |

The GLB and OBJ both loaded with the expected triangle count, UVs, and per-fabric material
assignment. Blender merged the per-piece glTF primitives into one object with two material
slots, which is normal glTF import behaviour. The Blender import render is
`assets/showcase/v07-blender-import.png`; the UV checker render is
`assets/showcase/v07-uv-checker.png`; the wireframe before/after render is
`assets/showcase/v07-wireframe-before-after.png`.

## CLI, batch, and MCP options

CLI `simulate` and `export` accept `--fbx PATH`, `--uv-mode seam-aware|shelf`, `--decimate N`,
`--remesh none|uniform`, `--remesh-edge-mm L`, and `--mesh-report PATH`; `export` also accepts
`--no-materials`. `muslin import-mesh INPUT [--output PATH] [--format json|obj|fbx] [--json]`
imports OBJ, ASCII FBX, or mesh JSON. Batch adds `fbx=`, `uv_mode=`, `decimate=`, `remesh=`,
`remesh_edge_mm=`, `mesh_report=`, `materials=`, `format=fbx`, and `import <in> <out>`.

MCP `export_mesh` adds `format: "fbx"`, `include_materials`, `uv_mode`, `decimate`, `remesh`,
and `remesh_edge_mm`; its `detail` includes `uv_shelf`, `uv`, and `mesh` diagnostics. MCP adds
`import_mesh` (22 tools total).

## v2.0.0 textured exports, target-edge retopo, UV overlap, and fabric paint

### Target-edge quad retopology

`retopologize_with_edge_length(result, target_edge_mm, uv_method)` adds a target output quad edge length (validated 2..=500 mm; `muslin generate --retopo-edge`, MCP `retopologize_mesh` / `generate_garment` target edge, default 25 mm). It runs seam-preserving uniform remesh (`RemeshMode::Uniform` with the remesh length tuned to the requested quad edge) and then the existing linear Catmull-Clark quad conversion; pieces, seams, boundaries, UVs, and normals stay intact. `RetopoMesh` gains `target_edge_mm: Option<f64>` and `mean_edge_mm: f64`, and `retopo_obj_string_with_edge_length` / `write_retopo_obj_with_edge_length` write `# target edge (mm):` and `# mean quad edge (mm):` headers. Existing `retopologize_with_options` behavior with no target edge is unchanged.

The target edge is a goal, not a hard guarantee. Seam and boundary vertices cannot collapse freely, so the output mean edge can land below the target:

- T-shirt test (`v20_mesh`): target 25 mm -> 21.268 mm mean, 2,001 quads; target 40 mm -> 28.112 mm mean, 1,044 quads; both deterministic, zero leftover triangles.
- Measured prompt workflow on `k11fifbu5e` (target 25 mm): mean 18.66 mm in the lean run (4,575 quads) and 19.54 mm in the default run (3,942 quads), quad coverage 1.0 with zero leftover triangles.
- UV overlap check: `uv_overlap_report(result, layout)` returns `UvOverlapReport { overlap_free, overlapping_pairs, overlapping_islands, checked_islands }` and tests island pairs triangle-by-triangle with a separating-axis test. Seam-aware and shelf layouts are overlap-free on panel and T-shirt tests; a deliberately shifted island is reported as overlapping. Islands that touch only at a shared boundary are not counted as overlapping. There is no manual UV seam editor.

### Baked fabric-paint textures

`muslin-core::texture` bakes a real square PNG from the UV layout and a deterministic paint recipe:

- `FabricPattern { Plain, Stripes, Checks, DenimTwill }` (`plain`, `stripes`, `checks`, `denim_twill`; aliases such as `stripe`, `check`, `gingham`, `denim`, `twill` are accepted by `FabricPattern::parse`).
- `FabricPaint { pattern, base_color: [u8; 3], accent_color: [u8; 3], stripe_width, stripe_spacing, size }`; defaults are `Plain`, base `[86, 112, 148]` (`#566e94`), accent `[232, 226, 212]` (`#e8e2d4`), stripe width 0.30 UV units, spacing 0.60 UV units, size 1024 px. Size must be 64..=4096 px.
- `bake_fabric_texture(result, layout, paint)` and `bake_fabric_texture_with_layout(result, paint, uv_method)` return `BakedTexture { width, height, pattern, base_color, accent_color, pixels (RGBA), png_rgb, covered_fraction }`. The rasteriser fills only texels covered by UV triangles (plain weave, stripes along U, gingham checks, diagonal denim twill) and leaves uncovered atlas texels neutral. `write_texture_png` writes the encoded bytes.
- `fabric_paint_mtl`, `textured_retopo_obj_string`, and `write_textured_retopo_obj` write a textured quad retopo OBJ, same-stem `.mtl`, and `<stem>_texture.png` (or the shared baked texture) with `vt` UVs, `vn` normals, per-piece groups, `usemtl muslin_fabric_paint`, and `map_Kd`.
- `export_obj_with_texture` / `write_obj_with_texture` write the simulated cloth OBJ with UVs plus `.mtl` (`map_Kd`) and `<stem>_texture.png`; `export_fbx_with_texture` adds a `Texture` block (`RelativeFilename: "muslin_fabric_texture.png"`) to ASCII FBX; `export_gltf_string_with_texture`, `export_glb_bytes_with_texture`, `write_gltf_with_texture`, and `write_glb_with_texture` embed the PNG as an `image` bufferView (`mimeType: image/png`), a `texture` + `sampler`, and the cloth material `baseColorTexture`, with `TEXCOORD_0` already present. Non-textured export functions and `ObjOptions`/`GltfOptions` fields are unchanged.

| Export path | Texture payload | Measured PNG bytes (sample workflows) |
| --- | --- | ---: |
| `model.obj` + `model.mtl` + `model_texture.png` | `map_Kd model_texture.png` | 787,072 (512 px) / 3,147,060 (1024 px) |
| `retopo.obj` + `retopo.mtl` + `retopo_texture.png` | `map_Kd retopo_texture.png` | same baked PNG |
| `model.glb` / `model.gltf` | embedded image bufferView + `baseColorTexture` | same baked PNG |
| `model.fbx` + `muslin_fabric_texture.png` | ASCII FBX texture block references external PNG | same baked PNG |

CLI defaults for `muslin generate` / `generate-sketch` are plain, 1024 px; MCP defaults for `generate_garment`/`generate_from_sketch`/`bake_fabric_texture` are plain, 512 px, with `texture_pattern`, `texture_size`, colour, stripe, `uv_method`, and target-edge overrides. `generate` writes 14 files including the standalone `texture.png` and all textured mesh variants. Limits: textures are procedural atlas paint, not scans or neural images; only UV-covered texels are filled; ASCII FBX remains unsupported by Blender (use OBJ or GLB there); legacy object/`simulate` exports keep the older 64 x 64 procedural diffuse/roughness maps and factor-only glTF/FBX materials.

## Known limits

- Legacy non-textured exports: OBJ writes generated 64 x 64 procedural diffuse/roughness PNG maps, while glTF/GLB and FBX materials are factors only. v2.0.0 adds baked fabric-paint PNG maps (see the v2.0.0 section above) for `generate`, textured export functions, and MCP `export_textured_mesh`; there is still no scan or photographic texture baking.
- No binary FBX or FBX animation; textured v2 FBX references an external PNG in an ASCII texture block, but Blender cannot read the ASCII FBX.
- OBJ import does not read `.mtl`; imported material factors are neutral defaults.
- Decimation is not guaranteed to reach the requested triangle count when seams and boundaries
  constrain collapses; check the report's `output_triangles`.
- Seam-aware UVs reduce mean distortion on the test scenes but max stretch can be higher than
  shelf on one island; shelf remains available with `--uv-mode shelf`.
- glTF/GLB animation is morph-target based and is omitted when decimation/remesh changes the
  topology.

## v1.4.0 imported avatar note

Imported avatars are inputs, not exports. `SimulationResult::avatar_mesh` records the imported OBJ/glTF/GLB mesh that collided with the cloth, and animated runs capture the posed body per frame in `body_positions_m`. Imported triangles must have outward winding because cloth collision uses the pseudo-normal inside/outside test; cloned or mirrored meshes with flipped winding can project cloth to the wrong side. Exported garment files are unchanged by the avatar import.

## v1.5.0 trim export

OBJ and FBX append each simulated trim after the cloth pieces: groups `trim_<id>` carry the trim body (button disc/shank, zipper tape, piping tube) with the trim's fabric material, and `trim_<id>_thread` carries thread bars, zipper teeth, slider, and pull with the shared `trim_thread` material. glTF/GLB add one node and mesh per trim (`trim_<id>`, `trim_<id>_thread`). Trims are exported at the result's final simulated pose (or evaluated from the stored bindings for frame exports). Result JSON keeps the rest-space trim vertices, triangles, thread triangles, and cloth-triangle bindings so they can be re-evaluated on any frame. The `.mtl` sidecar gains `trim_thread` when a trim has accent triangles.

## v1.6.0 rigged and animated glTF/GLB export

When `simulate --rig-animation` (CLI), `run_simulation.rig_animation` (MCP), or the export modal rig checkbox is used, the simulation captures frames and builds a generated 13-joint humanoid rig fitted to the garment bounds. glTF/GLB export (`include_animation` true, identity mesh processing) adds `JOINTS_0` (u16 VEC4) and `WEIGHTS_0` (f32 VEC4) vertex attributes, joint nodes, a skin with inverse bind matrices, and three animations: `cloth_baked` (cloth morph targets), `walk` (arm/leg/forearm rotation plus root bob), and `turn` (root Y rotation). Buttonhole nodes and trim closure geometry are exported with the trims. Rig data is omitted when the mesh is decimated or remeshed. Khronos glTF-Validator 2.0.0-dev.3.10 reports 0 errors and 0 warnings (5 infos, 13 hints) for an ensemble `.glb` and `.gltf`. `muslin export-rig` writes the rig as JSON or exports an animated garment from a saved result. OBJ and FBX still carry cloth, trim, and buttonhole geometry without skinning or rig animation.

## v1.7.0 rigid trims, rig editing, and export check

Rigid trim bodies (buttons, zipper sliders, pulls) and per-tooth zipper geometry export as part of each trim's `trim_<id>` / `trim_<id>_thread` mesh at the result's final pose, so trimmed garments carry the solved body positions and open teeth. Result JSON adds `trims[].bodies[]`, `trims[].teeth[]`, slider/pull travel, and summary counts (`trim_body_count`, `trim_body_collision_count`, `zipper_tooth_count`, `zipper_open_tooth_count`); older result JSON still loads through serde defaults.

After rig edits (`add_joint`, `remove_joint`, `move_joint`, `rename_joint`, `set_parent`, IK solve, or `retarget_clip`), `export-rig` and glTF/GLB export write the edited rig with skin weights and clips kept valid: removed joints remap skin indices, clip tracks, and IK handles, weights are renormalized, and `JOINTS_0` indices stay in `0..n` order. An edited-rig ensemble GLB (64,620 bytes) was checked with **Khronos glTF-Validator 2.0.0-dev.3.10**: **0 errors, 0 warnings**, 4 infos, 9 hints (`animationCount: 4`, `hasSkins: true`, `hasMorphTargets: true`, 972 vertices, 363 triangles). The four animations are `cloth_baked`, `walk`, `turn`, and the retargeted clip. Rig JSON (`export-rig --format json`) stores joints, IK handles, clips, and skin weights so it can be re-opened and edited.

Arbitrary seam relations are pattern data only and do not change the export formats; their stitch constraints affect the simulated cloth positions and trims that are exported. No binary FBX or skin/animation FBX export was added.

## v1.8.0 pattern import and export

`muslin import-pattern` reads SVG and DXF pattern files into the normal `.muslin` pattern format. Imported pieces, closed hole cut lines (`InternalLineKind::Hole`), and grain lines (`InternalLineKind::Grainline`) are preserved in pattern JSON and in re-saved `.muslin` files, and matching piece edges become ordinary seam lines and sewing relations. Holes are archived as closed cut lines on the piece; the cloth mesh does not cut a hole in the surface, and existing OBJ/FBX/glTF/GLB/retopo exports carry the same cloth geometry as before. No new mesh export format or hole cutout export was added in v1.8.0. Sample round-trip files are in `examples/patterns/muslin_sample_tee.svg` and `.dxf`.

## v1.9.0 pattern export and motion import

- `export_pattern_svg(pattern)` and `export_pattern_dxf(pattern)` (plus `write_pattern_file`) write pattern outlines, seam lines, internal lines/holes/grain lines, full darts, and pleats as ordinary vector geometry (SVG paths with `muslin-*` classes; DXF layers `MUSLIN_PIECE`, `MUSLIN_SEAM`, `MUSLIN_INTERNAL`, `MUSLIN_DART`, `MUSLIN_PLEAT`). Both files embed the complete `.muslin` pattern as metadata (SVG `<metadata>` and DXF group-code 999 comments), so `import_pattern_str` restores outlines, curves, internal lines, darts, pleats, grain lines, notches, seam allowance rules, and sewing exactly. External tools see plain vector geometry.
- `import_motion_file(path, name)` reads `.bvh` (HIERARCHY/OFFSET/CHANNELS/MOTION) and ASCII FBX 7.x animation curves (Model + AnimationCurveNode + AnimationCurve + Connections, FBX ticks to seconds, Lcl Rotation/Translation, Euler XYZ). Binary FBX is rejected with a clear error. Samples are in `examples/motion/`.
- `retime_motion_clip` resamples with speed, source start, optional duration, and sample FPS; `blend_motion_clips` interpolates matched joints with quaternion slerp; `retarget_motion_to_rig` maps source names to the generated 13-joint rig (hips/pelvis -> root, spine -> spine, chest/spine1/spine2 -> chest, arm/forearm/thigh/shin by side) and stores a `RigClip` for glTF/GLB rig export and timeline preview.

## v2.1.0 pattern notches and seam allowance

Pattern SVG and DXF export now carry pattern markings in addition to outlines, seams, internal lines, darts, and pleats:

- **Seam allowance:** each piece with a piece-level or per-edge rule gets an offset outline written as a `muslin-seam-allowance` path/polyline (SVG) or polyline (DXF), offset by the millimetre allowance; per-edge overrides shape only their segment range. SVG metadata and DXF group data record the allowance values.
- **Notches:** each `NotchMark` is written as a `muslin-notch` entity at its arc-length position on the outline segment, with slit/dot geometry sized by `depth_mm`, the kind (single, double, V), its id, and optional label, and matching metadata.
- **Simulation:** the sewn garment uses the seam-allowance offset cut outline and matches notches as seam constraints, so exported geometry and simulated pieces agree.
- **Import:** pattern SVG/DXF import now restores outlines, seams, internal lines, darts, pleats, grain lines, `muslin-seam-allowance` rules and `muslin-notch` marks from exported files; `PatternImportReport.ignored_metadata` names every field the parser ignores.

The same data is available as JSON through CLI `list-notches` / `list-seam-allowances` and MCP `list_notches` / `list_seam_allowances`.

## v2.8.0 mesh state option for OBJ, glTF and GLB (2026-12-27)

`ObjOptions.mesh_state` and `GltfOptions.mesh_state` choose which positions the cloth mesh uses:

- **`MeshState::Draped`** (default, unchanged): the final simulated cloth particle positions in metres, Y up.
- **`MeshState::Flat`**: the pattern rest positions in the pattern plane, Z = 0, metres, Y up, taken from
  `SimulationResult.pattern_positions_mm`. Captured frames are cleared, so glTF/GLB with `Flat` have no baked
  animation.

What the file contains (both states): the cloth mesh only - cloth triangles, UVs, normals, per-fabric materials and
cloth-bound trim/buttonhole geometry. Both include the seam-allowance offset outline and the pleat/dart rest offsets
when they are set, because the meshed pattern positions are built from the offset outline. What it does not contain:
the avatar body, floor, sewing thread, trim hardware placed off the cloth, or simulation frames (no frames for
`Flat`; the last pose only for `Draped`).

The OBJ header states the state: `# mesh state: draped (...)` or `# mesh state: flat pattern (...)`. glTF and GLB
record `asset.extras.meshState` = `draped` or `flat`.

CLI: `muslin export result.sim.json --obj out.obj --mesh-state flat|draped` (default `draped`); batch
`export ... mesh_state=flat`; MCP `export_mesh` field `mesh_state`. The desktop Export dialog has a Mesh state selector
for OBJ, glTF and GLB; the web Export panel has the same selector and the page sends `obj:flat`, `gltf:flat`, `glb:flat`
(or `:draped`) to `tm_export`. FBX ignores the field and frame OBJ exports keep the frame positions.
