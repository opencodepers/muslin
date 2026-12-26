# Muslin Web 2.7.0-web.4

**Draggable trim and buttonhole handles in the 2D pattern view.**
<https://opencodepers.github.io/muslin/> · tag `web-v2.7.0-web.4` · built on
`muslin-core` 2.4.0 (web JS/CSS only; no Rust or wasm change).

## What changed

- **One ring handle per trim and per buttonhole in the 2D pattern view
  (`web/src/app.js`).** A trim handle sits at the centre of that trim's 2D mesh
  from `tm_attachments`; a buttonhole handle sits at its centre. Handles are
  hit before outline points (16 CSS px radius, scaled by device pixel ratio).
  A pointer down on a handle selects the trim or buttonhole in the Pattern
  panel and starts a drag.
- **Trim drag:** the pointer is projected onto the trim's attachment edge (the
  seam line segments or the internal line, flattened with the same 10-step
  cubic sampling as the 2D view; the core's left-normal convention gives the
  sign of the offset). New start = old start + change in arc length along the
  edge, clamped to 0..edge length. New offset = old offset + change in signed
  distance from the edge. Values are rounded to 0.1 mm. On release the page
  sends one `set_trim` edit with the trim's name, kind, attach, material,
  spacing, size, placement and zipper open fraction kept.
- **Buttonhole drag:** pointer movement in millimetres (0.1 mm rounding) sets
  `at` through one `set_buttonhole` edit; angle and length stay.
- **One drag = one edit = one undo step.** During the drag a larger ring and a
  rigid preview translation of that trim/buttonhole mesh follow the pointer.
  A release with less than 0.2 mm of movement cancels without an edit. Undo
  restores the old placement; redo re-applies the drag.
- **Touch:** `#viewport2d` has `touch-action: none`, so touch pointers can drag
  handles without the page scrolling.
- **Text:** the Status dialog, the limits line, the Pattern panel note and
  `web/README.md` describe the handles and their limits.

## Limits

- A trim handle changes only its start along the attached edge and its offset
  from that edge. It cannot change the attachment edge, spacing, size or angle.
  There are no rotation handles, no multi-select drag and no dragging in the
  3D view. Start is clamped to the edge length; offset can be negative.
- The preview moves rigidly with the pointer. On release the core recomputes
  the placement along the edge, so on a curved edge the released handle can sit
  slightly away from the preview position.
- The check drags one button buttonhole and one button trim. Zipper and piping
  trims use the same code path and `set_trim` call, but are not dragged in the
  check.
- Not tested: a physical touch screen or phone, a hardware GPU, Firefox, Safari,
  iOS.

## Check fix

`sameUvPairs` in `web/scripts/check-web.mjs` compares UV pairs as a multiset
with a 1e-5 tolerance instead of comparing two sorted lists. With a sorted
list, a 6-decimal OBJ value that rounds one 1e-5 unit away can swap the order
of tied entries and pair the wrong corners. The OBJ was correct: the dumped
OBJ and UV document had the same 3,573 face-corner UVs (0 missing, 0 extra).
Exports and wasm did not change.

## Numbers (same machine, headless Chromium with SwiftShader)

- Local release wasm: **1,744,053 bytes**, SHA-256
  `a4493ed2a0c159798ddcde55a4d83368016da1590867958537c277b9a3db3f08`,
  unchanged from 2.7.0-web.3.
- Live Pages build (commit `a19db71`, tag `web-v2.7.0-web.4`): **1,743,477
  bytes** (1,703 KB), SHA-256
  `e7c1d337e185d7cb396a01e6762ce456418c64c2a3ee73522023c52e64ede2a6`
  (unchanged from 2.7.0-web.3; CI Pages toolchain, same source).
- Browser check: **147/147 → 152/152** checks. New checks: one handle per trim
  and buttonhole; buttonhole drag moves the centre by the pointer distance;
  buttonhole undo/redo; trim drag sets start and offset through `set_trim`;
  trim undo/redo.
- 2D view at 1440 px: 11 handles (5 trims, 6 buttonholes), 1 px = 0.4793 mm.
  - Buttonhole drag of 36, 24 px (75.12, -50.08 mm): `buttonhole-1` moved
    from (31, 12) to (106.1, -38.1) mm; error 0.017, 0.022 mm; angle 25° and
    length 22 mm kept; edit count +1.
  - Trim drag of 32, 14 px: `trim-1` start 4.0 → 70.8 mm, offset 1.5 →
    -27.7 mm; spacing 42 mm and size 16 mm kept; handle moved 18.66 px; edit
    count +1.
  - Undo restored the old values (buttonhole (31, 12) mm; trim (4.0, 1.5) mm);
    redo restored the dragged values; undo depth 1 and 2, redo 0.
- Share links unchanged: pattern 436 chars, run 535, plain run 1,098, legacy v1
  968.
- Layout: 1440/1440 and 390/390 scrollWidth, no clipped text, zero console
  errors.
- Repo checks: `cargo fmt --all -- --check` and `cargo clippy --workspace
  --all-targets --locked -- -D warnings` pass; `cargo test --workspace
  --locked` 269 passed, 0 failed (the render-3d test needs software Vulkan;
  run here with local lavapipe). No Rust code changed.

## Live verification

Opened <https://opencodepers.github.io/muslin/> in headless Chromium (SwiftShader)
at 1440 x 900 and 390 x 844 after the Pages deploy:

- `build.json` and the header report `2.7.0-web.4 · a19db71`, `muslin-core`
  2.4.0, wasm 1,743,477 bytes, SHA-256
  `e7c1d337e185d7cb396a01e6762ce456418c64c2a3ee73522023c52e64ede2a6`.
- Opening drape: WebGL 2, 60 steps, 196 particles, 312 triangles (37 ms at
  1440 px, 36 ms at 390 px).
- Status dialog names the draggable trim/buttonhole ring handles in the 2D
  pattern view and their limits (no separate rotation handles, no multi-select
  drag, no dragging in the 3D view).
- Default ensemble in the 2D view: 8 ring handles (3 trims, 5 buttonholes) at
  both widths.
- Live drag on desktop: buttonhole `placket-hole-1` moved (-200, 55) →
  (-137.4, 17.4) mm for a 30, 18 px drag (62.6, -37.56 mm expected); angle and
  length kept; one edit. Button trim `front-buttons` moved start 0 → 0 mm and
  offset 0 → -54.3 mm for a 26, 12 px drag (across the edge); spacing and size
  kept; one edit. Message names the core op (`set_buttonhole` / `set_trim`).
- No sideways scroll: 1440/1440 and 390/390 (body the same; also after the
  drags at 1440). Zero console errors at both widths.

Not tested live: a physical touch screen or phone, a hardware GPU, Firefox,
Safari, iOS.

## Design system

`opencodepers-ui` was not published yet when this release was prepared (GitHub
API returned 404 for the repository on 2026-12-26). Muslin did not adopt it in
this release. The web page still uses Primer tokens and the desktop app still
uses its existing egui theme.
