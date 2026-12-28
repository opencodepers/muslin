# Muslin Web 2.7.0-web.12

Release date: 2026-12-28. Core: 2.7.0. Desktop: 2.7.0.

## What changed

- **Validation in the UI:** every core validator error is shown with the same wording as desktop, the offending piece/segment is highlighted in the 2D view and selected on click, and the status bar shows `N validation error(s)`. `.muslin` files load leniently so invalid documents are shown instead of rejected.
- **Seam mapping preview:** `tm_seam_preview` shows both seam lengths, the difference in millimetres and percent, warns past 15% before the relation is added, and requires choosing the absorbing side (`ease`: A, B, or even gathering). The choice is stored on `SewingRelation.ease` and shown in the relation list. The solver still maps equal fractions.
- **Collision overlay:** toggle in the Views panel, off by default. Draws core contact pairs (`collision_overlay_vec3`) coloured shallow/deep, with count, deepest depth, build time and final-frame index. The web worker returns the final frame only.
- **Fabric swatches and texture preview:** 20 fabric presets and swatch colours come from `muslin_core::FabricKind::ALL` / `info()` / `material()`; the preview PNG is baked by `muslin_core::solid_fabric_texture` with paint pattern plain/stripes/checks/denim_twill. The 3D view still paints only a fabric base colour, not a mapped texture.
- **Avatar options and import:** S/M/L sizes and A-pose/T-pose/arms-down/sitting poses come from the core enums; OBJ, glTF and GLB avatar files parse through the core importer and feed body collision on the next run. The browser does not draw the avatar mesh in 3D and has no animation clip playback.
- **Desktop UI fixes carried to web:** fixed-height inspector header from the generated density token with only the list scrolling; inspector search field; status-bar validation count. Desktop 2D measurement callouts and old `app.rs` tokens are desktop-only fixes.

## Not in the browser (and why)

- Avatar mesh drawing and animation clips: the browser renderer draws cloth, trims and the parametric mannequin only; imported avatar data is used for collision, not drawn.
- Texture mapping on the 3D cloth: the 3D shader has no texture sampler; the texture preview is 2D and export baking uses the core.
- Timeline playback / per-frame collision overlay: the web worker returns the final simulated result, not a frame list.
- Share run links do not yet carry body size, body pose or an imported avatar; they carry only steps, fabric, spacing, substeps, iterations, wind, avatar flag and self-collision.

## Evidence

- `web/checks/report.json`: Chromium (Playwright headless, SwiftShader software WebGL) full browser check, including the new roadmap UI checks (swatches, preview, avatar options/import, seam preview, collision toggle/readout, validation count).
- `web/checks/report.json` passed 240/240 checks after the final web CSS/scene fixes.
- `web/checks/firefox-report.json`: headless Firefox 162 run of `web/scripts/check-firefox.mjs`, 9/9 checks passed (app load + core simulation, 20 swatches + core-baked preview, 3 sizes + 4 poses, validation count, fabric/pattern change, seam preview + absorber picker, collision overlay toggle/readout, OBJ avatar import, no console/page errors). WebGL did not start in that headless environment (`webgl.ok: false`), so the 3D WebGL view was not exercised in Firefox.
- Not tested: hardware GPU, Safari, iOS Safari, physical phones.

## Build

- Version: `2.7.0-web.12`, core `2.7.0`.
- Local release wasm: 2,162,072 bytes, SHA-256 `3077b6a7a391673043e20e4a9882a5e240ab9f73163ac37faddeeaf79bd4b036`.
- Live Pages build is rebuilt by `.github/workflows/pages.yml` from the merge commit; its `build.json` records the deployed commit and wasm size/hash. The live values are reported in the final hand-off after deployment.
