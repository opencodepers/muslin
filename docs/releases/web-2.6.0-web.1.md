# Muslin Web 2.6.0-web.1

**Share links that open straight into a run.** <https://opencodepers.github.io/muslin/>
· tag `web-v2.6.0-web.1` · built on `muslin-core` 2.4.0 (wasm unchanged from
2.5.0-web.1; this release changes the web JS, HTML and CSS only).

## What changed

- **Run link in the Share panel:** **Copy run link** sits beside **Copy link**.
  A run link is `#run=v1z.<base64url>` (deflate-raw + base64url) or
  `#run=v1p.<base64url>` (plain base64url when compression is unavailable or
  does not shrink the payload): the same version 1 URL-fragment format and the
  same **8,000-character** whole-URL cap. The payload is JSON
  `{"v":1,"t":"<template id>","e":[<edit ops>],"r":{"steps":<1..1000>,"fabric":"<preset id>"}}`:
  the edited pattern (template id plus edits accepted by `muslin-core`) and
  the run settings (steps and fabric preset). Pattern links keep their old
  payload `{"v":1,"t":...,"e":...}` and behavior.
- **Opens straight into a run:** loading a page with `#run=...`, or pasting a
  run link into the Share panel and pressing **Open link**, rebuilds the
  pattern, restores the steps and fabric preset in the controls, starts the
  drape automatically in the Web Worker and shows the result: the 3D drape,
  the steps / particles / triangles / wall readout, and a message saying the
  run finished with the link's settings. A run link that fails to run shows a
  clear error. A run link does not run the default opening drape a second
  time.
- **Pattern links do not auto-run:** a fresh page with `#pattern=...` and a
  pasted pattern link both rebuild the pattern and leave the result empty
  with "Press Run simulation to drape it." A page with no hash still opens
  with the default drape.
- **The mesh is computed, not carried:** the Share panel and this note state
  plainly that a run link carries the pattern and run settings only. The
  receiving browser rebuilds the pattern and runs its own drape; the link
  holds no simulated mesh or drape state and cannot carry manual UV edits. As
  before, a link cannot rebuild a pattern opened from a `.muslin` file.
- **Pre-click cap for both links:** the panel shows the length, payload bytes
  and 8,000-character cap of the pattern link and of the run link before any
  click. Over the cap, that link's Copy button is disabled and its warning
  gives the length, how far over it is and that copy is blocked; the link
  text is shown whole and never truncated. Copy re-checks the cap.
- **Errors:** malformed data, a URL with no `#pattern=` or `#run=` fragment,
  an unknown template, an unknown fabric preset, run steps that are not an
  integer from 1 to 1000 and unsupported versions (`v2...`) show a clear
  error and keep the current pattern.

## Browser check

**133/133 checks pass** (up from 120) in `web/scripts/check-web.mjs`
(headless Chromium, SwiftShader software GL); report in
`web/checks/report.json`, new screenshots `desktop-share-run-1440.png` and
`desktop-share-run-opened-1440.png`. New checks:

- Run link for the 7-edit `ensemble` pattern with steps 80 and fabric
  `denim`: `#run=v1z...`, 438 / 8,000 characters, payload 675 → 304 bytes,
  copy enabled, identical on rebuild; panel states steps/fabric, "computed
  here, not carried" and that manual UV is not carried.
- Fresh `#run=` page: rebuilds the same pattern (22.7 ms), restores 80 steps
  and denim in the controls and status, runs 80 steps / 766 particles / 1,284
  triangles in 265 ms in the worker, shows the result (canvas message hidden,
  readout filled, 3D drape) and reports the run link in the message.
- Plain fallback: a `#run=v1p...` link in a page with `CompressionStream` and
  `DecompressionStream` removed opens and runs the same 80-step drape, and
  the page builds the same 932-character plain run link.
- Pattern-only links: a fresh `#pattern=` page and a pasted pattern link both
  rebuild the pattern and do not auto-run (`hasResult` false, "Press Run
  simulation").
- Malformed run fragment, `v2` run fragment, run steps `"many"` and an
  unknown fabric `unobtainium` are refused with the current pattern kept.
- Over-cap: the long rename gives a 12,486-character pattern link (4,486
  over) and a 12,522-character run link (4,522 over); both warnings show the
  length and cap, both Copy buttons are disabled, blocked clicks copy
  nothing and nothing is truncated; undo restores the 415-character pattern
  link and the 438-character run link.

## Measured in the check

- Pattern link (7 edits): payload 641 bytes → 284 bytes (deflate-raw +
  base64url), 415 / 8,000 characters.
- Run link (same edits, 80 steps, denim): payload 675 bytes → 304 bytes
  (deflate-raw + base64url), 438 / 8,000 characters.
- Fresh `#run=` page: pattern rebuild **22.7 ms**; drape **80 steps, 766
  particles, 1,284 triangles in 265 ms** (Web Worker).
- Plain `#run=v1p` link: 932 characters (payload 675 bytes), mode `p`, same
  80-step drape (766 particles), browser-built link identical.
- Over-cap run link: payload 12,729 bytes, 12,522 characters (4,522 over the
  8,000-character cap).
- Errors: `malformed share link: expected #run=v1z.<data> or
  #run=v1p.<data>`; `malformed share link: run steps must be an integer from 1
  to 1000`; `unsupported fabric "unobtainium" in run link`; `unsupported
  share link version v2; this build reads v1`.

The page prints its own wall time and ms per step for the viewer's machine;
no general frame-rate claim is made.

## Sizes

- Local release wasm: **1,743,710 bytes** (1,703 KB), SHA-256
  `73e1a7c876900a7c15b10e0682af2c173405ca534c46a97f3d936812feac1e9a`
  (identical to 2.5.0-web.1 and 2.4.0-web.1; no Rust changed).
- Live Pages build: recorded after deploy (2.5.0-web.1 live was 1,743,198
  bytes, SHA-256
  `0baa53f315568046d97d44b551ec8ae782f046f306d03c446356503e97f19fd7`).

## Limits

- The mesh is computed, not carried: a run link carries the pattern and the
  run settings (steps, fabric preset), and the receiving browser runs its own
  drape. Neither link carries the simulated mesh/drape state, manual UV edits,
  the last simulation result, or a pattern opened from a `.muslin` file.
- A run link carries steps and fabric preset only; spacing, substeps,
  iterations, wind, avatar, self-collision and the other run settings stay at
  the receiving page's values.
- The 8,000-character cap applies to the whole URL (origin, path and
  fragment). Very large edit lists can exceed it; save a `.muslin` file in
  that case.
- Links are deterministic in the same browser (deflate-raw output can differ
  between browser versions, which still decode to the same payload).
- Not tested on a hardware GPU, Firefox, Safari, iOS or a physical phone.
