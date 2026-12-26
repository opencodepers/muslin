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
