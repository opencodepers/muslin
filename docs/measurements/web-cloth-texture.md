# Browser 3D cloth texture mapping

Measured 2026-12-30 on `feat/web-cloth-texture` (base main `0a87676`), headless Chromium 161 (SwiftShader WebGL 2), 1440 x 900, viewport 1034 x 563 px for the 3D canvas. Screenshot: [web-cloth-texture.png](web-cloth-texture.png).

## What changed

- The 3D cloth shader has an `a_uv` attribute and samples a `sampler2D` texture.
- `buildClothView` builds per-vertex UVs from the simulation's `patternPositions` in mm divided by 160, so the texture repeats every 160 mm across the pattern plane. Both the normal drape and the avatar mapping preview use the same UVs.
- `ensureFabricTexture` uploads the current core-baked `solid_fabric_texture` PNG (`fabricPreviewPng`, 256 px) once per fabric/pattern change. It computes the texture's mean luminance on a 2D canvas and passes it as `u_tex_mean`; the fragment shader maps `detail = clamp(1 + (luma - mean) * 4.5, 0.55, 1.6)` and multiplies the cloth colour by it. This keeps the warm cloth palette while making the weave visible for light (cotton) and dark (denim) presets.
- `refreshFabricPreview` drops late image loads with a token (`fabricPreviewToken` / `fabricPreviewImgToken`), so a stale preview cannot be uploaded under a newer fabric or pattern.
- The texture preview note in the Pattern panel now says the 3D cloth samples the same texture through pattern-position UVs at a 160 mm repeat.

## Measured browser check (`web/scripts/check-web.mjs`, 250/250 pass)

- Before: 249 checks. After: 250 checks.
- New check: "browser 3D cloth maps the core-baked fabric texture onto the cloth through pattern-position UVs".
- Status at denim + `denim_twill`: `mapped true`, `source muslin_core::solid_fabric_texture`, `size 256`, `fabric denim`, `pattern denim_twill`, `uvMapped true`, UV range u -1.875..1.875, v 0..3.125 (160 mm repeat).
- Rendered 3D pixels at 1034 x 563: denim_twill hash 1830532530, mean 59.01; denim/plain hash 225027789, mean 59.03. Different hashes mean the paint pattern changes the cloth pixels. The same cloth still passes the existing warm-fabric checks (`warm fabric 4006` of 20074 samples on the opening drape).
- Screenshot `docs/measurements/web-cloth-texture.png` shows denim + `denim_twill` on the cloth with the core-baked texture card beside it; the texture card and cloth show the same twill pattern.

## Not tested / limits

- Trim and buttonhole materials still use their flat preset base colour; trim texture, sheen and roughness stay desktop-only.
- Animation clips, rigs and body motion stay desktop-only.
- Hardware GPU, Firefox WebGL (did not start in the earlier headless test), Safari and iOS Safari remain untested in this round.
