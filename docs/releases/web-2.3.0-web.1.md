# Muslin Web 2.3.0-web.1

Release date: 2026-12-26. Tag: `web-v2.3.0-web.1`.
Live: <https://opencodepers.github.io/muslin/>

Built on `muslin-core` 2.3.0. Local release wasm: 1,711,815 bytes (1,672 KB),
SHA-256 `dee65ae4149977e23ccab21ff965b385563d3ab9fe3f2dd84802d9193d8d3854`.
The previous live build (2.2.0-web.1) was 1,680,712 bytes; this build's live
size is recorded in `web/README.md` after deploy.

## Added

- **Manual UV edit carried into exports.** `ObjOptions::uv_edit` and
  `GltfOptions::uv_edit` take the saved `Pattern::uv_edit` document. When set,
  OBJ, glTF and GLB use the edited layout: manual seam cuts (per-corner UVs,
  vertices split at cut seams with `decimate::expand_layout_vertices`), island
  moves/rotates/scales, undo state and distortion as produced by
  `UvEditDocument::exported_layout`. The textured export paths (OBJ+MTL,
  glTF/GLB with baked texture, FBX) use the same layout in core. OBJ writes
  `# uv source: manual UV edit (Pattern::uv_edit)`. The page's export buttons
  automatically use `Pattern::uv_edit` when it is present and matches the
  simulated mesh.
- **Core API:** `edit::add_pin` and `edit::remove_pin` (add/remove a
  `PinGroup` with validation and a unit test), `UvEditDocument::exported_layout`,
  `decimate::expand_layout_vertices`.
- **`muslin-web` ABI** (`tm_edit`): `add_trim`, `remove_trim`, `fasten_button`,
  `set_zipper_open`, `add_buttonhole`, `remove_buttonhole`, `add_pin`,
  `remove_pin`, `add_tack`, `remove_tack`, wrapping existing
  `muslin_core::edit` functions (plus the new pin functions).
- **Editor UI:** trims (button, zipper, piping on a seam line or internal
  line, with spacing, size, offset, start), remove trim, fasten/unfasten a
  button through a buttonhole, set zipper open fraction; buttonholes (position,
  angle, length) add/remove; pin groups (seam or point, optional release step)
  add/remove; tacks (current piece centre to a point on another piece, optional
  release step) add/remove. Each accepted edit is validated by the core and
  adds one undo step (8 kept).
- **Check:** 98/98 checks. New checks cover every trim, buttonhole, pin and
  tack control; saving a `.muslin` with trims, buttonhole, fastening state, pin
  and tack, reloading the page, opening it and draping it; and OBJ, glTF and
  GLB exports carrying the manual UV edit. New screenshot
  `desktop-editor-attachments-1440.png`.

## Limits

- A manual UV edit is bound to the simulated mesh: pattern edits drop it, and
  in core it cannot be combined with decimation or remesh (exports reject that
  combination with a clear error). The manual UV edit needs a current
  simulation on the same mesh.
- `export_obj_frame_string` (OBJ animation frames) still uses the automatic UV
  layout. The browser build has no animation export controls.
- The 2D Pattern view and 3D Drape view do not draw trim or buttonhole
  geometry; trims, buttonholes, pins and tacks are editable data and are used
  by the solver (pins, tacks, fastening) and by OBJ/glTF/GLB trim geometry.
- Existing trim parameters cannot be edited after creation (remove and add
  again); release steps of existing pins and tacks cannot be changed from the
  page (set on add). Pattern and UV undo history and results stay in memory.
- No wasm threads; no avatar import, animation, library UI, MCP server or CLI.

## Measured in the check run (headless Chromium, SwiftShader)

- Local release wasm 1,711,815 bytes (1,672 KB), SHA-256
  `dee65ae4149977e23ccab21ff965b385563d3ab9fe3f2dd84802d9193d8d3854`; live
  Pages build 1,711,303 bytes, SHA-256
  `5ec11ce9a2b8be7ff8996675ebe24a609e8ddb3cb55772a91a54f1460c731b63`.
- Editor: buttonhole `buttonhole-1` on shirt_front at (-255, 189) mm, 18 mm;
  button trim `trim-1` on shirt_front/hem, 18 mm, fastened through
  `buttonhole-1`, then unfastened keeping the link; zipper trim `trim-2`,
  open fraction 0.5 at spacing 20 mm; piping trim `trim-3` on internal line
  `waist_dart_1` added and removed; pin `pin-1` on shirt_front/hem seam with
  release step 5; point pin `pin-2` at (-10, 20) mm added and removed; tack
  `tack-1` shirt_front → shirt_back at (15, -10) mm with release step 6.
- `.muslin` with trims, buttonhole, fastening state, pin and tack:
  32,420 bytes (6 pieces); after a page reload and open the trims, buttonhole,
  unfastened button, zipper open 0.5, pin (release 5) and tack (release 6)
  survive and the pattern drapes in 20 steps. UV `.muslin`: 33,903 bytes with
  1 manual seam, 1 transform and 4 undo snapshots.
- UV editor: 6 islands, 221 seam-cut edges, 1 manual seam, 1 island transform,
  stretch max 1.917, overlap-free; restored after reload, open and a 20-step
  run.
- Manual UV exports on the restored 719-vertex / 1,191-triangle mesh: OBJ
  3,573 cloth face-corner UVs match the UV document and carries the manual
  source comment; glTF 224,452 bytes with 3,573 triangle-corner UVs matching;
  GLB 171,832 bytes with 3,573 triangle-corner UVs matching. Core test
  `crates/muslin-core/tests/v23_uv_export.rs` proves all three differ from the
  automatic layout and that decimation/remesh plus a manual edit is rejected.
- Worker (unchanged code): T-shirt graded M → L, 40 steps, 529 particles /
  873 triangles: main thread 16.1 ms with 0 animation frames; Web Worker
  20.0 ms with 7 animation frames; identical result.
