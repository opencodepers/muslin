# Muslin Web 2.4.0-web.1

**Muslin Web: edit existing trims, buttonholes, pins and tacks, draw trims and
buttonholes in the 2D and 3D views, and carry manual UV edits into OBJ
animation frames** at <https://opencodepers.github.io/muslin/>
(tag `web-v2.4.0-web.1`). Built on `muslin-core` 2.4.0.

## Added

- **`muslin-core` 2.4.0:** `edit::set_pin(pattern, pin)` replaces an existing
  pin group's piece, target and release step; `edit::set_buttonhole(pattern,
  buttonhole)` replaces an existing buttonhole's piece, centre, angle, length
  and name. `add_trim`/`set_trim` now validate spacing, size, offset, start,
  open fraction, the buttonhole link, the piece and the seam or internal line
  through the core's own `trim_edge_polyline`; `add_buttonhole`/
  `set_buttonhole` validate the piece, finite centre and angle and a length in
  (0, 500] mm. Unit test `trim_buttonhole_pin_and_tack_can_be_edited_and_removed`.
- **OBJ animation frames carry the manual UV layout:**
  `export::export_obj_frame_with_options(result, frame_index, options)` applies
  `Pattern::uv_edit` with the same per-corner seam cuts and island transforms
  as the final pose, using each frame's own positions and normals. The default
  `export_obj_frame_string` stays on the automatic layout. A manual UV edit
  combined with decimation or remesh is refused with the same clear error as
  the final-pose export. Core test
  `manual_uv_edit_is_carried_into_obj_animation_frames` in
  `crates/muslin-core/tests/v23_uv_export.rs`.
- **`muslin-web` ABI:** `tm_edit` adds `set_trim`, `set_buttonhole`, `set_pin`
  and `set_tack` (each partial: only the supplied fields change). New
  `tm_attachments` returns 2D pattern-space geometry for every trim and
  buttonhole built with `build_trim_mesh` and `build_buttonhole_mesh`.
  `tm_simulate` now includes the evaluated trim and buttonhole meshes at the
  final pose (positions from the core's bindings, body and thread triangles).
- **Editor UI:** edit an existing trim (name, kind, seam or internal line
  attachment, spacing, size, offset, start, zipper open), buttonhole (name,
  piece, centre, angle, length), pin group (target seam or point, seam line,
  point, release step) and tack (from piece/point, target piece/point, release
  step), and remove each. Every accepted edit is core-validated and adds one
  undo step (8 kept).
- **2D pattern view:** trims (button yellow, zipper cyan, piping magenta) and
  buttonholes (red) are drawn from the core's 2D trim meshes
  (`tm_attachments`), with thread/zipper geometry on top.
- **3D drape view:** simulated trim and buttonhole meshes from the result
  (cloth-bound vertices at the final pose, body and thread triangles) are
  drawn over the cloth in the same WebGL scene with distinct colours.
- **Page text:** the limits line, UV panel note and Status dialog say the
  manual UV edit applies to OBJ (final pose and animation frames), glTF and
  GLB, and that manual UV with decimation or remesh is refused by the core.
- **Browser check:** 105/105 checks (up from 98). New: edit trim, buttonhole,
  pin and tack; remove a buttonhole; the saved `.muslin` keeps the edited
  values (32,456 bytes), reloads, opens and drapes in 20 steps; 3D overlay draw
  of 5 trim and 6 buttonhole meshes; 2D draw of 5 trims and 6 buttonholes with
  canvas pixel probes. New screenshots
  `desktop-editor-attachments-drape-1440.png` and
  `desktop-editor-attachments-2d-1440.png`.

## Sizes

- Local release wasm: **1,743,710 bytes** (1,703 KB), SHA-256
  `73e1a7c876900a7c15b10e0682af2c173405ca534c46a97f3d936812feac1e9a`.
- Live Pages build: recorded after deploy in `web/README.md` (the previous
  live build, 2.3.0-web.1, was 1,711,303 bytes).

## Measured in the check run (headless Chromium, SwiftShader software GL)

- Worker (unchanged code): T-shirt graded M → L, 40 steps, 529 particles /
  873 triangles: main thread 17.7 ms with 0 animation frames; Web Worker
  21.3 ms with 6 animation frames; identical result.
- Edits: trim `trim-1` name "Front button edited", spacing 42 mm, size 16 mm,
  offset 1.5 mm, start 4 mm (link `buttonhole-1`, unfastened); buttonhole
  `buttonhole-1` at (31, 12) mm, 22 mm, 25°; pin `pin-1` point target
  (12, -8) mm, release 9; tack `tack-1` from (8, 6) mm to `shirt_back`
  (25, -12) mm, release 11; one added buttonhole removed again.
- `.muslin` with the edited items: 32,456 bytes; after a page reload and open
  the edited trim, buttonhole, pin and tack survive and the pattern drapes in
  20 steps (719 particles, 6 pieces, 89 ms).
- 3D trim/buttonhole draw: 5 trim meshes and 6 buttonhole meshes (4,544
  triangles across 15 GL draws); an overlay-only draw into the cleared 3D
  canvas covers 927 pixels (722 bright).
- 2D draw: 5 trims (120 / 416 / 320 / 1,456 / 84 triangles) and 6 buttonholes
  (48 triangles each); the sampled pixel at each attachment centroid is opaque
  and the zipper samples read cyan (54, 187, 236) and (55, 198, 251).
- OBJ frame test on a 4-step panel with 3 captured frames: frame 0 and the
  last frame carry `# uv source: manual UV edit (Pattern::uv_edit)`, their
  face-corner UVs match the UV document and differ from the automatic layout,
  frame 0 uses the frame's own positions (not the final pose), the default
  frame export stays automatic, and decimation/remesh with a manual edit is
  refused.

The page prints the wall time and ms per step its own core run took for the
viewer's machine; no general frame-rate claim is made.

## Limits

- Editing an existing tack stores a point target on the same piece; a line
  target is replaced with the point shown in the editor.
- The trim editor does not change the fabric material or the buttonhole link
  (use Fasten / Unfasten for the link); trim and buttonhole placement is drawn
  from the core's meshes, not separately editable handles.
- Manual UV layout still cannot be combined with decimation or remesh (core
  error); the browser export panel has no decimation or remesh controls.
- `.muslin` keeps the pattern only; undo history and the last simulation result
  are in memory.
- Not tested on a hardware GPU, Firefox, Safari, iOS or a physical phone.
