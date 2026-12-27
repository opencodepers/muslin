# Muslin Web 2.7.0-web.6

**2D multi-select, rotation handles, move and delete in one edit; seam allowance
proven in the 3D drape and glTF/GLB export.**

Web tag: `web-v2.7.0-web.6`. Desktop workspace version stays `2.4.0` (no desktop
UI change in this release; the shared `muslin-core` gained the selection edit
functions used by the web build).

## What changed

- **Core (`crates/muslin-core/src/edit.rs`):** new `SelectionItem`,
  `SelectionTransform`, `transform_selection` (rotate/or move a set of points,
  pieces, darts, trims and buttonholes around a pivot or by an offset as one
  validated edit) and `delete_selection` (remove a set of items as one
  validated edit, skipping points and darts on pieces that are also deleted,
  and refusing a point whose segment a seam line uses without changing
  anything). `remove_point` now keeps a closed outline's start in sync when
  the first segment is removed. Exported from `muslin_core::edit`.
- **Wasm (`crates/muslin-web/src/lib.rs`):** `tm_edit` accepts
  `transform_selection` and `delete_selection` with a `selection` array of
  `{type: "point"|"piece"|"dart"|"trim"|"buttonhole", ...}`.
- **Web 2D view (`web/src/app.js`):** shift+click toggles points, darts, trims,
  buttonholes and the piece under the pointer; a selection shows a centre
  handle (drag to move) and a rotation knob 44 CSS px above the centre (drag
  to rotate around the selection bounding-box centre). `Delete`/`Backspace`
  and the panel buttons delete, rotate 90° or clear the selection. Every
  action is one core edit and one undo step; selection is pruned when items
  disappear and survives undo/redo.
- **Web seam allowance in 3D/export:** no geometry change was needed —
  `muslin_core` already builds the cloth mesh from the offset panel outline
  (`mesh.rs` → `offset_piece_outline`). Proven now by a Rust test and a
  browser check that export the cloth and compare the vertex counts/bytes.
- **Tests:** `crates/muslin-core/tests/v25_selection.rs` (3 tests) and
  `crates/muslin-core/tests/v25_seam_allowance_export.rs` (1 test: 15 mm
  allowance on a panel, particles 99 → 103, triangles 160 → 164, pattern width
  300 → 330 mm, glTF vertices 99 → 103, GLB 8,472 → 8,712 bytes). Workspace
  tests 271 → 275.

## Measured numbers (local release build, this machine)

- Local wasm: **1,766,579 bytes**, SHA-256
  `112cfd8290542ed086f9b88f532aa37bf72041d6f0ac8f21da09bfa85ca88e9f`
  (2.7.0-web.5 local build was 1,745,014 bytes; +21,565 bytes for the selection
  edit functions and `tm_edit` ops).
- **Live Pages wasm for this release: 1,766,003 bytes**, SHA-256
  `2a950e49310645393681c15521016b5038c5e6dc574effe1dd127b8917a898bc`
  (CI toolchain build, separate figure from the local build), verified at
  commit `3c8b9d1`, tag `web-v2.7.0-web.6`; later main pushes rebuild Pages
  with the same wasm and `build.json` shows the current commit.
- Browser check `node web/scripts/check-web.mjs`: 156 → 173 checks, all
  passing in headless Chromium with SwiftShader at 1440 and 390 px, dark and
  light, plus WebGL 1.

### Browser check evidence (new sections)

- **2D multi-select** (`# 2D multi-select, rotation handles, move, delete and
  undo`): shift+click selects trim `neck-piping`, buttonhole
  `placket-hole-2`, point `pocket:edge_1:to` and piece `skirt_front` without
  an edit; Delete removes all 4 in one edit (`undo 2 → 3`); undo restores
  trims, buttonholes, pieces and the 4 pocket segments in one step; shift+click
  selects trim, buttonhole and dart; rotation knob drag −40° rotates all three
  about the selection centre in one undo step; centre handle drag moves them by
  the measured (83.46, −52.16) mm in one undo step; undo reverses the move and
  redo re-applies it; a single selected piece (`pocket`) rotates 45° about its
  own centre and undo restores it; a dart rotates 90° with the Rotate 90° button
  and undo restores its apex; after saving `.muslin`, reloading the page,
  opening the file and moving one point, undo restores the loaded point with
  `origin: file`; 0 console errors.
- **Seam allowance in 3D and export:** panel baseline glTF vertices per piece
  [196, 196], GLB [196, 196], glTF 19,554 bytes, GLB 15,152 bytes; after a
  15 mm allowance on both panels: particles 196 → 212, triangles 312 → 340,
  glTF vertices [212, 212], glTF 21,043 bytes, GLB 16,276 bytes, 3D view
  re-rendered; 0 console errors.

## Limits (plain)

- Multi-select covers points, pieces, darts, trims and buttonholes. Pins,
  tacks, seam allowances and pleats are not selectable.
- Rotation is around the selection's bounding-box centre only (or 90° steps
  with the panel button); there is no arbitrary pivot pick.
- A trim's offset after a rotation must stay in the core's [−200, 200] mm
  range; a rotation that would push it out is refused with a clear error and
  nothing changes.
- Deleting an outline point whose segment is used by a seam line is refused
  by the core (existing rule) while nothing changes.
- No drag handles in the 3D view (item 2 not started).
- Desktop app unchanged this release: no desktop half of items 1, 2, 4 or 5.
- `opencodepers-ui` v0.1.0 (commit `7e8cac6fc7a433adb739ce981c0d655e93c001e4`)
  exists and is pinned-read, but it requires egui 0.38; Muslin's desktop app is
  on eframe/egui 0.31.1 and wgpu 24, so it is not adopted here. Full migration
  is required (see `docs/CHANGELOG.md`).
- Not tested: hardware GPU, Firefox, Safari, iOS, physical phone.

Desktop and web are reported separately: desktop version `2.4.0` (unchanged;
`cargo test --workspace` 275 passed, clippy and fmt clean), web version
`2.7.0-web.6` (local wasm 1,766,579 bytes; check 173/173).

## Live verification (2026-12-27, headless Chromium + SwiftShader)

- Live page <https://opencodepers.github.io/muslin/> read back at 1440 and
  390 px: header and `build.json` show **2.7.0-web.6** / commit **3c8b9d1**
  (core 2.4.0); Pages wasm **1,766,003 bytes**, SHA-256
  `2a950e49…a898bc`. Default panel run 60 steps, 196 particles, 312 triangles
  (43 ms at 1440, 40 ms at 390).
- Layout: document scrollWidth 1440 = innerWidth 1440 at desktop; 390 = 390 at
  the phone width; no sideways scroll; 0 console errors at both widths.
- Live Status dialog has the new multi-select/move/rotate/Delete text, the new
  limits (no 3D drag handles, bbox-centre rotation, selection covers points,
  pieces, darts, trims, buttonholes only) and the seam-allowance-in-export
  note; the old "Multi-select editing … not in browser" gap text is gone.
- Live multi-select smoke on the ensemble: shift+click selects the added blank
  piece, dragging the rotation knob 45° gives piece start (970.8, −390.0) →
  (931.8, −324.1) mm in one edit (undo 1 → 2), undo restores (970.8, −390.0)
  mm with undo back to 1; 0 console errors.
