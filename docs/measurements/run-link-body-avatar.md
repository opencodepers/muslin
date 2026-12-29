# Run link for body and avatar (item 5)

Goal: a stable link opens a saved run with the body and avatar it was made
with, on desktop and web, and an old link still opens with matching defaults.

## Web

`web/src/share.js` run links (`#run=v2`) now carry `bodySize`, `bodyPose`,
`avatarMeasurements`, `poseBlend` and `importedAvatar` next to the pattern and
solver settings. Missing fields take defaults `m`, `a_pose`, `null`, `null`,
`null`. Validation rejects bad sizes, poses and non-object optional values.
The Share panel text lists the new fields and the old-link behaviour, and the
over-cap analysis counts them as contributors.

Opening a link restores the body/pose selects, custom measurements, pose blend
and imported avatar, and the next run passes them to the solver. An imported
avatar mesh is carried only when the whole link fits under 8,000 characters.

Desktop `#run=v3p` links (full pattern + run/body/avatar fields, 200,000-char
cap) are also decoded by the browser through `decodeShareLink` and loaded with
`engine.loadPattern`.

Browser check (`check-web.mjs`, 246 -> 249):

- old `#run=v2` link without body fields: opens and runs with body `m a_pose`,
  avatar from the link (`false`), no measurements, pose blend or imported
  avatar; 1,195 particles;
- new `#run=v2` link with `l t_pose` and the imported `avatar-body.obj`
  (242 vertices / 480 triangles): link 4,936 characters; fresh page restores
  body `l t_pose`, imported avatar and the same drape result (196 particles /
  312 triangles, mesh 242/480, max position delta 0.00e+0 m);
- desktop `#run=v3p` link with the full drape pattern, `l t_pose`, avatar on:
  link 2,359 characters, opens and runs in the browser (196 particles /
  312 triangles, mannequin 8,088/14,664, template `""`);
- legacy `#run=v1` link still opens with default body `m a_pose`.

Proof screenshot: `docs/measurements/web-run-link-body-avatar.png`.

## Desktop

`crates/muslin-app/src/run_link.rs` encodes and decodes `#run=v3p.<base64url
JSON>` with the full pattern and run settings (`steps`, `fabric`, `spacingMm`,
`substeps`, `iterations`, `windSpeedMS`, `avatar`, `selfCollision`, `bodySize`,
`bodyPose`, `avatarMeasurements`, `poseBlend`, `importedAvatar`). The inspector bottom
has a **Run link** section with **Open or copy run link** and a modal: paste a link and press
**Open run link**, or press **Copy current run link**. Opening replaces the
pattern and settings, including body size, pose, custom measurements, pose
blend and imported avatar.

Desktop tests (`cargo test -p muslin-app --bin muslin-editor run_link`):

- `run_link_roundtrip_carries_body_and_avatar_and_restores_them`: Large,
  T-pose, custom measurements, pose blend and imported avatar survive the
  round trip;
- `run_link_old_link_without_body_fields_opens_with_defaults`: an old v3 link
  with no body/avatar keys opens with `m`, `a_pose`, no measurements, pose
  blend or imported avatar, avatar default on, self-collision off;
- `run_link_malformed_or_over_cap_link_keeps_the_run`: a malformed or over-cap
  link returns an error and leaves the current pattern and settings unchanged.
