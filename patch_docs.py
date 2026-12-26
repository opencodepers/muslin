import re
# CHANGELOG
p='docs/CHANGELOG.md'; s=open(p).read()
new = '''## [2.7.0-web.1] - 2026-12-26

**Muslin Web: run links carry every solver setting** at
<https://opencodepers.github.io/muslin/> (tag `web-v2.7.0-web.1`). Web-only
change on `muslin-core` 2.4.0: the wasm is unchanged from 2.6.0-web.1.

### Changed

- **Run link v2 (`web/src/share.js`, `web/src/app.js`):** a run link is now
  `#run=v2z.<base64url>` (deflate-raw) or `#run=v2p.<base64url>` (plain
  fallback), same 8,000-character whole-URL cap. The payload is
  `{"v":2,"t":"<template id>","e":[<edit ops>],"r":{"steps":<1..1000>,"fabric":"<preset id>","spacingMm":<20..80>,"substeps":<1..4>,"iterations":<1..12>,"windSpeedMS":<0..10>,"avatar":<true|false>,"selfCollision":<true|false>}}`.
  Before, only steps and fabric were carried, so two people could get
  different cloth from the same link. Every setting the page passes to the
  solver is now in the link.
- **Restored on open:** opening a `#run=v2...` link (fresh page or pasted)
  rebuilds the pattern, restores all eight settings in state and in the
  controls, starts the drape in the Web Worker and shows the result. Check:
  auto-run and the same controls set by hand and **Run** both give 40 steps,
  1,195 particles, 2,080 triangles.
- **Legacy v1 run links still open:** `#run=v1...` links with only steps and
  fabric run with page/template defaults for the new fields (spacing 45 mm,
  1 substep, 4 iterations, 0 m/s wind, avatar = template default,
  self-collision off). Pattern links `#pattern=v1...` are unchanged.
- **Panel statement:** the Share panel lists exactly what a run link carries
  (steps, fabric preset, mesh spacing, substeps, constraint iterations, wind
  speed, avatar placement, self-collision) and what it cannot carry (the
  simulated mesh/drape — the mesh is computed, not carried — manual UV edits,
  view/camera/theme/panel state, and patterns opened from a `.muslin` file).
- **Cap:** both encodings work with the full setting set; over the cap (long
  edit) the Copy button is disabled before copy and the warning gives length
  and how far over, with no truncation. None of the added settings is a
  free-text string.
- **Errors:** out-of-range or wrong-type settings in a v2 link (spacing,
  substeps, iterations, wind, avatar, self-collision), `#run=v3...` and
  `#pattern=v2...` are refused with a clear message and the pattern is kept.

### Sizes

- Local release wasm: 1,743,710 bytes (1,703 KB), SHA-256
  `73e1a7c876900a7c15b10e0682af2c173405ca534c46a97f3d936812feac1e9a`
  (unchanged: no Rust changed in this release).
- Live Pages build: recorded after deploy (2.5.0-web.1 live was 1,743,198
  bytes, SHA-256 `0baa53f315568046d97d44b551ec8ae782f046f306d03c446356503e97f19fd7`).

### Browser check

**136/136** (up from 133). New checks: v2 run link 512 / 8,000 chars, payload
772 → 360 bytes, all settings in link and identical on rebuild; panel lists
every carried setting; fresh `#run=v2` page restores all state and control
values and runs 40 steps / 1,195 particles / 2,080 triangles in 1,338 ms in
the worker; hand-set controls give the same counts (834 ms); plain `#run=v2p`
1,062 chars opens and runs with all settings; legacy `#run=v1p` 932 chars
opens and runs with defaults (45 mm / 1 / 4 / 0 / avatar on / self off,
766 particles); six out-of-range or wrong-type v2 settings refused; `#run=v3`
refused; over-cap full-settings run link 12,615 chars (4,615 over) blocked
before copy; undo restores the 512-char run link.

'''
assert s.startswith('# Changelog\n')
i=s.index('## [2.6.0-web.1]')
s=s[:i]+new+s[i:]
open(p,'w').write(s)

# README
p='web/README.md'; s=open(p).read()
def rep(a,b):
    global s
    assert a in s, a[:90]
    s=s.replace(a,b,1)
rep('''  - **Run link** `#run=v1z.<data>` or `#run=v1p.<data>` (same encodings). The
    payload is JSON
    `{"v":1,"t":"<template id>","e":[<edit ops>],"r":{"steps":<1..1000>,"fabric":"<preset id>"}}`:
    the pattern plus the run settings (steps and fabric preset). Opening a
    run link in a fresh page, or pasting one into the panel and pressing
    **Open link**, rebuilds the pattern, applies the steps and fabric preset,
    starts the drape automatically in the Web Worker and shows the result
    (steps, particles, triangles, wall time, the 3D drape and the readout).
    A run link does not start the opening drape again.''',
'''  - **Run link** `#run=v2z.<data>` or `#run=v2p.<data>` (same encodings,
    same 8,000-character cap). The payload is JSON
    `{"v":2,"t":"<template id>","e":[<edit ops>],"r":{"steps":<1..1000>,"fabric":"<preset id>","spacingMm":<20..80>,"substeps":<1..4>,"iterations":<1..12>,"windSpeedMS":<0..10>,"avatar":<true|false>,"selfCollision":<true|false>}}`:
    the pattern plus every setting the page passes to the solver. Opening a
    run link in a fresh page, or pasting one into the panel and pressing
    **Open link**, rebuilds the pattern, restores all eight settings in the
    controls, starts the drape automatically in the Web Worker and shows the
    result (steps, particles, triangles, wall time, the 3D drape and the
    readout). The same pattern and settings give the same cloth as setting
    the controls by hand and pressing Run. A run link does not start the
    opening drape again. Older `#run=v1...` links (2.6.0-web.1: steps and
    fabric only) still open and run; the missing settings take page/template
    defaults: spacing 45 mm, 1 substep, 4 iterations, 0 m/s wind, avatar =
    the template default, self-collision off.''')
rep('''  **Not in a
  link:** the simulated mesh/drape state, manual UV edits (UV layout needs the
  simulated mesh) and a pattern opened from a `.muslin` file (it has no share
  link; use the file). The mesh of a run link is computed locally, so the
  result is whatever this browser computes for the carried settings.''',
'''  **What a run link carries:** the template id, the edits and the solver
  settings (steps, fabric preset, mesh spacing, substeps, constraint
  iterations, wind speed, avatar placement, self-collision). **Not in a
  link:** the simulated mesh/drape state (the mesh is computed here, not
  carried), manual UV edits (UV layout needs the simulated mesh), view,
  camera, theme and panel state, and a pattern opened from a `.muslin` file
  (it has no share link; use the file). The mesh of a run link is computed
  locally, so the result is whatever this browser computes for the carried
  settings.''')
rep('''share links (pattern and run links, fresh-page and pasted rebuild, run-link
auto-run with steps and fabric preset, plain fallback, malformed/unsupported
version errors, over-cap refusal before copy for both links, undo restoring the
links), the 3D drape and 2D pattern views, every export, layout and a zero
console-error count: **133/133 checks pass**.''',
'''share links (pattern and v2 run links, fresh-page and pasted rebuild,
run-link auto-run with all eight solver settings restored, hand-set versus
link-result match, legacy v1 run link with defaults, plain fallback,
malformed/out-of-range/unsupported-version errors, over-cap refusal before
copy for both links, undo restoring the links), the 3D drape and 2D pattern
views, every export, layout and a zero console-error count: **136/136 checks
pass**.''')
rep('(unchanged: no Rust changed in 2.5.0-web.1 or 2.6.0-web.1); the live Pages',
    '(unchanged: no Rust changed in 2.5.0-web.1, 2.6.0-web.1 or 2.7.0-web.1); the live Pages')
old_nums_start = s.index('- Share links (2.6.0-web.1):')
old_nums_end = s.index('- Worker before/after, T-shirt graded M', old_nums_start)
new_nums = '''- Share links (2.7.0-web.1): test pattern `ensemble` with 7 edits (rename,
  grade, add seam, add buttonhole, add trim, add pin, add tack). Pattern link:
  payload 641 bytes → 284 bytes deflate-raw + base64url, 415 / 8,000 characters
  (`#pattern=v1z.…`); fresh-page open rebuilt the same pattern in 36.9 ms and
  does not auto-run (no result); pasted-link open rebuilt it in 15.9 ms with
  view and theme kept and no auto-run. Run link v2 with steps 40, fabric
  `denim`, spacing 35 mm, 2 substeps, 6 iterations, 3.5 m/s wind, avatar off
  and self-collision on: payload 772 bytes → 360 bytes deflate-raw + base64url,
  512 / 8,000 characters (`#run=v2z.…`); fresh-page open rebuilt the pattern
  in 56.7 ms, restored all eight settings in state and controls, and ran the
  drape in the Web Worker: 40 steps, 1,195 particles, 2,080 triangles in
  1,338 ms, result shown. Hand-set comparison: the same pattern with the same
  controls set by hand and Run simulation gave 40 steps, 1,195 particles,
  2,080 triangles in 834 ms (equal counts). Plain fallback (`#run=v2p.…`, no
  CompressionStream/DecompressionStream) opens and runs with all settings;
  plain link 1,062 characters (payload 772 bytes) and the browser builds the
  same plain link. Legacy `#run=v1p` link (steps 40, `denim` only) still opens
  and runs: 40 steps, 766 particles, 1,284 triangles, with defaults spacing
  45 mm, 1 substep, 4 iterations, 0 m/s wind, avatar on (template default),
  self-collision off. Over-cap case: 12,000-character pseudo-random rename
  gives a 12,486-character pattern link (4,486 over) and a 12,615-character
  full-settings run link (4,615 over); both Copy buttons disabled with the
  length and cap shown, no truncation; undo restores the 415-character
  pattern link and the 512-character run link. Malformed, `v2` pattern /
  `v3` run versions, legacy invalid run settings, unknown fabric and six
  out-of-range or wrong-type v2 settings (spacing 99, substeps 9, iterations
  0, wind −1, avatar `"yes"`, self-collision `1`) are refused with the pattern
  kept.
'''
s=s[:old_nums_start]+new_nums+s[old_nums_end:]
open(p,'w').write(s)

# ROADMAP
p='docs/ROADMAP.md'; s=open(p).read()
def rr(a,b):
    global s
    assert a in s, a[:90]
    s=s.replace(a,b,1)
rr("tag `web-v2.6.0-web.1`","tag `web-v2.7.0-web.1`")
rr('''run links `#run=v1z…`/`v1p…` carry the pattern + run settings, steps and fabric preset, and open straight into a run in the Web Worker showing the result; deflate-raw + base64url with plain fallback, 8,000-character whole-URL cap enforced before copy for both links with the length shown, mesh computed not carried, not manual UV; patterns from `.muslin` files have no link; malformed/unsupported-version/invalid-run links refused with an error)''',
'''run links `#run=v2z…`/`v2p…` carry the pattern + every solver setting (steps, fabric preset, mesh spacing, substeps, constraint iterations, wind speed, avatar placement, self-collision), open straight into a run in the Web Worker showing the result, and match the same controls set by hand; legacy `#run=v1…` links still open with page/template defaults; deflate-raw + base64url with plain fallback, 8,000-character whole-URL cap enforced before copy for both links with the length shown, mesh computed not carried, not manual UV; patterns from `.muslin` files have no link; malformed/out-of-range/unsupported-version links refused with an error)''')
rr('''Proof: `web/scripts/check-web.mjs` (133/133 checks in headless Chromium''','''Proof: `web/scripts/check-web.mjs` (136/136 checks in headless Chromium''')
rr('''(pattern link 415 / 8,000 chars and run link 438 / 8,000 chars with 80 steps / denim for a 7-edit pattern, fresh-page and pasted rebuild, run link auto-runs 80 steps / 766 particles / 1,284 triangles in 265 ms in the worker, `#run=v1p` plain fallback, malformed/`v2` errors, over-cap refusal before copy for both links, undo)''',
'''(pattern link 415 / 8,000 chars and v2 run link 512 / 8,000 chars with 40 steps / denim / 35 mm / 2 substeps / 6 iterations / 3.5 m/s wind / avatar off / self-collision on for a 7-edit pattern, fresh-page and pasted rebuild, run link auto-runs 40 steps / 1,195 particles / 2,080 triangles in 1,338 ms and equals the hand-set run (834 ms), `#run=v2p` plain fallback with all settings, legacy `#run=v1p` link opens with defaults, malformed/out-of-range/`v3` errors, over-cap refusal before copy for both links, undo)''')
rr('''- [ ] Still open on the shared-file path: a share link cannot carry a pattern opened from a `.muslin` file, the simulated mesh/drape, manual UV edits or the last simulation result (a run link carries only steps and fabric preset and computes the mesh here); no server-side short links or link history.''',
'''- [x] Full-settings run links (2.7.0-web.1): `#run=v2z`/`v2p` links carry the pattern plus all eight solver settings (steps, fabric preset, spacing, substeps, iterations, wind, avatar, self-collision), restore them in the controls, auto-run, and match the hand-set result; legacy `#run=v1` links still open with defaults; 8,000-character cap with pre-click refusal; check 136/136 and `docs/releases/web-2.7.0-web.1.md`.
- [ ] Still open on the shared-file path: a share link cannot carry a pattern opened from a `.muslin` file, the simulated mesh/drape, manual UV edits or the last simulation result (a run link computes the mesh here from the carried solver settings); no server-side short links or link history.''')
open(p,'w').write(s)
print('ok')
