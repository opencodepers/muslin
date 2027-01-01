# Muslin parity ledger

This document is the evidence-based comparison of Muslin's implemented workflows with garment-design and cloth-simulation capabilities users expect from Marvelous Designer and CLO 3D. It is not a claim of complete product equivalence. It separates shared core capability from desktop UI, browser UI, CLI, MCP, file-format and export coverage.

**Project baseline:** use release and web-build versions in current README/changelog. **Reference baseline:** official Marvelous Designer and CLO documentation; record product/version and review date for each row. **Implementation evidence:** source, tests, fixtures, SPEC, CLI, MCP, EXPORT, CORE_LOOP, PERFORMANCE, SPECTRUM2 and ROADMAP.

## 1. Status definitions

| Status | Meaning |
|---|---|
| **Implemented** | Exact capability exists at stated scope and has repository evidence. |
| **Partial** | Useful subset exists, but named semantics, workflows or surfaces are missing. |
| **Planned** | Roadmap item only; not shipped. |
| **Not implemented** | Current docs explicitly say it is absent. |
| **Unverified** | Evidence does not establish claim; not equivalent to missing. |
| **Not applicable** | Capability does not belong on that surface. |

A similarly named button/data field is not parity. The operation must produce expected output, preserve data, handle errors and be reachable on every surface claimed.

## 2. Product and surface scope

Muslin is a Rust garment-pattern, sewing, cloth-simulation and 3D garment-authoring application. Shared core is intended to power native desktop, browser, CLI and MCP. UI uses Adobe Spectrum 2 tokens/primitives; visual resemblance is not functional parity.

| Surface | Responsibility | Parity standard |
|---|---|---|
| muslin-core | Pattern model, validation, meshing, sewing, simulation, fabric, avatar, UV/mesh and export | Canonical semantics, deterministic behavior, no duplicated front-end algorithms |
| Native desktop | 2D drafting, 3D studio, sewing, simulation, inspection, project and export | Real interaction, undo/redo, save/reopen, accessible feedback |
| Browser editor | Supported pattern/fabric/avatar/simulation/3D workflows | Actual browser interaction; browser-specific gaps explicit; WASM build alone is not proof |
| CLI | Headless design, sketch, validation, sewing, simulation, mesh processing, batch, export | Same core semantics/errors as desktop/MCP for shared operations |
| MCP | Agent access to pattern, simulation, library, mesh, viewport and export | Schema/default/result/failure behavior corresponds to core/CLI |
| .muslin | Editable pattern/project persistence | Versioned, validated, semantic round trips |
| Exports | SVG/DXF/OBJ/FBX/glTF/GLB and image/render outputs as documented | Independent validation, units/axes/UV/material correctness, explicit limits |

## 3. Garment authoring matrix

| Capability | Expected depth | Documented scope and audit boundary |
|---|---|---|
| Pattern model | Pieces, outlines, curves, internal lines, sewing relations, pins, layers, metadata | Shared core and versioned schema; test every persisted entity/migration |
| 2D canvas | Pan/zoom, grid, selection, point/handle editing, drafting and dimensions | Desktop/browser versions audited separately; verify every control |
| Outline editing | Lines/cubic Bezier, closure, point insertion/removal, handles, validation | Do not imply full CAD constraint solving |
| Internal geometry | Darts, guides, grainlines, internal contours, notches, seam allowance | Verify each entity through save, simulation and export |
| Sewing | Pair edges/segments, reverse direction, stages, ease/gather, validate lengths | Do not imply every commercial sewing mode; ease/gather is a deterministic stitch-stride model (one smooth band vs two periodic bands), not a cloth-buckling gather model |
| Seam mapping | Compare lengths, mismatch percent/tolerance, ease/gather choice | State solver pairing limitations |
| Validation | Enumerate invalid geometry/sewing/internal-line conditions and highlight offending piece/segment | Implemented only for enumerated validator rules |
| Templates | Create from built-in templates and examples | Not a commercial garment library |
| Prompt/spec | Deterministic local draft, review and explicit acceptance | Not a general generative AI service |
| Sketch tracing | Supported SVG/PNG to reviewable draft | Not arbitrary image-to-pattern reconstruction |
| Sewing proposal | Suggest seam pairs by labels/lengths, mismatch report, explicit apply | Proposal, not guaranteed garment construction |
| Pattern library | List/save/open/remove reusable patterns | Audit editor/browser support separately from CLI/MCP |
| Grading/sizing | Full size nests and production grading rules | Do not claim commercial grading without complete tested rule coverage |
| UV/retopology | Seam-aware UV, island inspection, remesh/decimate and diagnostics | Not full manual retopology parity |
| Notches/allowance | Per-piece/per-edge notches and mm allowances through export/simulation | Validate each export independently |

## 4. Cloth simulation and fit matrix

| Capability | Documented scope | Parity boundary |
|---|---|---|
| Cloth meshing | Adaptive curve flattening, resampling, constrained triangulation and constraints | Not a general CAD mesher |
| Stretch/bend | PBD and optional XPBD paths | Compare solver modes independently |
| Sewing constraints | Paired edges, orientation, fractions and staged sewing | Equal-fraction pairing and ease/gather simplifications stated explicitly |
| Gravity/damping | Core solver parameters | Record units, timestep, substeps and stability limits |
| Wind/pressure | Wind and implicit pressure modes | Approximation is not real fluid/air coupling |
| Self-collision | Collision within documented implementation | State broadphase, thickness and performance limits |
| Avatar collision | Built-in sizes/poses and documented OBJ/glTF/GLB import | Browser has glTF clip playback, built-in Walk/Turn body motion, imported body mesh drawing, joint/bind-pose/clip authoring and rigged glTF/GLB/Rig JSON export through the shared core; v2.9.0 adds browser IK handle create/update/remove/solve with measured error, translation keys, key deletion, per-segment easing, retargeting to a second rig, live clip playback before export (with easing) and skin weight painting on the 3D cloth; browser clip limits now: no clip blending UI, no desktop paint UI, no 3D IK target drag, no surface-geodesic brush or symmetry; desktop keeps the broader animation workflow |
| Fit loop | Simulate, inspect, resize and retry | Fit score is not proof of production-ready pattern |
| Layers/pleats/tacks | Documented core features | Test interaction with sewing, collision and persistence |
| Frame capture/cache | Capture, scrub and regression scenes | Cache key includes every simulation-affecting input |

## 5. Mesh, material and export matrix

| Output | Contract | Evidence |
|---|---|---|
| OBJ/MTL | Vertices, normals, UVs, groups/materials, units and axes | Independent reader; counts/bounds |
| ASCII FBX | Supported mesh/UV/material subset | Independent parser; do not imply binary FBX |
| glTF/GLB | glTF 2.0 mesh, transforms, UVs, materials/textures where supported | Khronos validator or independent reader |
| SVG/DXF | 2D geometry, scale/units, piece identity, notches/allowances where supported | Independent vector/CAD app and dimension comparison |
| PNG/render | Resolution, colour, background and camera semantics | Pixel/dimension checks |
| UV diagnostics | Overlap, missing/out-of-range UVs, degenerate islands/topology | Tests for each diagnostic |
| Mesh import | Documented formats and supported geometry/material/transform preservation | Round trip and malformed/oversized input tests |
| Native project | Editable source data, not only flattened mesh | Version migration and semantic round trip |

## 6. Surface matrix

| Workflow | Desktop | Browser | CLI | MCP |
|---|---|---|---|---|
| Create/open/save | Native editor | Picker/download or documented persistence | new/open and file commands | Pattern tools |
| Prompt/spec draft | UI where present | Browser workflow where present | design/spec commands | Draft/review/accept |
| Sketch trace | UI where present | Browser file input where present | sketch | Sketch tools |
| Validation | Inline errors/highlights | Same validator wording/highlights | Validation output | validate_pattern and related tools |
| Sewing | Interactive seam selection | Supported browser controls | Sewing commands | Sewing/stage tools |
| Simulation | 3D preview/timeline | Browser solver, viewport and timeline playback (core frames) | simulate/batch/render | run_simulation/capture |
| Fit/avatar | 3D studio/import | Browser subset (sizes/poses, OBJ/glTF/GLB import, 3D body mesh drawing from the core mesh, joint/bind-pose/clip authoring and rigged glTF/GLB/Rig JSON export since v2.8.0 item 2; browser IK handles, clip translation/easing/deletion/retarget, live clip playback before export and skin weight painting since v2.9.0) | Headless fit/mesh where documented | Fit/import tools |
| UV/remesh/export | Interactive diagnostics | Browser-supported subset | Mesh/export commands | import_mesh/export_mesh |
| Library | UI where implemented | Browser storage where implemented | Library commands | pattern_library |
| Persistence | Native file | Explicit browser persistence/download | Filesystem | Bounded file operations |

"Same core" means shared algorithms/schema, not identical interaction, GPU path or file permissions. Audit every cell against current release.

## 7. Data integrity and compatibility

- .muslin is editable source of truth; exported meshes/drawings are derived artifacts.
- Schema versions/migrations are explicit. Unknown fields are not silently discarded.
- Pattern dimensions/seam allowances use documented physical units; mesh scale/axes match EXPORT.md.
- Piece IDs, sewing relations, internal lines, notches, layers, fabric overrides, avatar references and simulation settings survive supported round trips.
- Failed writes do not truncate valid destinations; use atomic replace and clean temporary files.
- Imported SVG/PNG/OBJ/FBX/glTF is untrusted. Bound file size, dimensions, mesh counts, paths and decoder resources.
- Export success requires structural and semantic validation, not merely exit code zero.

## 8. Performance and external comparison

Measure 2D edit latency, triangulation, solver step/frame, collision build, mesh processing, UV generation, render time, peak memory and export throughput separately. Record garment, mesh/particle counts, solver, resolution, timestep/substeps, hardware, OS, renderer, build profile and methodology. Do not compare unlike solver settings.

External comparison rows cite official Marvelous Designer/CLO documentation and exact version/date. If a capability cannot be verified, mark Unknown rather than absent. Never infer parity from screenshots or marketing claims.

## 9. Audit procedure

1. Define workflow input, state transitions, output and failure behavior.
2. Trace through core, desktop, web, CLI and MCP; list divergences.
3. Add core tests and integration tests for every exposed surface.
4. Test save/open, migration and export round trips with invalid/extreme inputs.
5. Run real desktop/browser interactions; capture dark/light, comfortable/compact and responsive states; inspect Spectrum 2 primitives.
6. Validate outputs with independent readers and record app/version for external import.
7. Update this ledger, SPEC, CLI, MCP, EXPORT, ROADMAP and CHANGELOG together.

A row becomes Implemented only when its semantics and all claimed surfaces have proof. Keep Planned, Partial and Unverified rows visible.

## 10. v2.7.0 round evidence (2026-12-31)

This section records what the four feature items of this round prove and what
they do not. Detailed measurements are in `docs/measurements/v2.7.0-item<N>.md`.

| Capability | Surfaces | Automated evidence | Honest limits / what only a real device can prove |
|---|---|---|---|
| Browser animation clips, rigs and body motion (item 2) | Shared core `avatar::animate_body_primitives`, `mannequin_mesh_animated`, `body_motion_phase`; `body::gltf_animation_names`; wasm `tm_body_frame`, `tm_avatar_clip`; browser Pattern panel controls and timeline playback | Core `v28_browser_animation` (2 tests: phase and animated mannequin vertices, glTF clip names/pose delta); browser check 252 -> 255: T-shirt 482 particles / 785 triangles, frame interval 0.08333 s = 12.00 fps, Walk cloth centroid delta 4.64 mm, rig 13 joints with 7-key walk/turn clips; imported `examples/avatar-rigged.glb` (242 vertices / 480 triangles) clip `sway` 2 s, centroid delta 27.23 mm, body checksum range 5604.8; no console errors | No rig editing or rig export in the browser; animation timeline frames are not carried in share links v4. Smoothness, cloth/body visual clipping at 60 fps and playback timing on a real display/hardware GPU, Safari and Firefox were not observed here (headless Chromium SwiftShader only). |
| SVG/DXF pattern import metadata (item 5) | Core `pattern_import` / `pattern_export`; CLI, desktop import, browser import and wasm `tm_import_pattern` | Core fixtures `examples/patterns/metadata_sample.{svg,dxf}` (2 pieces, 1 grain line, 1 V notch, 3 seam-allowance rules; ignored metadata labels: SVG 4, DXF 3); core `v27_pattern_import_metadata` round-trip (2 tests); browser check 250 -> 252 (SVG and DXF import through wasm, counts and exact ignored labels shown); other core suites v18/v19/v21 pass | Not full CAD compatibility: SVG `<title>`, `<text>`, unknown `data-*`/presentation attributes and DXF extra header/entities/group codes/ignored `muslin_` layers are dropped and named in `ignored_metadata`, not converted. Visual result in real CAD apps (Illustrator/Inkscape/AutoCAD/LibreCAD) and desktop window interaction were not checked here. |
| Share-link gaps (item 3) | Browser `share.js` v4 format, Share panel full links, wasm `tm_load_shared_drape`; legacy v1/v2 and desktop v3 links still read | Browser check 255 -> 259: opened `examples/tshirt.muslin` with 4 UV islands and 1 manual UV seam, 482 particles / 785 triangles at 20 steps; `#pattern=v4z` 6,195 / 8,000 chars, `#run=v4z` 6,330 / 8,000 chars; fresh-page pattern and run links restore pattern, UV seam, steps and geometry without a solver run with max position delta 4.9989670515060425e-05 m (0.1 mm quantization bound 5e-5 m); over-cap full link 13,647 chars refused with contributors and blocked copy | Still cannot travel in v4: animation timeline frames, rig clips, resolved trim/buttonhole/tack overlays, undo/redo history, view/camera/theme/panel state; no server-side short links; links over 8,000 characters are refused, not truncated. Clipboard copy and restored drape/UV canvas appearance on Safari/Firefox/real GPU displays were not observed here. |
| Preview deployment channel (item 4) | `.github/workflows/preview.yml`, `web/scripts/build-preview.mjs`, `docs/DEPLOYMENT.md`; stable `.github/workflows/pages.yml` untouched | Local preview build: 3,184-byte preview `index.html`, 20 app files / 3,666,420 bytes, wasm SHA-256 `5d25404be272…165c28`, stable `web/dist` 20 files / 3,666,420 bytes unchanged before/after (same wasm hash); headless Chromium loaded the preview page, clicked `./app/index.html`, app ready with core 2.7.0 and opening drape 60 steps / 196 particles / 312 triangles, zero console errors; screenshot `docs/measurements/preview-channel-page.png` | GitHub Pages serves one deployment per repository, so no second independent Pages deployment and no hosted preview URL: the preview is a workflow artifact (folder with its own page). Live `workflow_dispatch` run `52922101585` on `main` `95ab980` completed success and uploaded artifact `muslin-preview-52922101585` (`size_in_bytes` 1,126,599; no Pages deployment); downloading the artifact and opening it in Safari/Firefox was not exercised in this VM. |
| Docs batch (item 6) | README, ROADMAP, CHANGELOG, PARITY, measurements per item | Browser check 259/259 locally; core tests v27 (2), v28 (2), v18 (4), v19 (6), v21 (5) pass; docs numbers come from `web/checks/report.json`, `web/dist/build.json`, core test runs and the item measurement logs of this round | Documentation and automated tests do not prove visual polish, real GPU rendering, Safari/Firefox layout, clipboard behaviour, accessibility with screen readers, or physical phone layout. |

## 11. v2.8.0 round evidence (2026-12-31)

This section records what the five feature items of this round prove and what
they do not. Detailed measurements are in `docs/measurements/v2.8.0-item<N>.md`.
Section 10 above keeps the earlier v2.7.0 state; the rows here supersede its
browser rig/share/CAD-limit statements where they differ.

| Capability | Surfaces | Automated evidence | Honest limits / what only a real device can prove |
|---|---|---|---|
| Browser rig editing, bind pose, clip authoring and rigged glTF export (item 2) | Shared core `muslin_core::rig` (`set_bind_pose_joint`, `create_clip`, `set_clip_key`, `delete_clip`, `rename_clip`); wasm `tm_rig_apply`, `tm_rig_export`, full rig JSON in `tm_simulate`; browser Rig editor and Export rig buttons | Core `v30_rig_authoring` 2 tests pass (0.04 s): joint name/bind/parent edit, add joint, clip create/sorted keys, glTF/GLB carries skin, bind pose and every clip including `authored`, Rig JSON keeps authored clip. Browser check +3 (264 -> 267 combined): 13 -> 14 joints, bind X delta 0.0249737813 m, parent kept, clip `authored` 4 keys `[0, 0.05, 0.25, 0.5]` s / 1 track, quarter-turn qz 0.382683; glTF 92,703 bytes `[cloth_baked, walk, turn, authored]` 14 skin joints, GLB 71,704 bytes, Rig JSON 65,839 bytes; 0 console errors; screenshot `web/checks/desktop-rig-editor-1440.png` | What a browser clip still cannot do: the panel has no IK handle creation/solving (wasm `add_ik`/`apply_ik` actions exist but are not exposed), no clip retargeting or blending/crossfade, no key deletion or easing/curve editing between keys, no skin weight painting/editing, no translation key fields (wasm `set_key` accepts optional translation, UI sends rotation only), and an authored clip does not drive live cloth playback before export; rigged glTF/GLB export is the cloth+skin/animations path, not the textured/decimated export path. Panel visuals, focus order, screen-reader labels, download dialogs, Safari/Firefox wasm behaviour, external-viewer skin deformation on a real GPU and 60 fps playback were not viewed by eye here. |
| CAD-grade DXF import step 2 and DXF layer-name export (item 3) | Core `pattern_import`/`pattern_export`, CLI, desktop import, browser import/wasm `tm_import_pattern` | Fixture `examples/patterns/cad_sample.dxf` (753 bytes): 2 pieces, 1 grain line, 1 annotation `CAD grade note` on `NOTES`, 2 approximations (bulge arcs sagitta <= 0.10 mm; SPLINE 4 control points -> 57 points max deviation <= 0.25 mm), 2 refusals (HATCH `ANSI31` ignored; missing INSERT block `NOPE` refused), 4 ignored metadata labels; import 0.45022 ms one sample. Core `v29_cad_import` 3 tests, 22 tests passed on branch; browser check 259 -> 260; DXF export round trip without XDATA/JSON keeps `PIECE_front`/`PIECE_back`, `MUSLIN_NOTCH_I` layer and annotation layer names, restores 2 pieces/notch/annotation; `docs/measurements/v2.8.0-item3.md` | Not full CAD compatibility: SVG `<text>` still ignored metadata; DXF arrays (`cols`/`rows` > 1), ATTRIB and unsupported entities are refused by name, not converted. Visual result, layer-name length handling, notch lines, TEXT positions and font height in LibreCAD, Inkscape, AutoCAD or another CAD app were not checked (no CAD app or display here); desktop import dialogs and browser annotation rendering were not viewed by eye. |
| Share links v5 (item 4) | Browser `share.js` v5 (`#pattern=v5z...`/`#run=v5z...`), Share panel contributors, wasm `tm_rig_json` and `tm_load_shared_drape` rig validation | 60 steps: 7 frames at 12 fps, 482 particles / 785 triangles, 13 joints, walk 7 keys/7 tracks, turn 7 keys/1 track; pattern link 36,067 chars (payload 62,538 bytes), run link 36,214 chars (payload 62,775 bytes); cap 64,000 chars; over-cap probe 126,051 chars (62,051 over) refused with message; fresh-page restore 7/7 frames, current frame 1, 2x speed, loop off, light theme, 2D view, Share panel, same camera `{yaw 0.72, pitch 0.34, dist 2.35}`, rig clips, 0 errors; old v1-v4 links still open; check 259 -> 263; `docs/measurements/v2.8.0-item4.md` | Still not carried in v5: resolved trim/buttonhole/tack overlays, undo/redo history; no server-side short links or link history; links over 64,000 characters are refused, not truncated. URL-fragment length caps and `CompressionStream` near the cap in Safari/Firefox, clipboard copy of long links, smooth 60 fps timeline playback and restored 2D/3D canvas appearance on real GPU displays were not observed here. |
| Installer polish (item 5) | `scripts/package-linux.sh`, `scripts/package-macos.sh`, `scripts/package-windows.ps1`, `.github/workflows/release.yml`, `packaging/...`, `docs/INSTALLERS.md`, `docs/releases/v2.8.0.md` | Linux on this VM: `.deb` 10,807,954 bytes SHA-256 `5a212f76433307c4766e650c478d912afe8cc4465ddae22923e3af1b249978a3`; `.AppImage` 14,120,128 bytes SHA-256 `7784f8285a8f53dd7bd995913c037a88644f02ffc26ed580953fd9da8b0d115d`; existing tar.gz 13,880,651 bytes; `dpkg-deb -c` shows `/usr/share/applications/muslin.desktop` and icon; AppImage `--version` runs; packaging assets sizes recorded in item 5 | Builds are **unsigned and not notarised**; notarisation needs a paid Apple Developer account and was not attempted. Windows portable/NSIS installer and macOS `.dmg`/`.app`/`.icns` were not executable on this Linux VM; Gatekeeper right-click **Open**, macOS icon in Finder, Windows Start Menu/NSIS install, Linux desktop menu icon/launch on a real X11/Wayland desktop and real GPU window rendering were not checked by eye. |
| Triage and docs batch (items 1 and 6) | README, ROADMAP, CHANGELOG, PARITY, `docs/measurements/v2.8.0-item{1..6}.md` | 0 open issues and 0 open PRs at start and end; every bot comment on PRs #34-#38 read and answered; final combined browser check 267/267; final wasm 2,771,824 bytes SHA-256 `0ec3830f9e2bc14756ef8e0c7184df5c017b4f74055a358a1c1e8e26f9b9f292`; `docs/measurements/v2.8.0-item1.md` and `v2.8.0-item6.md` | Documentation and automated tests do not prove visual polish, real GPU rendering, Safari/Firefox layout, clipboard behaviour, accessibility with screen readers, physical phone layout, CAD-app visual compatibility or installer launch on real Windows/macOS/Linux hardware. |

## 12. v2.9.0 round evidence (2027-01-01)

This section records what the five feature items of this round prove and what
they do not. Detailed measurements are in `docs/measurements/v2.9.0-item<N>.md`.

| Capability | Surfaces | Automated evidence | Honest limits / what only a real device can prove |
|---|---|---|---|
| Browser IK handles (item 1) | Core rig handle update/remove/report; wasm `update_ik`, `remove_ik` and report from `apply_ik`; browser rig panel handle picker, target fields, drag pad, Add/Update/Remove/Solve buttons | Core `v31_rig_ik_clips`; browser T-shirt 20 steps: `ik_arm` on `left_forearm` chain root `chest`, drag `(0.0300, 0.0200, 0.0000)` m, error 0.080617 m -> 0.000000 m, 3 chain joints, 32 iterations, clip `ik_arm_clip` 2 keys tracks `[2, 5, 6]`; `docs/measurements/v2.9.0-item1.md` | Headless Chromium SwiftShader only; no physical GPU, Safari/Firefox/mobile; desktop panel/view not opened on a display; extreme targets, locked joints and other rigs not measured; drag feel is owner eye-check |
| Browser clip editing, easing and retarget (item 2) | Core `ClipEasing`, `set_clip_easing`, `delete_clip_key`, `second_rig`, eased glTF baking; wasm `delete_key`, `set_easing`, `retarget`, `tm_rig_import`; browser translation key fields, delete/easing/retarget controls | `v31_rig_ik_clips`; browser `v29clip` keys `[0, 0.25, 0.5]` s easings `[ease_in_out, ease_out, linear]`, translation Y 0.02 m at 0.25 s, second rig 13 joints `v29clip_short`; glTF 97,001 bytes animations `[cloth_baked, walk, turn, ik_arm_clip, v29clip, v29clip_short]`, GLB 75,652 bytes, Rig JSON 141,221 bytes, fresh import 0 errors; `docs/measurements/v2.9.0-item2.md` | Ease shapes checked by sampled values/tests, not judged by eye; real-time playback smoothness on a fast display, GPU, Safari/Firefox and desktop display not checked; no clip blend UI |
| Live clip playback before export (item 3, easing fix PR #43) | Core `pose_rig_clip`, wasm `pose_clip`, browser and desktop live preview with skeleton overlay and easing-aware sampling | `v32_live_clip_pose` 2 tests; T-shirt 585 particles / 982 triangles: 24 pose scrubs mean 0.358 ms browser, 0.2332 ms core debug; 45-degree spine turn 371/585 vertices moved up to 0.2413 m; skeleton overlay 2,289 pixels; glTF 110,421 bytes, Rig JSON 77,501 bytes; `docs/measurements/v2.9.0-item3.md` | Desktop live preview compiled/linted only, not viewed; pose cost measured in one browser/software WebGL, not across hardware; skeleton drawing visibility and layering owner eye-check |
| Skin weight painting (item 4) | Core `auto_skin_weights`, `paint_skin_weights`, `reset_skin_weights`, skin pose/displacement; wasm weights/paint/reset/undo/preview actions; browser paint brush, pose preview, undo/reset | `v31_skin_weights` 2 tests; T-shirt 482 vertices: probe 0.7985 -> 0.9430, drag 66 changed vertices max 0.7172, pose 335 vertices max 171.86 mm; rig JSON 65,009 bytes, glTF 91,977 bytes (weight max error 3.0e-8, sums 0.99999997..1.00000006), GLB 71,024 bytes, undo/reset error 0; `docs/measurements/v2.9.0-item4.md` | No desktop paint UI in this round; no physical GPU/touch/Safari/Firefox; brush feel, deformed view appearance and weights in another glTF viewer/DCC tool are owner eye-checks; no geodesic brush, symmetry, extra influences or smoothing |
| SVG text and DXF ATTRIB/arrays (item 5) | Core SVG `<text>` annotation export and import; DXF array/ATTRIB import with named refusals; wasm `tm_pattern_svg`; browser Download pattern SVG | `v31_svg_text_dxf_attrib` 5 tests; fixture `cad_attrib_array.dxf` 820 bytes -> 9 pieces, 4 annotations, 2 array approximations, 0 refusals; browser SVG 24,997 bytes, 4 `<text class="muslin-annotation">` elements with escaped `front &amp; back panel`; `docs/measurements/v2.9.0-item5.md` | No CAD application or real font rendering run here; array spacing convention and ATTRIB placement need owner eye-check in AutoCAD/LibreCAD/QCAD/BricsCAD and exported SVG in a vector editor; associative ARRAY, DIMENSION/LEADER/MLEADER and ATTDEF are refused/ignored, not converted |
| Triage and docs batch (item 6) | README, ROADMAP, CHANGELOG, PARITY, `docs/measurements/v2.9.0-item{1..6}.md`, hosted stable build <https://opencodepers.github.io/muslin/>, preview artifact channel | 0 open issues and 0 open PRs at start; bot review status read and answered on PRs #40, #41, #43; all required CI jobs green on merged heads; final combined check, wasm hash and preview-channel notes in `docs/measurements/v2.9.0-item6.md` | Docs and automated tests do not prove visual polish, hardware GPU, Safari/Firefox, real display desktop UI, CAD-app round trips, signed/notarised macOS, server short links, collaboration/cloud/plugins, neural generation, binary FBX, wasm threads or iOS |

## 13. v3.0.0 round evidence (2027-01-01)

This section records what the items of this round prove and what they do not. Detailed measurements are in `docs/measurements/v3.0.0-item<N>.md` (item 1 triage is recorded in `v3.0.0-item6.md`).

| Capability | Surfaces | Automated evidence | Honest limits / what only a real device can prove |
|---|---|---|---|
| Desktop skin weight painting and clip editor (item 2) | Desktop egui Rig panel Skin weights (joint, falloff, radius, strength, Paint mode, Undo stroke, Reset weights, `PaintReport` status) and 3D cloth brush; Clip authoring (create/delete clip, keys, quats, delete key, easing, live pose preview); Open rig JSON on desktop and visible Open rig JSON input in the browser; shared core `paint_skin_weights`, `reset_skin_weights`, `create_clip`, `set_clip_key`, `delete_clip_key`, `set_clip_easing`, `pose_rig_clip` | Fixture `examples/rig/v30_fixture.rig.json` 41,682 bytes (13 joints, 2 clips, 179 skinned vertices); host `jv9r5ww1y4`, release medians of 25 runs: paint pass 0.0119 ms, paint + JSON round trip 0.1210 ms, clip edit + JSON round trip 0.1130 ms; 115 vertex affects, max weight delta 0.2969, weight sums 1.0000..1.0000, painted JSON 41,775 bytes, clip keys `[0.0, 0.25]` s easings `[ease_in, step]`; `v30_desktop_paint` 2 tests; 4 screenshots `v3.0.0-item2-*`; `docs/measurements/v3.0.0-item2.md` | Screenshots are headless software Vulkan; brush feel, drag smoothness, orbit/paint handover and the live clip editor on a real display with a real mouse are owner eye-checks; browser cross-open path runs in CI only; no high-resolution mesh measurement (fixture is 12 steps / 179 vertices); no geodesic brush, symmetry, extra skin influences or smoothing |
| Desktop 3D IK target drag (item 3) | Core `drag_ik_target`, `drag_ik_target_step`, IK target limits and default iterations; desktop 3D view IK rings/labels with 16 px hit radius, live solve through `update_ik_handle` + `solve_ik_handle_report`, report in Rig panel; browser pad uses the same core mapping | `v33_ik_target_drag` (2 passed, 1 ignored measurement) and a muslin-web parity test; default 20-step T-shirt rig: same stored target `[-0.1448, 1.3574, 0.0267]` m and same clip rotations browser vs desktop; before error 0.11488980031859154 vs 0.11488980031859104 m, after error 1.6965243692947324e-7 vs 1.6965662123838148e-7 m; desktop release solve median 0.0041 ms (200 runs), drag frame 0.0033 ms, headless Chromium wasm `apply_ik` 0.0858 ms mean, JSON bridge 0.0716 ms, delta +0.0825 ms; 3 screenshots `v3.0.0-item3-*`; `docs/measurements/v3.0.0-item3.md` | No per-joint IK angle limits exist in core (target clamp, iterations and chain root only); ring grab feel on a real display, high-DPI scaling, Windows/macOS rendering and touch are owner eye-checks; browser timings are headless Chromium with software WebGL on one VM, not a phone or hardware GPU |
| DXF associative arrays, DIMENSION, LEADER, MLEADER (item 4) | Core `pattern_import` ARRAY expansion, `*U` block inserts, DIMENSION/LEADER/MLEADER annotations with named refusals; browser `tm_import_pattern` and desktop/CLI share the same parser | Fixtures `examples/patterns/cad_v30_arrays.dxf` (9 pieces, 1 approximation, 5 refusals, 0.2590 ms median of 10 dev build) and `cad_v30_annotations.dxf` (1 piece, 4 annotations, 5 refusals, 0.2401 ms); `v33_dxf_arrays_annotations` 3 tests; muslin-web test asserts equal reports browser vs core on every DXF fixture; `docs/measurements/v3.0.0-item4.md` | Fixtures are hand-authored ASCII DXF, not exported from AutoCAD/LibreCAD/QCAD; legacy ARRAY group codes are published codes plus R12 fallback, not an exporter sample; no CAD application rendered the fixtures; annotation placement in a real CAD app and exported SVG text/DXF ATTRIB placement are owner eye-checks; MLEADER styles, arrowheads, extra leader lines and block content are not imported |
| Hosted preview URL check (item 5) | `docs/DEPLOYMENT.md`; preview workflow artifact with not-stable banner; stable Pages site unchanged | Pages API returns one site (`build_type: workflow`, source `main`); `https://opencodepers.github.io/muslin/preview/` 404, `https://opencodepers.github.io/muslin-preview/` 404; preview run 53166561004 success, artifact `muslin-preview-53166561004` 1,245,148 bytes zip, 20 app files, wasm 2,959,727 bytes SHA-256 `5f8e8b29...`; banner text present; artifact download 401 without token, run page 200; stable `build.json` unchanged; `docs/measurements/v3.0.0-item5.md` | No hosted preview URL exists; the preview app was not loaded from a URL in a browser this round (zip on disk); a public preview URL needs a separate static host or repository |
| Triage and docs batch (item 6) | README, ROADMAP, CHANGELOG, PARITY, `docs/releases/v3.0.0.md`, `docs/measurements/v3.0.0-item{1..5}.md`, this section, `docs/measurements/v3.0.0-item6.md` | 0 open issues and 0 open PRs at start; bot comments answered on PRs #45-#48; one real CI failure (macOS libm difference) fixed; all required CI jobs green on every merged head; final round figures in `docs/measurements/v3.0.0-item6.md` | Docs and automated tests do not prove desktop display rendering with a real mouse, real GPU frame rate, Safari/Firefox/iOS or touch, real CAD-app round trips, third-party glTF skin weight rendering, signed/notarised macOS, server short links, collaboration/cloud/plugins or neural generation |

## 14. v3.1.0 round evidence (2027-01-01)

Server short share links and link history (item 3, PR #51): shared rules in `muslin_core::share_link` (64,000-character payload cap, base URL normalisation, 13-character base36 id, short URL parse, history entry shape and cap 50; 6 tests) and a std-only server `crates/muslin-share-server` (`POST /api/share`, `GET /<id>`, `GET /api/share/<id>`, `GET /health`, CORS, named 400/404/405/413/415, `--bind`/`--base-url`/`--data-dir`; 4 tests). Browser Share panel (base field from `localStorage`/`window.MUSLIN_SHARE_BASE`/`?shareBase=`, Create/Copy short link, short box, `localStorage` history with Reopen and Clear, GET resolve for pasted short links) and desktop Run link dialog (base saved in `~/.muslin/share_base`, `MUSLIN_SHARE_BASE` override, plain-HTTP std client, short box, `~/.muslin/share_history.json` history with Reopen and Clear) share the core rules and both keep the long link as the offline fallback. Measured on host `jv9r5ww1y4` against a loopback server: v5 run link 36,243 chars (62,773-byte payload) vs 36-char short link; history entry 237 chars JSON vs 36,243-char long URL; web 50 runs POST/GET median 5.100 ms each, desktop 30 runs POST 5.088 ms / GET 5.089 ms; over-cap 126,051-char probe refused by the builder, 64,001 chars refused by the cap module and HTTP 413, 64,000 accepted; no-base fallback keeps the long link and sends nothing; `web/scripts/check-share-links.mjs` 11/11; desktop screenshots `v3.1.0-item3-share-short-{dark,light}.png` (demo rows) and browser `v3.1.0-item3-web-short-links-1440.png` (proof `docs/measurements/v3.1.0-item3.md`). Not done: TLS/https server, remote host, real-display mouse use, Safari/Firefox/iOS.

Binary FBX (item 4, PR #52): before this round FBX was ASCII 7.4 mesh-only (no binary, no rig/skin/clips). Added `crates/muslin-core/src/fbx_binary.rs` (binary FBX 7.4 records with 32-bit end offsets and 13-byte null records, 7100-7700 read, raw + zlib array records, named refusals, deterministic output) and `export_fbx_binary_rig` / `import_fbx_binary` / `import_fbx_auto` covering mesh, LimbNode joints + bind pose, Skin/Cluster skin weights and clips (FBX ticks + Euler curves, plus `Muslin*` exact quaternion/translation/time/easing data); wasm (`fbx-binary`, auto-detect import), desktop (`ExportFormat::FbxBinary`) and CLI share the core path, proven by equal-bytes tests in muslin-web and a desktop round-trip test in muslin-app; fixtures `examples/fbx/{mesh_v31,rigmesh_v31,euler_only_v31,bad_offsets_v31}.fbx`; release medians of 25 runs on the default T-shirt 12 steps + 14-joint rig: binary export 12.6776 ms, import 1.3398 ms, ASCII export 1.2784 ms; 72,626 bytes binary vs 43,909 ASCII; 235 zlib arrays saved 29,501 bytes; weights after round trip 179 vertices max |sum - 1| 0e0 and joint indices exact on the 7-vertex fixture (proof `docs/measurements/v3.1.0-item4.md`). Not done here: no Autodesk FBX SDK/Blender/Maya validation, `ik_handles`/`secondary_rig` not carried, ASCII stays mesh-only.

Wasm threads for the cloth solve (item 5, PR #53): **not delivered**. Measured: stable toolchain cannot link shared memory; nightly + `rust-src` + `-Z build-std` with `+atomics,+bulk-memory` links `std::thread::spawn` (59,214 bytes) but calling it on a shared `WebAssembly.Memory` traps (no thread runtime on wasm32-unknown-unknown); a threaded solve needs a JS worker pool + exported worker entry with unsafe dispatch or a wasm-bindgen ABI rewrite. Delivered: `web/src/threads.js` automatic single-thread fallback detection (`SharedArrayBuffer` absent, `crossOriginIsolated` false, no threaded wasm shipped, `hardwareConcurrency < 2`) and pool plan (`hw - 1` workers clamped 1..=7, max 8 threads), `serve-web.mjs --coop-coep`, `web/scripts/check-threads-fallback.mjs` 15/15 (no-header hosted-style fallback and COOP/COEP isolated-but-single-thread; planned 4 threads on this 4-core VM). GitHub Pages cannot send COOP/COEP, so the hosted build always uses the single-thread fallback (proof `docs/measurements/v3.1.0-item5.md`). Not done: threaded solve, worker pool executing solver work, single vs multi wall clock, speed-up, bit-for-bit vertex parity.
