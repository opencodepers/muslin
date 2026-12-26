# Muslin work log

Short notes from the Freebuff Muslin chats. Newest first.

## 2026-12-26 - web 2.7.0-web.3

- Picked the first open browser pattern-editing gap in `docs/ROADMAP.md`:
  trim fabric material picker and kind-specific trim controls.
- Added a Material picker (20 core fabric presets) to Add trim and Edit
  selected trim; material is stored, saved, reported and used in glTF/GLB trim
  materials. Kind-specific controls: button (buttonhole link, Fasten,
  Unfasten), zipper (open fraction, Set zipper open, starting `openFraction`
  on `add_trim`), piping (common fields only).
- `crates/muslin-web`: `add_trim` reads `openFraction`; `tm_simulate` trim
  records include `material`. Local wasm 1,743,710 -> 1,744,053 bytes.
- Checks: fmt 0, clippy 0 (warnings denied), workspace tests 269 passed / 0
  failed (needs lavapipe software Vulkan for the render-3d test), browser check
  142/142 -> 147/147.
- Shipped: commit `7f8f5fb`, tag `web-v2.7.0-web.3`, live Pages wasm
  1,743,477 bytes. Live page verified at 1440 and 390 px: header
  `2.7.0-web.3 · 7f8f5fb`, WebGL 2, 60 steps / 196 particles / 312 triangles,
  trim material add/edit works, no sideways scroll, no console errors.
- Honest limit kept: 2D and 3D views colour trims by kind, not material.
- Next candidate: separately draggable trim/buttonhole handles in the 2D view,
  or validation reports in the browser.

### Notes for the next turn

- This VM has no root and no system browser libraries. Chromium runs when
  `LD_LIBRARY_PATH` points at extracted Ubuntu 24.04 debs and `FONTCONFIG_FILE`
  points at a config with fonts; that setup was local to the VM, not committed.
- Rust toolchain and cargo home were installed under
  `/workspace/chats/4a67f95109b4735a8cc0c52b/.rust/` (not committed).
- GitHub push uses `GH_TOKEN` from the environment with an inline credential
  helper; never write the token to a file.

## 2026-12-26 - 2.7.0-web.4: draggable trim and buttonhole handles (PR workflow)

- Working rules from 25tonsna: work on a branch, open a PR, merge only when
  checks are green, delete the branch after merge, never leave main red, and do
  not push docs and code as separate surprise pushes to main. This release and
  its docs go in one branch and one PR.
- Roadmap item: separately draggable trim and buttonhole ring handles in the 2D
  pattern view. Web JS/CSS only (`web/src/app.js`, `web/src/app.css`,
  `web/scripts/check-web.mjs`); no Rust or wasm change (local wasm stays
  1,744,053 bytes, SHA-256 a4493ed2...3f08).
- Trim handle = centre of the trim 2D mesh; drag projects the pointer onto the
  attachment edge and sets start (clamped 0..edge length) and offset from the
  edge through one `set_trim`. Buttonhole handle = `at`; drag sets the centre
  through one `set_buttonhole`. Preview mesh follows the pointer rigidly; the
  core recomputes placement on release. One drag = one edit = one undo step.
- Honest limits: trim drag cannot change edge/spacing/size/angle; buttonhole
  angle/length stay numeric; no rotation handles, no multi-select drag, no 3D
  dragging; on curved edges the released handle can sit slightly away from the
  preview; check drags one button trim and one buttonhole.
- Check fix: `sameUvPairs` now compares UV multisets with 1e-5 tolerance; the
  old sorted-list compare mis-paired tied entries at a rounding boundary while
  the OBJ was correct (Counter match: 3,573 corners, 0 missing, 0 extra).
- Browser check: 147/147 -> 152/152 (5 new drag checks). Numbers: 11 handles;
  buttonhole (31, 12) -> (106.1, -38.1) mm for 36, 24 px, error 0.017/0.022 mm;
  trim start 4.0 -> 70.8 mm, offset 1.5 -> -27.7 mm for 32, 14 px, handle moved
  18.66 px; one edit each; undo/redo restore; layout 1440/1440 and 390/390;
  share links unchanged (436/535/1,098/968).
- Design system: `opencodepers-ui` was not available yet (GitHub API 404 for
  opencodepers/opencodepers-ui on 2026-12-26, no v0.1.0 tag). Not adopted this
  turn; adopt from docs/adoption.md as soon as the repo and tag exist.
- Next candidate: trim material shading in the 2D/3D views (colours by kind
  today), or dragging handles in 3D / validation reports in the browser.
