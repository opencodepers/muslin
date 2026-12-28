# Muslin work log

Short notes from the Freebuff Muslin chats. Newest first.

## 2026-12-27 - round 7 (3D item handles, multi-select, line tacks, UV+density, FBX/textured)

- Core (edit.rs, pattern.rs, mesh.rs, validation.rs, decimate.rs, export.rs, gltf.rs, grading/patch/pipeline/pattern_export): SelectionItem::{Pin,Tack,Pleat,SeamAllowance}, selection_item_anchor, TackTarget::Edge, tack_target_polyline, set_tack_edge_target, decimate::process_manual_layout; manual UV now works with decimation/remesh in OBJ/FBX/glTF/GLB and OBJ frames; CLI/MCP/batch wiring. Core tests 295 -> 300 (v27_core.rs 5 tests; v23_uv_export refusal test replaced).
- Desktop (app.rs, selection.rs): 3D item handles, shift/band multi-select for pins, tacks, pleats and seam allowances, Add/Edit tack modal target kinds, Export dialog mesh density + UV distortion report, FBX/textured formats + fabric paint picker; 5 new tests, cargo test -p muslin-app 29 passed.
- Web (crates/muslin-web/src/lib.rs, web/src/app.js, app.css, wasm.js, check-web.mjs): the same five items, tm_import_mesh, 34 new checks; 228/228 pass. Local wasm 1,987,161 bytes SHA-256 fbbff4d1...f05ac9; workspace 300 -> 305 tests.
- Limits: handles move in the pattern plane only; seam pins/allowances have no 2D position; textured exports bake cloth paint only; mesh density applies to the cloth mesh only.

## 2026-12-27 - desktop 2D multi-select and rotation

- Desktop first this time: `crates/muslin-app/src/app.rs` + new
  `crates/muslin-app/src/selection.rs`. Shift+click selects points, darts,
  trims, buttonholes and pieces; centre handle moves; rotation knob 44 px above
  the centre rotates around the selection box centre; Delete/Backspace deletes
  all; one `transform_selection`/`delete_selection` edit and one undo step per
  action; undo/redo prune the selection; `.muslin` reload then move + undo
  tested.
- 3 new tests in `muslin-app` (2 app tests + 1 selection helper test).
- Not done: 3D drag handles (item 2), so desktop undo does not cover them;
  egui 0.38 / wgpu 30 migration (item 4) and opencodepers-ui adoption
  (item 5) not started. Web build/wasm unchanged (still 2.7.0-web.6).

## 2026-12-27 - core selection + web 2.7.0-web.6

- `crates/muslin-core/src/edit.rs`: `SelectionItem`, `SelectionTransform`,
  `transform_selection`, `delete_selection` (one validated edit each);
  `remove_point` start sync fix. `crates/muslin-web`: `tm_edit` ops
  `transform_selection`/`delete_selection`.
- `web/src/app.js`: shift+click multi-select (points, pieces, darts, trims,
  buttonholes), centre handle move, rotation knob 44 px above centre (rotate
  around bbox centre), Delete/Backspace + panel buttons, prune on apply,
  status/limits/About text updated. `web/scripts/check-web.mjs`: new section
  for multi-select/move/delete/undo/reload and new section for seam allowance
  in 3D + glTF/GLB.
- Seam allowance in 3D/export already in `mesh.rs`/`offset_piece_outline`;
  proven by `v25_seam_allowance_export.rs` and the browser check.
- `opencodepers-ui` v0.1.0 exists (commit 7e8cac6); needs egui 0.38 while
  Muslin desktop is on eframe/egui 0.31.1 + wgpu 24 -> not adopted; migration
  needed first. `docs/next-batch.md` items not started.
- Local wasm 1,745,014 -> 1,766,579 bytes (+21,565). Workspace tests 271 -> 275.
- Not done: 3D drag handles, desktop halves of multi-select/rotation/undo,
  opencodepers-ui adoption.
- Merged PR #5 (3c8b9d1), tag web-v2.7.0-web.6. Live verify at 1440 and 390:
  build 2.7.0-web.6 / 3c8b9d1, live wasm 1,766,003 bytes SHA-256 2a950e49…a898bc
  (local 1,766,579 / 112cfd82…), scroll 1440/1440 and 390/390, dialog/limits
  text new, live select+rotate 45°+undo ok, 0 console errors.

## 2026-12-26 - web 2.7.0-web.5

- Picked the next open browser editing gap: trims painted in their chosen
  fabric material colour in the 2D and 3D views.
- `crates/muslin-web/src/lib.rs`: `tm_attachments` trim records carry
  `material` and `color` (linear RGB, `FabricKind::material().base_color`);
  `tm_simulate` trim records carry `color` next to `material`. Core unchanged.
- `web/src/app.js`: 2D fills use the sRGB form of the preset colour
  (`linearToSrgb`); 3D overlays upload the linear colour through the existing
  cloth shader; old per-kind colours remain only as a fallback when a record
  has no colour. Buttonholes stay red; thread/teeth accent kept. Status dialog,
  limits line and Pattern panel note updated with the flat-colour limits and
  the pale/close presets. `.muslin` save/reload unchanged.
- Rust test `crates/muslin-core/tests/v24_trim_material.rs`: 20 presets in
  range and distinct; glTF and GLB trim bodies bound to their preset material
  with the preset `baseColorFactor`.
- Local wasm 1,744,053 -> 1,745,014 bytes (+961), SHA-256 18d5e13b...c63666b.
- Browser check 152/152 -> 156/156: 3D preset colours, 2D sRGB rgb and canvas
  pixels (leather 65, denim 441, nylon 855 within 24; old kind colours 0),
  glTF and GLB `baseColorFactor` and trim body material binding. Workspace
  tests 269 -> 271.
- Shipped: PR #3 merged `e1b320a`, tag `web-v2.7.0-web.5`, branch deleted,
  only main on the remote. Live Pages 2.7.0-web.5 at `e1b320a`: wasm 1,744,438
  bytes (+961 on the CI toolchain, as predicted), SHA-256
  4346b24ff9c51feea714cb17d2e902da4d30fe09408b0dcf544b76acf1193a95. Live
  check at 1440 and 390 px: header `2.7.0-web.5 · e1b320a`, dialog and limits
  text updated, 2D trims denim (121, 147, 175) / leather (132, 111, 97) / silk
  (221, 149, 162), pixels within 24 desktop 705/100/244, phone 461/6/166, old
  kind colours 0, 3D bodies denim/leather/silk with linear preset colours,
  buttonholes red, no sideways scroll, 0 console errors.
- Next candidate: dragging trim and buttonhole handles in the 3D view, or
  rotation handles / multi-select drag in 2D. `opencodepers-ui` still 404.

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

### 2.7.0-web.4 shipped and live-verified

- PR #1 (branch web/draggable-trim-buttonhole-handles) checks: Format and
  clippy, Linux/macOS/Windows tests, Web app (WASM core + browser check) all
  success. Merged as a19db71; remote and local branch deleted; tag
  web-v2.7.0-web.4 pushed on a19db71.
- Live Pages: 2.7.0-web.4 at a19db71, wasm 1,743,477 bytes, SHA-256
  e7c1d337...ede2a6 (unchanged). Live check at 1440 and 390 px: WebGL 2,
  60/196/312, 8 handles (3 trims, 5 buttonholes), scroll 1440/1440 and
  390/390, zero console errors; live drags: placket-hole-1 (-200, 55) ->
  (-137.4, 17.4) mm for 30, 18 px (expected 62.6, -37.56 mm), angle/length
  kept, one edit; front-buttons start 0 -> 0, offset 0 -> -54.3 mm for 26,
  12 px, spacing/size kept, one edit.
- Live values recorded in docs via a docs-only PR (docs/CHANGELOG.md,
  docs/releases/web-2.7.0-web.4.md, docs/ROADMAP.md, WORKLOG.md) so Pages did
  not rebuild.

## 2026-12-27 - 3D cloth drag handle (desktop + web 2.7.0-web.7), desktop first

- Desktop `muslin-app`: 3D drag ring at `SimulationResult.pieces[].particle_range`
  mean, projected with `muslin_render::project_to_viewport`; drag solved via
  camera Jacobian (world X/Z, 0.01 m probes) to a pattern mm translation, one
  `transform_selection` piece edit, one undo step; undo/redo/replace clear the
  drag. New test `desktop_3d_drag_moves_selected_piece_and_undo_restores_particles_exactly`
  (tolerances: move 0.05 mm, particle-mean move > 0.04 m, undo particle restore
  0.0 m exact; reload case included). Workspace tests 279.
- Web: `tm_simulate` returns `pieceRegions`; `#drag3d-handle` ring in 3D view;
  drag sends one `transform_selection` piece edit. check-web 179/179 (+6).
- Not done: item 4 wgpu 30 step (not started), egui 0.38, opencodepers-ui.

## 2026-12-27 - item 4: desktop eframe/egui 0.38.1 + wgpu 30.0.2 (muslin-app and muslin-render)

- muslin-render wgpu 24 -> 30: API fixes as listed in CHANGELOG; line pipeline DepthBiasState::default(); 5 tests pass (lavapipe).
- muslin-app eframe/egui/egui-wgpu 0.31.1 -> 0.38.1, wgpu -> 30: App::ui, egui::Panel, content_rect, style_of/set_style_of, run_ui, Renderer::new options, textures_delta lists, ColorImage::new, Id::unique/Ui::scope_id.
- New desktop test seam_allowance_edits_are_one_undo_step_each. Workspace 280 passed. fmt, clippy -D warnings clean.
- Next: item 5 opencodepers-ui at f01f0e1 (v0.2.0) + web saved-.muslin 3D drag test.

## Item 5: opencodepers-ui v0.2.0 (pinned f01f0e1) + web saved-.muslin 3D drag test

- Added pinned `opencodepers-ui` git dependency (rev `f01f0e1047a3a6d803ffadadde6b02ff4daf5216`, v0.2.0) to `muslin-app`.
- `primer::apply` installs the kit theme (`MUSLIN`, `Mode::Light/Dark`, `Density::Compact`), maps kit tokens via `from_kit`, and takes control sizes from kit metrics (interact height 26 px, button pad x 9 px, gap 5 px, icon 14 px). Added `fg_on_danger`; danger text darkened 14% (light) / lightened 45% (dark) to meet AA on canvas, surface and control fills.
- Audit test `ui_kit_wcag_audit_before_and_after`: before 3 pairs below AA (dark danger text on control 4.44, dark white on primary hover 4.08, active 3.61); after 0 of 42 below AA; controls ≥ 24 px. Measured tables in `docs/CHANGELOG.md`. Workspace tests 281 pass, clippy/fmt clean.
- `web/scripts/check-web.mjs`: 3D section now saves .muslin after a 3D drag, reloads it (start −250.00 mm survives), re-runs, drags +30 mm after reload and undoes to loaded start. Local check-web 180/180.

## Round 6 (2026-12-27): 3D rotation, kittest snapshots, mesh state, piece ops, high-res measurement

- Branch `feat/round6-rotation-kittest-drape-export-ops` from main `fec0747`.
- Item 1: 3D rotation knob on the selected piece (desktop `app.rs`, web `app.js` + `app.css`), one `transform_selection` edit, one undo step, stale flagged; desktop test asks 40 deg and measures within 0.01 deg with exact undo; web check tolerance 0.1 deg and bit-identical particle restore after undo.
- Item 2: `egui_kittest 0.38.1` dev-dep; four wgpu-rendered 1440x900 light snapshots (`crates/muslin-app/tests/snapshots/desktop-{pattern-list,2d-view,3d-view,properties-panel}.png`), `kittest.toml` tolerance; `primer::apply` style cache moved from process-global to context temp data; `prepare_window_snapshot` test hook in app.rs.
- Item 3: `MeshState::{Draped,Flat}` for OBJ/glTF/GLB (`# mesh state:` header, `asset.extras.meshState`), CLI `--mesh-state`, batch `mesh_state=`, MCP `export_mesh`, app export selector, web export selector; flat Z=0, seam allowance included, frames cleared.
- Item 4: `tshirt_avatar_60` 25 mm vs 18 mm, 60 steps on `1ufca7ihya`: 1,410 -> 2,637 particles, 2,518 -> 4,861 triangles, 114.2 -> 215.6 ms wall median, 1.903 -> 3.594 ms/step, peak RSS 15.1 MiB both; browser frame rate not measured and 60 fps not claimed for 18 mm. Docs: `docs/benchmarks/v2.8.0-drape-resolution.{md,json}`, `docs/PERFORMANCE.md`.
- Item 5: core `edit::{mirror_piece,duplicate_piece,grade_set}`, CLI/MCP/batch commands, desktop Duplicate/Mirror/Grade all six sizes, web `#btn-mirror-piece` / updated duplicate / `#btn-grade-set`; one undo step each.
- Core tests `v26_piece_ops` (3), `v26_mesh_state` (2); CLI `v26_cli` (2); app tests 3 + 4 window snapshots; workspace tests 281 -> 295 passed; fmt/clippy clean.
- Local wasm 1,767,597 -> 1,795,590 bytes (+27,993), SHA `ed80b988…a11420`; web check 180 -> 194 (see final run log).
- Not done: hardware GPU, macOS/Windows snapshot runs, physical-display desktop interaction, browser frame-rate measurement.

## 2026-12-28 - Spectrum 2 redesign (desktop 2.5.0, web 2.7.0-web.10)

- Branch `feat/spectrum2-design-rebuild` from main `642f624`; foundation commit `2885b20` (pinned `@adobe/spectrum-tokens` 15.9.1, generator, generated CSS 6,167 custom properties / Rust token module 275,055 bytes, S2 fonts, before screenshots).
- Desktop: `primer.rs` deleted, `opencodepers-ui` removed, `spectrum.rs` S2 skin and widgets, mockup layout, `--ui-demo spectrum-gallery`, snapshots regenerated; workspace version 2.4.0 -> 2.5.0; fmt clean, clippy -D warnings clean, `cargo test -p muslin-app` 29 passed.
- Web: `index.html` / `app.css` / `app.js` rebuilt with S2 components and mockup shell; `check-spectrum.mjs` (passes) and CI step; runtime S2 scan in `check-web.mjs`; fixes: 2D title overlap, texture preview, unchecked checkbox tick, section title wrap at 390, limits summary one line, 3D handles hidden without result.
- Check updates for the new layout: orbit drag starts at 80 % / 22 % of the canvas; trim probe samples four points inside the first triangle; multi-select test clears the selection before the dart pick. Local check-web **232/232** pass.
- Docs: `docs/SPECTRUM2.md`, `docs/DESIGN_AUDIT.md`, `docs/spectrum2-gallery.html`, gallery images, `docs/releases/web-2.7.0-web.10.md`, README(CHANGELOG/ROADMAP/web README) updated; wasm release 1,987,161 bytes SHA-256 `40b3fece…47ee3e`.
- Honest limits: web slider fill static; no floating tooltip; no modal focus trap; old showcase images keep the Primer look.
- Merged PR #18 (merge commit `17fd6d3`), tag `web-v2.7.0-web.10`, branch deleted. Live Pages `build.json`: version 2.7.0-web.10, core 2.5.0, commit 17fd6d3, wasm 1,986,585 bytes SHA-256 `21dc7802…2cb04a5`. Main CI green after one Ubuntu rerun (first run: SIGSEGV in parallel headless wgpu tests on the runner; rerun passed, macOS/Windows passed first time).
