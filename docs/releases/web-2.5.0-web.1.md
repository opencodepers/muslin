# Muslin Web 2.5.0-web.1

**Share an edited pattern with a link that needs no backend.**
<https://opencodepers.github.io/muslin/> · tag `web-v2.5.0-web.1` · built on
`muslin-core` 2.4.0 (wasm unchanged from 2.4.0-web.1; this release changes the
web JS, HTML and CSS only).

## What changed

- **Share button and Share panel:** build a compact, versioned link to the
  current edited pattern, copy it (clipboard with select-and-copy fallback),
  or paste a link or fragment back in and press **Open link**.
- **Link format (version 1, URL fragment):**
  `#pattern=v1z.<base64url>` holds deflate-raw compressed JSON;
  `#pattern=v1p.<base64url>` holds plain JSON when `CompressionStream` is
  missing or does not shrink the payload. The JSON is
  `{"v":1,"t":"<template id>","e":[<edit ops>]}`: the template id plus the
  edit operations accepted by `muslin-core`, not the mesh. The fragment never
  goes to the server. The same template and edits give the same link in the
  same browser.
- **Rebuild:** opening a page with `#pattern=...`, or opening a pasted link,
  calls `tm_new` with the template, replays every edit through `tm_edit`,
  refreshes the core trim and buttonhole meshes (`tm_attachments`), and shows
  a short success message. The rebuilt pattern has its own undo history and
  can be simulated, saved and exported. Other page state (view, theme,
  settings) is kept. An edit that fails to replay restores the previous
  pattern in the core and reports the error; the page keeps its pattern.
- **Cap (stated in the panel and the docs):** the whole shared URL must be at
  or under **8,000 characters**. Before any click the panel shows the link
  length, payload bytes and cap. Over the cap, Copy is disabled and the warning
  gives the length and the number of characters over the cap; the link text is
  shown whole and never truncated. Copy re-checks the cap.
- **Not in a link (stated on the page):** the simulated mesh/drape state,
  manual UV edits (the UV layout needs the simulated mesh), and a pattern
  opened from a `.muslin` file (links rebuild from a template and its edits;
  the panel shows "No share link" for file-opened patterns).
- **Errors:** malformed data, a URL with no `#pattern=` fragment, an unknown
  template, an edit that cannot replay, and unsupported versions such as
  `v2...` show a clear error and keep the current pattern.
- **Status dialog and export panel text** list the share link, its format and
  its limits; stale "missing" lines about trim/buttonhole/pin/tack editing and
  UV exports are corrected.

## Browser check

**120/120 checks pass** (up from 105) in `web/scripts/check-web.mjs`
(headless Chromium, SwiftShader software GL); report in
`web/checks/report.json`, new screenshots `desktop-share-1440.png` and
`desktop-share-opened-1440.png`. New checks:

- 7 UI edits on `ensemble` (rename, grade, add seam, add buttonhole, add trim,
  add pin, add tack); Share builds `#pattern=v1z...` at 415 / 8,000
  characters; same link on rebuild.
- Fresh-page open rebuilds the same template, pieces, names, seams, seam
  allowances, trims, buttonholes, pins and tacks; attachment meshes refreshed
  (4 trim, 6 buttonhole); success message; no console errors.
- Malformed fragment, `v2` fragment and a URL without `#pattern=` show a clear
  error and keep the pattern; pasted-link open rebuilds the shared pattern and
  keeps the view and theme.
- Over-cap: a 12,000-character pseudo-random piece name gives a 12,486-character
  link (4,486 over 8,000); warning shown, Copy disabled, link not truncated,
  blocked click copies nothing; undo restores the 415-character link and
  re-enables Copy.

## Measured in the check

- Share link for the 7-edit `ensemble` pattern: payload 641 bytes → 284 bytes
  (deflate-raw + base64url), link 415 characters (415 / 8,000).
- Fresh-page rebuild: **23.8 ms**; pasted-link rebuild: **15.8 ms**.
- Over-cap case: payload 12,695 bytes, link 12,486 characters (4,486 over the
  8,000-character cap).
- Errors: `malformed share link: expected #pattern=v1z.<data> or
  #pattern=v1p.<data>`; `unsupported share link version v2; this build reads
  v1`.

The page prints its own wall time and ms per step for the viewer's machine;
no general frame-rate claim is made.

## Sizes

- Local release wasm: **1,743,710 bytes** (1,703 KB), SHA-256
  `73e1a7c876900a7c15b10e0682af2c173405ca534c46a97f3d936812feac1e9a`
  (identical to 2.4.0-web.1; no Rust changed).
- Live Pages build: **1,743,198 bytes**, SHA-256
  `0baa53f315568046d97d44b551ec8ae782f046f306d03c446356503e97f19fd7`.

## Limits

- A link carries the template and edits only. It cannot carry the simulated
  mesh/drape, manual UV edits, the last simulation result, or a pattern opened
  from a `.muslin` file.
- The 8,000-character cap applies to the whole URL (origin, path and
  fragment). Very large edit lists can exceed it; save a `.muslin` file in
  that case.
- Links are deterministic in the same browser (deflate-raw output can differ
  between browser versions, which still decode to the same payload).
- Not tested on a hardware GPU, Firefox, Safari, iOS or a physical phone.
