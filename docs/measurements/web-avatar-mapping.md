# Browser 3D avatar mapping preview (item 4)

Goal: the browser maps a 2D pattern onto the avatar with the same numbers and
the same error wording as the desktop drape, and shows a proof screenshot.

## Shared core

`muslin-core` exposes `AvatarWrapMap` and `avatar_wrap_map(pattern, config)`.
It calls the same `avatar_wrap_positions` function the drape uses for the
initial frame, so the mapped positions are the drape's frame 0 positions.
`crates/muslin-core/tests/avatar_wrap_map.rs` proves:

- the mapped positions equal the `simulate_with_frames` frame 0 positions
  (within 1e-12) and the triangle lists are equal;
- a large body size and a T-pose change the mapped positions and layer spacing;
- a sleeve-only pattern returns `simulation error: avatar layout needs at least
  one body piece`, the desktop error;
- a tiny body returns the same core error wording as the drape.

## Wasm and browser

`tm_avatar_wrap` returns `particles`, `triangles`, `positions`,
`patternPositions`, `triangleIndices`, `pieces`, `layerSpacingM`, `bodySize`,
`bodyPose` and `avatarMesh`; errors come back as `Err` with the core string.
Host test `avatar_wrap_matches_core_map_and_reports_core_errors` checks the
numbers and both error paths.

The web Views panel adds **Map pattern on avatar**. It draws the mapped pattern
on the avatar mesh in the 3D view and prints the particle count, triangle count,
body size/pose and layer spacing, or the exact refusal text.

Browser check (`check-web.mjs`, 244 -> 246 checks):

- success, l t_pose with the imported avatar: 546 particles, 960 triangles,
  layer spacing 6.3 mm; first mapped position `[-0.2094, 1.0476, 0.0000]` equals
  the drape frame 0 position, max delta 0.00e+0; rendered bright pixels 6977;
- impossible map, T-shirt with `shirt_front` and `shirt_back` removed (2 sleeve
  pieces left): refused with
  `simulation error: avatar layout needs at least one body piece`, shown as
  `Mapping refused: simulation error: avatar layout needs at least one body piece`.

Proof screenshot: `docs/measurements/web-avatar-mapping.png`.
Workbench case: `mapping` card in `web/workbench.js`.
