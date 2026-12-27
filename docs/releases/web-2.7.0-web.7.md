# Muslin Web 2.7.0-web.7

**3D cloth drag handle: drag the selected piece on the cloth as one edit and
one undo step.**

Web tag: `web-v2.7.0-web.7`. Workspace version stays `2.4.0` (no desktop
version bump; desktop gained the same 3D drag handle in the same turn).

## What changed

- **Wasm (`crates/muslin-web/src/lib.rs`):** `tm_simulate` JSON adds
  `pieceRegions` with each result piece region's `id` and `particles`
  `[start, end)` range.
- **Web 3D view (`web/src/app.js`, `web/src/app.css`):** a ring handle sits on
  the selected piece's cloth at its particle mean, projected through the same
  camera matrices as the mesh. Dragging the ring (within 14 CSS px) moves the
  piece instead of orbiting. The screen drag is solved through the camera
  Jacobian at world X and Z to a pattern-space translation in millimetres and
  sent as one `transform_selection` edit, so undo is one step (8-step web undo
  stack). A short drag (below 3 CSS px) is ignored.
- **Check:** 6 new assertions in `web/scripts/check-web.mjs`; total 179/179 pass.

## Numbers

- Local wasm: 1,767,597 bytes, SHA-256
  `49e790f68894d0a417689d04cddc2ae5a17a8ae80f3b616328af6729a515a7bc`.
- Live Pages build (CI toolchain, verified at commit `5f06e51`): **1,767,021 bytes**,
  SHA-256 `209daaa5c747ce0e9290bf6b99714b360a594a1e84c2926342209360ab70e395`
  (a separate figure from the local build).
- Check run: 179/179 in headless Chromium with software GL.
- Drag measured: +50.00 mm pattern X; cloth particle mean X +0.0352 m after
  re-simulation; undo restored particle positions bit for bit.
- Not tested: hardware GPU, Firefox, Safari, iOS, a physical phone, touch input.
