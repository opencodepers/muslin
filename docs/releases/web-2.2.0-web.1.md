# Muslin Web 2.2.0-web.1

**Muslin Web: seam allowance, sewing, pleat add/remove, dart edits, blank piece
and the UV seam/packing editor** at <https://opencodepers.github.io/muslin/>
(tag `web-v2.2.0-web.1`).

### Added

- **`muslin-core` 2.2.0:** `edit::add_blank_piece(pattern, id, name, outline,
  layer)` builds a plain piece from a closed polygon of straight outline
  segments (`edge_1`..`edge_n`) and validates it through `Pattern::validate`.
  It rejects empty ids, fewer than three points, non-finite points, duplicate
  ids and invalid outlines (for example self-intersections). Unit test
  `blank_piece_is_added_from_a_polygon_and_validated` covers the round trip.
- **`muslin-web` ABI** (`tm_edit`): `rotate_dart`, `move_dart`,
  `transfer_dart`, `set_seam_allowance` (piece default or per-edge `segment`),
  `sew_seams`, `remove_sewing`, `add_pleat`, `remove_pleat` and
  `add_blank_piece`, each wrapping the existing `muslin_core::edit` /
  `markings` function. New `tm_uv` exposes
  `muslin_core::uv_edit::UvEditDocument`: `new`, `restore`, `pick`,
  `mark`/`unmark`/`toggle_edge`, `move`/`rotate`/`scale` island, `repack`,
  `undo`, `redo`; it returns UVs, corner UVs, triangles, island boxes, manual
  seam UV edges, distortion stats and the overlap report. Local release wasm:
  1,681,224 bytes, SHA-256
  `a316fa0380ccf0c921aae96cb6f353d0a2d29a0d6062e06e3502a2e2867eaada`.
- **Editor UI:** piece default and per-edge seam allowance, sewing relation add
  and remove, pleat add and remove (knife/box), dart rotate/move/transfer, and a
  blank rectangle piece (id, name, width, height). Every accepted edit is
  core-validated and adds one undo step (8 kept).
- **UV editor:** after a simulation, **Build UV layout** shows the seam-aware
  atlas on a canvas; click near a triangle edge to mark or unmark a manual UV
  seam, choose an island to move/rotate/scale, repack, and undo/redo. The edit
  is stored in `Pattern::uv_edit`, grows the 2D piece label with its seam
  allowance, and saves in `.muslin`. The saved UV edit restores after a reload
  and a new simulation. OBJ/glTF/GLB exports still use the core's automatic UV
  layout and do not use this edit (stated in the app and README).
- **Checks:** 79/79, adding every control above plus a `.muslin` round trip
  with seam allowance rules, a blank piece and the UV edit document, then a
  worker drape of the opened file. New screenshots:
  `desktop-editor-structure-1440.png`, `desktop-editor-uv-1440.png`,
  `desktop-editor-uv-restored-1440.png`.

### Measured in the check run

- Editor: pleat width 140 → 144 mm; dart intake 24.0 → 18.5 mm; dart rotate
  20° moves the mouth 78.77 mm around a fixed apex; dart move (10, -5) mm;
  dart transfer (15, -10) mm keeps intake and length; pleat `pleat-7` knife
  20 × 10 mm added and removed; sewing relation `seam_1` added and removed;
  seam allowance 12 mm on `shirt_front` and 8 mm on `shirt_front/hem`; blank
  piece `pocket` 4 segments, 120 × 160 mm.
- `.muslin` with seam allowance and blank piece: 30,989 bytes, reload + open
  restores the rules and piece, then 20 worker steps drape 6 pieces /
  719 particles.
- UV editor on that 719-vertex / 1,191-triangle mesh: 6 islands, 221 seam-cut
  edges, stretch error max 3.095, overlap-free; one canvas click marks 1 manual
  seam; move + rotate + scale keep 1 transform and 4 undo steps; repack clears
  transforms; undo/redo restore them. Saved `.muslin`: 32,472 bytes with
  `uv_edit` (1 manual seam, 1 transform, 4 undo snapshots); after reload, open
  and a 20-step run, **Restore saved UV edit** gives 6 islands, 1 manual seam,
  1 transform, stretch max 3.095, overlap-free.
- Worker (unchanged code): T-shirt graded M → L, 40 steps, 529 particles /
  873 triangles: main thread 32.5 ms / 0 animation frames vs Web Worker
  20.0 ms / 6 frames, identical result. The worker adds a few milliseconds of
  overhead at this size and keeps the page live; it is not a solver speedup.

### Limits

- OBJ/glTF/GLB exporters do not consume `Pattern::uv_edit`; they compute the
  core's automatic UV layout.
- The UV editor needs a simulation result on the current mesh; pattern edits
  drop a stale UV edit rather than keep it.
- Undo history (pattern and UV) and the last result are in memory; `.muslin`
  saves the pattern and its `uv_edit` document.
- No wasm threads; still headless Chromium with software GL only, no hardware
  GPU, Firefox, Safari, iOS or physical phone test.

Release date: 2026-12-26. Tag: `web-v2.2.0-web.1`.
Live: <https://opencodepers.github.io/muslin/>

Local release wasm is 1,681,224 bytes; the live Pages build is 1,680,712 bytes, SHA-256 `851d26a7fc1cb5ffe2c998e56babc8e7102b304b91bde73950cef200e6042c9e` (the two builds use different wasm-opt/path settings, so the bytes differ slightly).
