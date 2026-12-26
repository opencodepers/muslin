# Muslin Web 2.7.0-web.5

**Trims painted in their chosen fabric material colour in the 2D and 3D views.**
<https://opencodepers.github.io/muslin/> · tag `web-v2.7.0-web.5` · built on
`muslin-core` 2.4.0 (small `crates/muslin-web` change, wasm rebuilt).

## What changed

- **Core preset colour in the wasm output (`crates/muslin-web/src/lib.rs`):**
  `tm_attachments` trim records now carry `"material"` and `"color"` (linear
  RGB from `FabricKind::material().base_color`); `tm_simulate` trim records
  carry `"color"` next to `"material"`. The core already stored the material
  and already wrote the preset colour as the trim body material in glTF/GLB.
- **2D pattern view (`web/src/app.js`):** trim meshes are filled with the sRGB
  form of the preset base colour (linear to sRGB, as a glTF viewer encodes
  `baseColorFactor`), not the old per-kind colours (yellow button, cyan zipper,
  magenta piping). Buttonholes stay red.
- **3D drape view:** trim bodies are uploaded in the linear preset base colour
  and lit with the same cloth shader as before. Thread/zipper teeth keep the
  dark brown accent; buttonhole frames stay red.
- **Text:** limits line, Pattern panel note, Status dialog, `web/README.md`,
  `README.md` and `docs/ROADMAP.md` state that trims are painted in the chosen
  fabric base colour.
- **Test (`crates/muslin-core/tests/v24_trim_material.rs`):** all 20 presets
  have a base colour in 0..1 and all 20 are distinct; glTF and GLB export
  (JSON chunk) carry each trim preset's `baseColorFactor`, bind `trim_<id>`
  body primitives to `fabric_<material>` and keep `trim_thread`.

## Limits

- Only the flat base colour is drawn. Texture, sheen, roughness and metallic
  are not shown in the web views; the 3D view uses the page's simple cloth
  lighting, not a PBR BRDF. glTF/GLB keep the full PBR factors for viewers.
- No colour is invented. All 20 presets have a base colour in
  `muslin_core::fabric`. Some are close or very light: organza (0.92, 0.88,
  0.92) and tulle (0.90, 0.86, 0.92) differ by about 0.02 per channel; chiffon,
  organza, tulle, linen, canvas, fleece and cotton poplin are pale neutrals
  that can look near-white, mostly in the 3D lit view and the light theme.
- The 2D fill is drawn at alpha 0.94 with dark triangle strokes, so pixels
  differ from the pure preset sRGB value; the check counts pixels within 24.
  The narrow silk piping on the edited test pattern has no counted pixels
  there at that zoom (fill covered by triangle strokes); silk is checked by
  its recorded rgb and the 3D colour.
- Buttonholes have no fabric material in the core; they stay red. Thread and
  zipper teeth keep one accent colour.

## Numbers (same machine, headless Chromium with SwiftShader)

- Local release wasm: **1,745,014 bytes** (1,704 KB), SHA-256
  `18d5e13bd8eb1764b441d6e1ff772f41eb19ca66a8b3b37960b3413cdc63c666b`
  (2.7.0-web.4: 1,744,053 bytes; **+961 bytes**).
- Browser check: **152/152 → 156/156** (4 new checks).
  - 3D: simulated trim materials denim, leather, silk, nylon (and leather,
    nylon on the added trims); body colours equal the preset linear RGB:
    denim (0.19, 0.29, 0.43), leather (0.23, 0.16, 0.12), silk (0.72, 0.30,
    0.36), nylon (0.16, 0.22, 0.28); no trim uses the old kind colour.
  - 2D: attachment rgb = sRGB of the preset: denim (121, 147, 175), leather
    (132, 111, 97), silk (221, 149, 162), nylon (111, 129, 144). Canvas pixels
    within 24: leather 65, denim 441, nylon 855. Old kind colours within 20:
    button yellow 0, zipper cyan 0, piping magenta 0.
  - glTF and GLB: `baseColorFactor` leather [0.23, 0.16, 0.12, 1], nylon
    [0.16, 0.22, 0.28, 1], silk [0.72, 0.30, 0.36, 1], denim
    [0.19, 0.29, 0.43, 1], `trim_thread` [0.86, 0.84, 0.76, 1]; `trim-1` body
    uses `fabric_leather`, `trim-2` body uses `fabric_nylon`.
- Workspace tests: **269 → 271 passed, 0 failed** (2 new tests); fmt and
  clippy pass.
- Share links unchanged: 436 / 535 / 1,098 / 968 chars. Layout 1440/1440 and
  390/390, no clipped text. Drape 60 steps / 196 particles / 312 triangles.
- Live Pages build: **1,744,438 bytes** (1,743,477 + 961 on the CI toolchain,
  as predicted), SHA-256
  `4346b24ff9c51feea714cb17d2e902da4d30fe09408b0dcf544b76acf1193a95`,
  commit `e1b320a`, tag `web-v2.7.0-web.5`; Pages workflow success.

## Live verification

Headless Chromium with SwiftShader on <https://opencodepers.github.io/muslin/>,
1440×900 and 390×844 at 2× DPR, WebGL 2, 0 console errors, no sideways scroll
(1440/1440 and 390/390, body widths equal):

- `build.json`, header pill `2.7.0-web.5 · e1b320a` and wasm bytes/SHA-256 match
  the tag.
- Status dialog has the new colour text and limits (base colour only, no
  texture/sheen/roughness, light presets, organza and tulle close, no invented
  colours, all 20 presets have a colour, buttonholes red) and no old "by kind"
  text; the limits line names trims painted in the base colour of the 20
  presets.
- Ensemble 2D: 8 ring handles (3 trims, 5 buttonholes); trim rgb denim
  (121, 147, 175), leather (132, 111, 97), silk (221, 149, 162); canvas pixels
  within 24: desktop denim 705, leather 100, silk 244; phone denim 461, leather
  6, silk 166; old kind colours 0 at both widths.
- Ensemble drape 3D: trim bodies denim, leather, silk with the linear preset
  colours; buttonholes red.

## Design system

`opencodepers-ui` was not published yet when this release was prepared (GitHub
API returned 404 on 2026-12-26). It is not adopted here.
