# Muslin Web 2.7.0-web.1

**Run links carry every solver setting.** <https://opencodepers.github.io/muslin/>
· tag `web-v2.7.0-web.1` · built on `muslin-core` 2.4.0 (wasm unchanged from
2.6.0-web.1; this release changes the web JS and CSS only).

## What changed

- **Run link v2 carries the whole run:** the Share panel's **Copy run link**
  now builds `#run=v2z.<base64url>` (deflate-raw + base64url) or
  `#run=v2p.<base64url>` (plain base64url when compression is unavailable or
  does not shrink the payload): the same URL-fragment format and the same
  **8,000-character** whole-URL cap. The payload is JSON
  `{"v":2,"t":"<template id>","e":[<edit ops>],"r":{"steps":<1..1000>,"fabric":"<preset id>","spacingMm":<20..80>,"substeps":<1..4>,"iterations":<1..12>,"windSpeedMS":<0..10>,"avatar":<true|false>,"selfCollision":<true|false>}}`.
  Before, a run link carried only `steps` and `fabric`, so two people could
  open the same link and get different cloth. Now every setting the page
  passes to the solver is in the link.
- **Same cloth for the same link:** opening a `#run=v2...` link (fresh page,
  or pasted and **Open link**) rebuilds the pattern, restores all eight
  settings in the controls (steps, fabric, mesh spacing, substeps, constraint
  iterations, wind speed, avatar placement, self-collision), starts the drape
  in the Web Worker and shows the result. The check compares this with the
  same pattern and controls set by hand and **Run**: 40 steps, 1,195
  particles, 2,080 triangles in both cases.
- **Old run links still open:** `#run=v1...` links from 2.6.0-web.1 (only
  `steps` and `fabric`) still open and run. The missing settings take the
  page and template defaults: spacing 45 mm, 1 substep, 4 iterations, 0 m/s
  wind, avatar = the template default (on for `ensemble`), self-collision
  off. Pattern links `#pattern=v1...` are unchanged.
- **Cap and plain fallback kept:** both encodings work for the full setting
  set. The panel shows the link length, payload bytes and 8,000-character cap
  before any click; over the cap (for example after a very long piece rename),
  the Copy button is disabled and the warning gives the length and how far
  over, with no truncation. None of the added settings is a free-text string
  (fabric is a preset id, avatar and self-collision are on/off), so the link
  length growth is small: the check's full-settings link is 512 characters
  against 415 for the pattern-only link.
- **Stated in the panel:** a run link carries the template id, the edits and
  the solver settings listed above. It cannot carry the simulated mesh or
  drape state (the mesh is computed here, not carried), manual UV edits, or
  view, camera, theme and panel state; it cannot rebuild a pattern opened
  from a `.muslin` file.
- **Errors:** a v2 run link with an out-of-range or wrong-type setting
  (spacing, substeps, iterations, wind, avatar, self-collision), malformed
  data, a missing fragment, an unknown template or fabric, or an unsupported
  version (`#run=v3...`, `#pattern=v2...`) is refused with a clear message
  and the current pattern is kept.

## Browser check

**136/136 checks pass** (up from 133) in `web/scripts/check-web.mjs`
(headless Chromium, SwiftShader software GL); report in
`web/checks/report.json`, refreshed screenshots `desktop-share-run-1440.png`
and `desktop-share-run-opened-1440.png`. New and updated checks:

- Run link v2 for the 7-edit `ensemble` pattern with steps 40, fabric
  `denim`, spacing 35 mm, 2 substeps, 6 iterations, 3.5 m/s wind, avatar
  off, self-collision on: `#run=v2z...`, 512 / 8,000 characters, payload
  772 → 360 bytes, all settings in the link, copy enabled, identical on
  rebuild; the panel lists every carried setting and what it cannot carry.
- Fresh `#run=v2` page: rebuilds the pattern (56.7 ms), restores every
  setting in state and in the controls (`sim-steps-n` 40, `sim-fabric`
  denim, `sim-spacing-n` 35, `sim-substeps-n` 2, `sim-iterations-n` 6,
  `sim-wind-n` 3.5, `sim-avatar` false, `sim-self` true), runs 40 steps /
  1,195 particles / 2,080 triangles in 1,338 ms in the worker and shows the
  result.
- Hand-set comparison: a fresh `#pattern=` page with the same controls set
  by hand and **Run simulation** gives 40 steps / 1,195 particles / 2,080
  triangles (834 ms); equal to the auto-run link result.
- Plain fallback: a `#run=v2p...` link in a page with `CompressionStream`
  and `DecompressionStream` removed opens and runs with all settings
  restored (1,062 characters, payload 772 bytes), and the page builds the
  same plain link.
- Legacy `#run=v1p` link with only steps 40 and `denim`: opens and runs
  40 steps / 766 particles / 1,284 triangles, with defaults spacing 45,
  substeps 1, iterations 4, wind 0, avatar on (template default for
  `ensemble`) and self-collision off, shown in state and in the controls.
- Out-of-range or wrong-type settings in a v2 link (spacing 99, substeps 9,
  iterations 0, wind −1, avatar `"yes"`, self-collision `1`) are each refused
  as malformed with the pattern kept; `#run=v3...` reports "this build reads
  v1 and v2 for run links".
- Over-cap: the long rename gives a 12,486-character pattern link (4,486
  over) and a 12,615-character full-settings run link (4,615 over); both
  Copy buttons are disabled and the warnings show the length and cap; undo
  restores the 415-character pattern link and the 512-character run link.

## Measured in the check

- Pattern link (7 edits): payload 641 bytes → 284 bytes (deflate-raw +
  base64url), 415 / 8,000 characters.
- Run link v2 (same edits + 8 settings): payload 772 bytes → 360 bytes
  (deflate-raw + base64url), 512 / 8,000 characters.
- Fresh `#run=v2` page: pattern rebuild **56.7 ms**; drape **40 steps, 1,195
  particles, 2,080 triangles in 1,338 ms** (Web Worker).
- Hand-set run: **40 steps, 1,195 particles, 2,080 triangles in 834 ms**;
  counts equal to the link run.
- Plain `#run=v2p` link: 1,062 characters (payload 772 bytes), same 40-step /
  1,195-particle drape.
- Legacy `#run=v1p` link: 932 characters, 40 steps / 766 particles / 1,284
  triangles; defaults spacing 45, substeps 1, iterations 4, wind 0, avatar
  on, self-collision off.

The page prints its own wall time and ms per step for the viewer's machine;
no general frame-rate claim is made.

## Sizes

- Local release wasm: **1,743,710 bytes** (1,703 KB), SHA-256
  `73e1a7c876900a7c15b10e0682af2c173405ca534c46a97f3d936812feac1e9a`
  (identical to 2.6.0-web.1 to 2.4.0-web.1; no Rust changed).
- Live Pages build: **1,743,198 bytes** (1,702 KB), SHA-256
  `0baa53f315568046d97d44b551ec8ae782f046f306d03c446356503e97f19fd7` (CI
  Pages toolchain; 2.7.0-web.1 changes only the web JS/CSS, so the wasm
  matches 2.5.0-web.1).

## Limits

- The mesh is computed, not carried: a run link carries the pattern and the
  solver settings; the receiving browser rebuilds the pattern and runs its
  own drape. Neither link carries the simulated mesh/drape state, manual UV
  edits, or the last result.
- A run link cannot rebuild a pattern opened from a `.muslin` file; save and
  send the file instead.
- View, camera, theme and panel state are not in a link.
- The cap is 8,000 characters for the whole shared URL; a longer link is
  refused before copy and never truncated.
- Manual UV edits are refused with decimation or remesh (core rule).
