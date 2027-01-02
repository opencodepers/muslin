<p align="center">
  <img src="assets/showcase/studio-clean-render.png" alt="Muslin 3D studio: denim T-shirt on the avatar in a clean studio render" width="100%">
</p>

<h1 align="center">Muslin</h1>

<p align="center"><strong>Free, open-source 3D clothing design and cloth simulation.</strong><br>
An MIT-licensed alternative to Marvelous Designer and CLO 3D, built in Rust with wgpu.</p>

<p align="center">
  <a href="https://github.com/opencodepers/muslin/actions/workflows/ci.yml"><img src="https://img.shields.io/github/actions/workflow/status/opencodepers/muslin/ci.yml?branch=main&style=flat-square&label=ci&labelColor=0E1013&color=D6A35C" alt="CI status"></a>
  <a href="LICENSE"><img src="https://img.shields.io/badge/license-MIT-D6A35C?style=flat-square&labelColor=0E1013" alt="MIT license"></a>
  <a href="https://github.com/opencodepers/muslin/releases/tag/v2.1.0"><img src="https://img.shields.io/badge/version-v2.7.0-D6A35C?style=flat-square&labelColor=0E1013" alt="Version v2.7.0"></a>
  <img src="https://img.shields.io/badge/rust-1.100.1%20tested-D6A35C?style=flat-square&labelColor=0E1013" alt="Tested with Rust 1.100.1">
</p>

> **v3.1.0 round 6 (2027-01-02; workspace 2.7.0, web 2.7.0-web.12): threaded cloth solve delivered, share-server hardening, Blender FBX validation, phone/GPU/Firefox evidence, docs and release.** The v3.1.0 item 5 threaded-solve blocker is fixed with a real JS Web Worker pool plus `muslin-web --features threads` shared-memory dispatch over one `WebAssembly.Memory` (safe core `integrate_range` shared with the single solver); the single-thread path is unchanged for hosts without COOP/COEP, so GitHub Pages keeps working. Measured on this 4-core VM, default T-shirt 60 steps / 45 mm / 1 substep / 4 iterations / 482 particles: single median **35.540 ms**, threaded **36.370 ms**, speed-up **0.977x (2.3% slower, no meaningful gain yet)** because the constraint solve stays sequential; 3 workers + main = 4 threads; vertex SHA-256 `3d3c5daf...0670f2` bit-identical across 10 vs 10 runs; wasm memory single 8,912,896 B vs threaded shared 5,046,272 B + 786,432 B stacks. CI builds the threaded wasm with nightly + build-std and runs the threaded check. The share server gains per-link expiry (410, re-create 201), a per-peer rate limit (429 with `Retry-After: 59`), the over-cap 413 re-verified, and `docs/SHARE_SERVER.md` documenting the TLS/auth reverse-proxy requirement; POST/GET medians **5.100 ms** each (50 runs). Binary FBX writer fixed and validated in headless **Blender 4.2.9 LTS**: `rigmesh_v31.fbx` and `euler_only_v31.fbx` import 14 bones, 5 vertex groups and 2 actions (ranges 1-26), `mesh_v31.fbx` 7 vertices/3 polygons, `bad_offsets_v31.fbx` refused; new CI job `fbx-blender`. Browser evidence: Chromium records `ANGLE ... SwiftShader` (`hardware: false`, no GPU on this VM); headless Firefox 162 passed 9/9 UI checks but WebGL was refused with `FEATURE_FAILURE_WEBGL_EXHAUSTED_DRIVERS`; a 390 px phone pass drives the cloth panel, clip editor and paint view with layout 390/390 clean and screenshots under `docs/measurements/`; check-web **281/281**. Proof `docs/measurements/v3.1.0-r6-item{1..6}.md`; release notes `docs/releases/v3.1.0.md`.

> **v3.1.0 round (2027-01-01; workspace 2.7.0, web 2.7.0-web.12): server short share links and link history, binary FBX read/write with rig/skin/clips, wasm threads findings and automatic fallback, v3.0.0 tag and docs.** Share links can be stored behind a 13-character id by a small std-only server (`crates/muslin-share-server`: `POST /api/share` creates, `GET /<id>` returns the payload, default `127.0.0.1:8787`, `--bind`, `--base-url`, `--data-dir`), with a configurable base URL and an offline fallback to the current long link when no server is configured or it cannot be reached. Browser (`web/src/share-links.js`, Share panel) keeps link history in `localStorage`; desktop (Run link dialog, `crates/muslin-app/src/share_links.rs`) keeps it in `~/.muslin/share_history.json`; both have Reopen and Clear. Measured on host `jv9r5ww1y4` against a loopback server: long v5 run link **36,243 characters** (payload 62,773 bytes) vs short link **36 characters**; history entry 237 characters JSON (short) vs the 36,243-character URL; web POST/GET median **5.100 ms** each (50 runs), desktop POST median **5.088 ms**, GET **5.089 ms** (30 runs); over-cap still refused (126,051-char probe refused by the link builder, 64,001 chars refused by the shared cap and by the server with **HTTP 413**, 64,000 accepted); no-base fallback keeps the long link and sends nothing (proof `docs/measurements/v3.1.0-item3.md`, browser check `web/scripts/check-share-links.mjs` 11/11). Binary FBX 7.4 read/write (`crates/muslin-core/src/fbx_binary.rs`) covers mesh, rig joints, skin weights and clips with 32-bit record headers, 13-byte null records, raw and zlib-compressed array records, committed fixtures `examples/fbx/{mesh_v31,rigmesh_v31,euler_only_v31,bad_offsets_v31}.fbx` and named refusals; the browser (`fbx-binary` export, auto-detect import) and desktop (`ExportFormat::FbxBinary`) call the same core path and tests prove equal bytes; measured release medians of 25 runs on the default T-shirt with a 14-joint rig: binary export **12.6776 ms**, import **1.3398 ms**, file **72,626 bytes** (ASCII mesh-only 43,909), weights after round trip max |sum - 1| **0e0** (within 1e-6) (proof `docs/measurements/v3.1.0-item4.md`). Wasm threads for the cloth solve were **not delivered**: the stable toolchain cannot link shared memory and a nightly `build-std` `std::thread::spawn` test module links (59,214 bytes) but traps on a shared memory because wasm32-unknown-unknown has no thread runtime; `web/src/threads.js` now chooses single-thread automatically when `SharedArrayBuffer` is absent, the page is not cross-origin isolated (no COOP/COEP headers) or no threaded wasm is shipped, plans a fixed pool of `hardwareConcurrency - 1` workers (1..=7), `serve-web.mjs --coop-coep` adds optional headers locally, and a real Chromium check (`web/scripts/check-threads-fallback.mjs`, 15 checks passed) shows the fallback without headers and with headers; GitHub Pages cannot send COOP/COEP, so the hosted build always uses the single-thread fallback (proof `docs/measurements/v3.1.0-item5.md`). Also fixed on `main`: share server accepted sockets are made blocking for macOS/BSD and read errors are named instead of reported as 408 (PR #54, 7d9f22e), and the Windows NSIS installer script uses absolute paths for the icon, script, stage and output. Still not done: the threaded solve, third-party FBX validation, TLS/hosted short-link server, signed/notarised macOS, collaboration/cloud/plugins, neural generation, Safari/Firefox/iOS evidence.

> **v3.0.0 round (2027-01-01; workspace 2.7.0, web 2.7.0-web.12): desktop skin weight painting and clip editor, desktop 3D IK target drag, DXF associative arrays/DIMENSION/LEADER/MLEADER import, hosted preview URL check and docs.** The desktop egui Rig panel now paints skin weights with the same core `paint_skin_weights` brush the browser uses (paint joint, smooth/linear/constant falloff, radius 0.12 m, strength 0.6, Paint mode on the 3D view, Undo stroke, Reset weights, `PaintReport` status), authors clips (create/delete clip, keys `[0.0, 0.5]` s, rotation quats, delete key, easing, live pose preview) and opens a `RigData` JSON file written by the browser or desktop; the browser gains a visible **Open rig JSON** file input. Measured on the committed fixture `examples/rig/v30_fixture.rig.json` (default T-shirt, 13 joints, 2 clips, 179 skinned vertices, 41,682 bytes), host `jv9r5ww1y4`, release medians of 25 runs: paint pass **0.0119 ms**, paint + JSON round trip **0.1210 ms**, clip edit + JSON round trip **0.1130 ms**; 115 vertex affects over 5 dabs, max weight delta 0.2969, weight sum 1.0000..1.0000, painted JSON 41,775 bytes; clip edit result keys `[0.0, 0.25]` s easings `[ease_in, step]` and an identical JSON round trip (proof `docs/measurements/v3.0.0-item2.md`). The desktop 3D view draws every IK handle target as a ring and label and drags it with the browser pad mapping moved into core (`drag_ik_target`, X -0.6..0.6 m, Y 0..1.8 m, Z kept, 4-decimal rounding, 16 iterations; core has no per-joint IK angle limits and the desktop adds none): the same 30 px right / 20 px up drag from target `[-0.1748, 1.3374, 0.0267]` m on the default 20-step T-shirt rig (13 joints, 482 particles) stores the same target `[-0.1448, 1.3574, 0.0267]` m and the same clip rotations in the browser wasm path and the desktop path, with before error 0.11488980031859154 vs 0.11488980031859104 m and after error 1.6965243692947324e-7 vs 1.6965662123838148e-7 m; solve cost: desktop release `solve_ik_handle_report` median **0.0041 ms** (200 runs) and drag frame `drag_ik_target_step` 0.0033 ms, headless Chromium wasm `tm_rig_apply apply_ik` mean **0.0858 ms** per call (JSON bridge alone 0.0716 ms), so the wasm solve plus clip write is about 0.0142 ms; browser round trip vs desktop drag frame **+0.0825 ms**, mostly the JSON bridge (proof `docs/measurements/v3.0.0-item3.md`). DXF import expands legacy `ARRAY` entities (up to 64 instances), reads `*U` associative-array block inserts, and imports `DIMENSION`, `LEADER` and `MLEADER` as named annotations with named refusals for what cannot be read; hand-authored fixtures `examples/patterns/cad_v30_arrays.dxf` (9 pieces, 1 approximation, 5 refusals; 0.2590 ms median of 10, dev build) and `examples/patterns/cad_v30_annotations.dxf` (1 piece, 4 annotations `HEM 15 mm`, `40.0 mm`, `Cut on fold`, `Grain line direction` / `Sew 15 mm hem`, 5 refusals; 0.2401 ms); browser `tm_import_pattern` and core/desktop `pattern_import` call the same parser and a test asserts equal reports (proof `docs/measurements/v3.0.0-item4.md`). Hosted preview URL check: GitHub Pages cannot host a second URL for this repository - the Pages API reports one site (`https://opencodepers.github.io/muslin/`, `build_type: workflow`, source `main`), `https://opencodepers.github.io/muslin/preview/` and `https://opencodepers.github.io/muslin-preview/` both return HTTP 404, and a preview deployment on the same site would replace the stable build; the preview stays the artifact `muslin-preview-53166561004` (1,245,148 bytes zip, 20 app files, wasm 2,959,727 bytes, SHA-256 `5f8e8b29...`) with its "PREVIEW BUILD - this is not the stable Muslin Web release." banner from run <https://github.com/opencodepers/muslin/actions/runs/53166561004> (proof `docs/measurements/v3.0.0-item5.md`). Still not done: a hosted preview URL (needs a separate static host or repository), real-display checks of the desktop paint brush, clip editor and IK drag, real CAD-app checks of the DXF fixtures, and third-party glTF skin checks.
>
> **v2.9.0 round (2027-01-01; workspace 2.7.0, web 2.7.0-web.12): browser IK handles, clip editing/easing/retarget, live clip playback before export, skin weight painting, SVG `<text>` export, DXF ATTRIB/arrays and docs.** Browser IK handles create/update/remove/solve through shared core `muslin_core::rig` and report measured end-effector error before/after: on the default T-shirt (13 joints, 20 steps) `ik_arm` on `left_forearm` chain root `chest`, drag delta `(0.0300, 0.0200, 0.0000)` m, error 0.080617 m -> 0.000000 m over 3 chain joints and 32 iterations, writing clip `ik_arm_clip` (2 keys, tracks `[2, 5, 6]`). Browser clip editing adds translation key fields, key deletion, per-segment easing (`linear`, `step`, `ease_in`, `ease_out`, `ease_in_out`) and retargeting onto a second rig; measured clip `v29clip` keys `[0, 0.25, 0.5]` s with easings `[ease_in_out, ease_out, linear]`, translation Y 0.02 m at 0.25 s, `v29clip_short` on a 13-joint second rig, glTF 97,001 bytes with animations `[cloth_baked, walk, turn, ik_arm_clip, v29clip, v29clip_short]`, GLB 75,652 bytes, Rig JSON 141,221 bytes, fresh-page import 0 errors (proof `docs/measurements/v2.9.0-item1.md`, `v2.9.0-item2.md`). The authored clip drives live cloth before export through core `pose_rig_clip` and wasm `pose_clip`: 585 particles / 982 triangles, 24 pose scrubs mean 0.358 ms per pose in the browser (0.2332 ms core debug), 45-degree spine turn moves 371 of 585 vertices up to 0.2413 m, skeleton overlay painted, export glTF 110,421 bytes / Rig JSON 77,501 bytes; live sampling now honors per-segment easing (proof `docs/measurements/v2.9.0-item3.md`). Browser skin weight painting picks a joint, paints with a smooth/linear/constant sphere brush on the 3D cloth, previews a deformed pose and keeps weights in rig JSON and glTF/GLB skin: probe vertex 344 `left_upper_arm` weight 0.7985 -> 0.9430, full drag changed 66 vertices max delta 0.7172, 45-degree Z pose moves 335 vertices up to 171.86 mm, weights equal core values in rig JSON and glTF (max error 3.0e-8) and GLB carries `JOINTS_0`/`WEIGHTS_0`, Undo stroke and Reset restore with zero error (proof `docs/measurements/v2.9.0-item4.md`). Pattern SVG export writes real XML-escaped `<text class="muslin-annotation">` elements; DXF import expands `INSERT`/`MINSERT` arrays (up to 64 instances, rotated not scaled spacing) and imports attached `ATTRIB` values as named annotations, with named refusals for over-limit arrays, invisible/orphan/empty ATTRIB and associative `ARRAY`; fixture `examples/patterns/cad_attrib_array.dxf` (820 bytes) imports 9 pieces, 4 annotations, 2 array approximations, 0 refusals, browser SVG 24,997 bytes with 4 text elements (proof `docs/measurements/v2.9.0-item5.md`). Final combined browser check and wasm hash are recorded in `docs/measurements/v2.9.0-item6.md`; the hosted stable web build is <https://opencodepers.github.io/muslin/> (GitHub Pages serves one deployment per repository, so preview builds stay a separate workflow artifact with a not-stable page; `docs/DEPLOYMENT.md`). Still open: signed/notarised macOS, server-side short links, collaboration/cloud/plugins, neural generation, binary FBX, wasm threads, hardware-GPU and Safari/iOS evidence.
> **v2.8.0 round (2026-12-31; workspace 2.7.0, web 2.7.0-web.12): browser rig editing and rigged glTF export, CAD-grade DXF import step 2, share links v5, installer polish and triage.** Browser rig editing closes the last desktop-only animation gap in PARITY using the same `muslin_core::rig` functions as the desktop: joint name/parent/bind pose editing, add/remove joint, clip create/delete, sorted local rotation quaternion keys, and glTF/GLB export that carries the skin, bind pose and every clip plus Rig JSON (check 264 -> 267; T-shirt 20 steps, 13 -> 14 joints, bind X delta 0.02497 m, authored clip 4 keys `[0, 0.05, 0.25, 0.5]` s, glTF 92,703 bytes with animations `[cloth_baked, walk, turn, authored]` and 14 skin joints, GLB 71,704 bytes, Rig JSON 65,839 bytes; items measured on the branch before the share/CAD merge; proof `docs/measurements/v2.8.0-item2.md`). What a browser clip still cannot do is listed in PARITY: no UI for IK handle creation/solving, clip retargeting or blending, key deletion or easing curves, skin weight editing, or playback of an authored clip driving cloth before export; `tm_rig_apply` `set_key` accepts an optional translation but the panel has no translation fields. DXF import step 2 adds polyline bulge arcs (sagitta <= 0.10 mm), SPLINE approximation (max deviation <= 0.25 mm; 4 control points -> 57 points in the fixture), nested/scaled/rotated INSERT blocks, TEXT/MTEXT named annotations, and named HATCH/missing-block/array refusals, with every approximation and refusal in the import report; DXF export keeps notches and layer names (`PIECE_<id>`, `MUSLIN_NOTCH_I...`, `MUSLIN_ANNOTATION_<name>`) for round trips; fixture `examples/patterns/cad_sample.dxf` (753 bytes) reports 2 pieces, 1 grain line, 1 annotation `CAD grade note`, 2 approximations, 2 refusals and 4 ignored metadata labels (core `v29_cad_import` 3 tests, 22 core tests passed on the branch; browser check 259 -> 260; proof `docs/measurements/v2.8.0-item3.md`). Share links v5 (`#pattern=v5z...` / `#run=v5z...`) carry up to 120 animation timeline frames at 0.1 mm, full rig joints/clips with key times and tracks, and view/camera/theme/panel state under a measured **64,000-character** cap, refusing over-cap links cleanly and naming contributors (pattern link 36,067 chars / payload 62,538 bytes; run link 36,214 chars / payload 62,775 bytes; over-cap probe 126,051 chars refused; fresh-page restore 7/7 frames, current frame 1, 2x speed, loop off, light theme, 2D view, same camera, rig clips, 0 errors; old v1-v4 links still open; no server or short links; check 259 -> 263; proof `docs/measurements/v2.8.0-item4.md`). Installers: Linux `.deb` (10,807,954 bytes, SHA-256 `5a212f76433307c4766e650c478d912afe8cc4465ddae22923e3af1b249978a3`) and `.AppImage` (14,120,128 bytes, SHA-256 `7784f8285a8f53dd7bd995913c037a88644f02ffc26ed580953fd9da8b0d115d`) with desktop entry and icon; Windows portable zip plus NSIS setup script; macOS `.dmg` from the existing unsigned `.app` with an explicit unsigned right-click **Open** note. Builds are **unsigned and not notarised**; notarisation needs a paid Apple Developer account and was not attempted; Windows and macOS packaging scripts were not executable in the Linux VM (proof `docs/INSTALLERS.md`, `docs/releases/v2.8.0.md`, `docs/measurements/v2.8.0-item5.md`). Triage found **0 open issues and 0 open PRs** at the start and end of the round; every bot review comment was read and answered (`docs/measurements/v2.8.0-item1.md`). Final combined wasm: **2,771,824 bytes**, SHA-256 `0ec3830f9e2bc14756ef8e0c7184df5c017b4f74055a358a1c1e8e26f9b9f292` (`2,706.9 KB`, `2.7.0-web.12`, core `2.7.0`), final browser check **267/267 passed** (`web/checks/report.json`; proof `docs/measurements/v2.8.0-item6.md`). Only a real display/GPU, Safari/Firefox, a real CAD app and real Windows/macOS/Linux hardware can prove the visual and installer checks listed in the measurement files.
>
> **v2.7.0 and web 2.7.0-web.12: validation UI, seam-mapping hints, collision overlay, and browser fabric swatches, texture preview and avatar import.** Every core validation error is listed with the offending piece/segment highlighted in 2D, selected on click, and counted in the status bar (same wording desktop and web; core tests for open outline, bad sewing relation and invalid internal line). Seam mapping shows both lengths, difference in mm and percent, a 15% tolerance warning before the relation exists, and an absorber choice (ease or gathering) stored on the relation as `ease`; since the seam-ease update, ease and gather change the stitch pairs and spacing (None keeps the old equal-fraction pairing; `docs/measurements/seam-ease-distribution.md`). The collision overlay is off by default, colours contact depth from `muslin_core::collision_overlay_vec3`, counts contact pairs, and reports measured build time (desktop 6.58 ms on the T-shirt final frame, 1410 particles; browser final frame only). Browser: 20 core fabric presets/swatches and core-baked 2D texture preview, core avatar sizes/poses, OBJ/glTF/GLB avatar import for body collision, 3D drawing of the mannequin or imported avatar mesh from the core mesh (same vertices, normals, triangles and centre/scale as the desktop view; proof `docs/measurements/web-avatar-mesh.png`), a toggleable collision overlay; the browser timeline plays core-recorded frames with Play/Pause timeline, Previous/Next frame, Loop playback, 0.5x/1x/2x speed and a scrub slider using the desktop state names (`frames`, `current_frame`, `playing`, `loop_playback`, `playback_speed`; proof `docs/measurements/web-timeline.png`, check 242 -> 244); **Map pattern on avatar** previews the core `avatar_wrap_map` wrap placement on the body with the same numbers and error wording as the desktop drape (check 244 -> 246, proof `docs/measurements/web-avatar-mapping.png`); and run links carry the body and avatar too (body size/pose, custom measurements, pose blend and an imported avatar fit under the cap; old `#run=v1`/`#run=v2` links still open with defaults; desktop **Run link** uses `#run=v3p` with the full pattern and the browser opens it; check 246 -> 249, proof `docs/measurements/web-run-link-body-avatar.png`); and the browser 3D cloth maps the core-baked fabric texture (`solid_fabric_texture`, 256 px) through pattern-position UVs at a 160 mm repeat for all 20 fabric presets and 4 paint patterns (check 249 -> 250, denim_twill vs plain pixel hash 1830532530 / 225027789, proof `docs/measurements/web-cloth-texture.png`), and browser animation clips, rigs and body motion are now in too (glTF clip picker and playback, built-in Walk/Turn body motion with jointed mannequin collision, core 13-joint rig summary; check 252 -> 255, 482 particles/785 triangles, frame spacing 0.08333 s = 12.00 fps, Walk centroid delta 4.64 mm, glTF `sway` centroid delta 27.23 mm; proof `docs/measurements/v2.7.0-item2.md`), with rig export/editing desktop-only at v2.7.0 (closed in the v2.8.0 block above); SVG/DXF pattern import now restores notches, per-edge and piece seam allowances and grain lines in core, desktop and browser and reports exactly which metadata it ignores (check 250 -> 252, fixture per format, round-trip tests v27; proof `docs/measurements/v2.7.0-item5.md`); full share links v4 carry the full pattern of a `.muslin`-opened file, manual UV edits (`Pattern::uv_edit`), run settings and the final drape quantized to 0.1 mm under the 8,000-character cap, refusing over-cap links cleanly (check 255 -> 259; links 6,195 / 6,330 chars; proof `docs/measurements/v2.7.0-item3.md`); and approved changes have a separate preview channel (`.github/workflows/preview.yml` artifact with a `preview/` folder and its own page; stable Pages workflow unchanged; proof `docs/measurements/v2.7.0-item4.md`). Desktop 2D callouts stack in a measured band with a `3 more` badge, inspector headers are fixed token height with only the list scrolling, old `app.rs` constants are density tokens, and the shell layout token card is in the workbench. Headless Firefox 162 ran 9/9 browser checks (`web/checks/firefox-report.json`) but WebGL did not start in that headless environment; Safari, iOS Safari and hardware GPU remain untested. Read [docs/releases/web-2.7.0-web.12.md](docs/releases/web-2.7.0-web.12.md) and Round 3 of [docs/DESIGN_AUDIT.md](docs/DESIGN_AUDIT.md).
>
> **v2.6.0 and web 2.7.0-web.11: design-system gate before feature work - tiered Spectrum 2 tokens, 23 shared primitives, a component workbench on desktop and web (dark/light, comfortable/compact, every state) and a full visual re-audit.** Tier 1 core/alias tokens **2,737** (2,724 official `@adobe/spectrum-tokens` 15.9.1 tokens + 7 motion + 6 z-layer), Tier 2 semantic **84**, Tier 3 component **66**, all generated from the same pinned JSON into `web/vendor/spectrum2.css` (6,481 lines, 6,416 custom property declarations) and `crates/muslin-app/src/spectrum_tokens.rs`. Desktop `crates/muslin-app/src/primitives.rs` and web `web/src/primitives.js` carry the same 23 primitive names and shapes. Workbench: `muslin-editor --ui-demo spectrum-workbench` (also `-bottom`, `--theme`, `--density comfortable|compact`) and `workbench.html` in the web build. Read [docs/SPECTRUM2.md](docs/SPECTRUM2.md), [docs/DESIGN_AUDIT.md](docs/DESIGN_AUDIT.md) and the audit gate in [AGENTS.md](AGENTS.md). Proof: `check-spectrum.mjs` static checks in CI, browser checks, desktop fmt / clippy / tests, workbench and before/after images in [docs/measurements](docs/measurements/).

> **v2.1.0 adds a manual UV seam and packing editor, field-aligned edge-loop retopology, and pattern notches with per-piece and per-edge seam allowance.** Pick UV seams by hand in the 3D viewport and 2D atlas, move/rotate/scale/repack islands with a live overlap badge and undo/redo; follow the cloth curvature field so quads run in edge loops (target-edge mode stays available); mark single/double/V notches and seam allowance in mm, drawn in 2D, exported to SVG/DXF, and carried into the sewn simulation. It builds on v2.0.0's offline prompt/spec/sketch garment workflow. Pattern and result schema stay `1`; MCP has **80 tools** (16 new), the editor panels use Primer light/dark with Octicons only (Primer was replaced by Spectrum 2 in v2.5.0), and older files still load. Measured on VM `w8f40yayit` (release CLI): field-aligned prompt workflow 1,810.0 ms wall median (4,575 quads, 898 loops, 526 boundary edges, 23.8 deg field alignment), target-edge 948.1 ms; see [PERFORMANCE.md](docs/PERFORMANCE.md).
## Quick start (v2.1.0)

```sh
# Prompt or structured spec in, full garment out (14 files: pattern, preview,
# textured OBJ/MTL/PNG, retopo quad OBJ/MTL/PNG with UVs, FBX, glTF, GLB, report).
muslin generate "long sleeve wrap dress, relaxed fit, knee length, denim" \
  --texture-pattern denim_twill --out-dir dress-generate

muslin generate --spec examples/pleated-skirt.spec.json --out-dir skirt-generate

# Clean two-contour front/back SVG or PNG sheet (or single contour with mirrored back).
muslin generate-sketch examples/sketch-front-back.svg \
  --texture-pattern checks --out-dir sheet-generate

# Open the editor AI Studio (or capture the headless UI state).
muslin-editor --mode ai
muslin-editor --screenshot ai.png --ui-demo generate --mode ai
```

The AI workflow is local and deterministic; read [docs/AI.md](docs/AI.md) for exactly what it can and cannot do. Existing commands (`design`, `sketch`, `design-to-mesh`, `simulate`, `export`, `render-3d`) are unchanged.

## Try it in your browser

**Live web app:** <https://opencodepers.github.io/muslin/> — free, no account,
no install. It runs this repository's own `muslin-core` 2.7.0 compiled to
WebAssembly (GitHub Pages rebuilds from `main` on merge; the live `build.json` checked on 2027-01-02 for the merged round 6 commit `11f48f8` reports version `2.7.0-web.12`, core `2.7.0`, wasm **3,248,017 bytes**, SHA-256 `47134f2bc4e3f5efa35a0206dc752dc05684985b9f5dc58e5c3bd91dfeb4ff51` (built 2027-01-02T05:33:53.925Z)): six
built-in pattern templates, the real particle cloth solver in a Web Worker
with a real step count and timing, a pattern editor (outline points, grading,
darts, pleats, notches, seam lines, seam allowances, sewing, trims with a
material from 20 presets and kind-specific controls, buttonholes, pins and
tacks, draggable trim and buttonhole ring handles in the 2D pattern view,
shift+click and rubber-band multi-select of points, pieces, darts, trims,
buttonholes, pins, tacks, pleats and seam allowances with a centre move
handle, a rotation handle and Delete/Backspace — each one core edit and one
undo step — a 3D move ring, a rotation knob 30 px above it that turns the
piece about its own mean, and one 3D drag handle per selected point, trim or
buttonhole, duplicate-with-new-name, mirror and grade-all-six-sizes piece
buttons (one undo step each), tacks that target a point, a line, a whole
outline edge or a seam line, flat vs draped mesh state for OBJ/glTF/GLB
export, a mesh-density control (decimate triangles, uniform remesh, target
edge) that keeps a manual UV edit and reports UV distortion, FBX and textured
OBJ/MTL/PNG and glTF/GLB export with baked fabric paint, trims
painted in their chosen fabric colour in 2D and
3D, and seam allowances carried into the 3D drape and glTF/GLB export), a UV seam
and packing editor, share links (legacy pattern and full-settings run links,
plus v4 full links that carry an opened `.muslin` pattern, manual UV edits and
the final drape), a WebGL 2 3D drape view (WebGL 1 fallback with `?gl=1`), a 2D
pattern view, and OBJ, glTF, GLB, FBX, textured OBJ/glTF/GLB, SVG, simulation JSON, pattern JSON and PNG
export. Build steps and the honest missing list: [web/README.md](web/README.md).

**Preview channel:** approved changes can be built separately from the stable
site through `.github/workflows/preview.yml` (add the `preview` label to a PR
or run it by hand with a ref). GitHub Pages allows one deployment per
repository and the stable build owns it, so the preview channel is a separate
workflow artifact containing a `preview/` folder with its own small page
(`preview/index.html`) and the built app under `preview/app/`; it never
deploys to Pages and never changes the stable build. See
[docs/DEPLOYMENT.md](docs/DEPLOYMENT.md). Measured 2027-01-01: the Pages API
reports one site for this repository and
`https://opencodepers.github.io/muslin/preview/` returns HTTP 404, so there is
no hosted preview URL; the last manual preview run is
<https://github.com/opencodepers/muslin/actions/runs/53166561004> (artifact
`muslin-preview-53166561004`, banner kept;
`docs/measurements/v3.0.0-item5.md`).

![Muslin Web in the dark theme: the pattern and run panel, the 3D drape of the two-panel pattern and the status line with solver version, steps, timing, renderer and limits](web/checks/desktop-dark-1440.png)

![Muslin Web on a phone in the light theme: the 2D pattern view](web/checks/phone-light-390.png)

`node web/scripts/check-web.mjs` drives headless Chromium with real pointer,
keyboard and download events at 1440 and 390 px, dark and light, plus WebGL 1:
281 checks, all passing locally on round 6 and 281/281 on the round-6 main commit in CI
(including Spectrum 2 runtime scans of every visible control; measured
2027-01-01). Screenshots and the JSON report are in
[web/checks/](web/checks/report.json). See
[docs/releases/web-2.7.0-web.10.md](docs/releases/web-2.7.0-web.10.md) for the
Spectrum 2 rebuild numbers, [docs/releases/web-2.7.0-web.12.md](docs/releases/web-2.7.0-web.12.md) for the validation/seam/collision/fabric-avatar round and [docs/releases/web-2.7.0-web.11.md](docs/releases/web-2.7.0-web.11.md) for the design-system gate numbers. The browser build has no feature parity with the
desktop app: the wgpu studio renderer, textures and fabric paint, fabric
swatches on the 3D view, avatars beyond the parametric mannequin, avatar
import, animation, rigs, timeline playback, FBX and textured exports, validation
reports, library management and the AI workflows are missing and listed in the
app's Status dialog. The 2D and 3D views paint each trim in the flat base
colour of its chosen fabric preset (no texture or sheen; very light presets
such as chiffon, organza and tulle can look near-white); buttonholes stay red.
A trim or buttonhole handle drag moves a trim's start and offset along its
edge or a buttonhole's centre; angle, length, spacing and size stay numeric
fields. A hardware GPU, Firefox WebGL (headless Firefox refused WebGL here), Safari, iOS and physical phones
are untested; the 390 px phone layout and interactions are checked headlessly in Chromium.


## Showcase

### v2.6.0 Design-system gate: workbench and re-audit (desktop and web)

All images below are from the current 2.6.0 desktop build and the 2.7.0-web.11 web build. Before/after pairs and the full defect list are in [docs/DESIGN_AUDIT.md](docs/DESIGN_AUDIT.md); token tiers, primitive names and check details are in [docs/SPECTRUM2.md](docs/SPECTRUM2.md).

**Component workbench on the web** (`workbench.html`, every primitive in every state, dark and light, comfortable and compact):

![Muslin Web component workbench in the dark theme, comfortable density: buttons, fields, combobox, slider with number field, tabs, switches, badges, table and split pane](docs/measurements/workbench-web-1440-dark-comfortable.png)

![Muslin Web component workbench in the dark theme, compact density](docs/measurements/workbench-web-1440-dark-compact.png)

![Muslin Web component workbench on a phone at 390 px, dark theme](docs/measurements/workbench-web-390-dark-comfortable.png)

![Muslin Web workbench dialog: focus trapped inside the modal, Escape closes and returns focus](docs/measurements/workbench-web-dialog-1440-dark.png)

**Component workbench on the desktop** (`muslin-editor --ui-demo spectrum-workbench --theme dark --density comfortable`, top screen and scrolled bottom screen):

![Muslin desktop component workbench, dark theme, comfortable density, top half](docs/measurements/workbench-desktop-1440-dark-comfortable.png)

![Muslin desktop component workbench, dark theme, comfortable density, scrolled bottom half](docs/measurements/workbench-desktop-1440-dark-comfortable-bottom.png)

![Muslin desktop component workbench, light theme, compact density](docs/measurements/workbench-desktop-1440-light-compact.png)

**Web workspace after the re-audit** (dark and light at 1440, dark and light on a phone at 390):

![Muslin Web workspace in the dark theme after the 25tonsna design-system fixes](docs/measurements/audit-after-web-1440-dark.png)

![Muslin Web workspace in the light theme after the 25tonsna design-system fixes](docs/measurements/audit-after-web-1440-light.png)

![Muslin Web workspace on a phone at 390 px in the dark theme](docs/measurements/audit-after-web-390-dark.png)

![Muslin Web workspace on a phone at 390 px in the light theme](docs/measurements/audit-after-web-390-light.png)

**Desktop workspace after the re-audit** (dark and light, and compact density):

![Muslin desktop 2.6.0 workspace in the dark theme after the design-system fixes](docs/measurements/audit-after-desktop-1440-dark.png)

![Muslin desktop 2.6.0 workspace in the light theme after the design-system fixes](docs/measurements/audit-after-desktop-1440-light.png)

![Muslin desktop 2.6.0 workspace in the dark theme, compact density](docs/measurements/audit-after-desktop-1440-dark-compact.png)

**Before the fixes (baseline captured at the start of this round):**

![Muslin Web workspace before the 25tonsna design-system fixes, dark theme at 1440](docs/measurements/audit-before-web-1440-dark.png)

![Muslin desktop workspace before the 25tonsna design-system fixes, dark theme](docs/measurements/audit-before-desktop-1440-dark.png)

The old v1.6 - v2.1.0 showcase images that show the earlier Primer skin are no longer embedded here. They remain in [assets/showcase](assets/showcase/) as historical files only; the current skin is Spectrum 2 on both clients.

## What works

- **Manual UV seams and packing, field-aligned edge-loop retopology, and pattern notches with seam allowance (v2.1.0):** `uv_edit.rs` stores hand-picked UV seams and island transforms in the pattern document (`uv_edit`), with move/rotate/scale/repack, live overlap badge, and undo/redo; `edge_loops.rs` and `retopo.rs` add `field_aligned` edge-loop mode (default `field_relax_iterations` 2) reporting quad ratio, loop count, boundary edges, surface distance, and field alignment, with `target-edge` still available; `markings.rs` adds single/double/V notches and per-piece/per-edge seam allowance in mm, drawn in 2D, written to SVG/DXF export, and used in the sewn simulation. CLI adds `uv-edit`, `add-notch`, `set-notch`, `remove-notch`, `list-notches`, `set-seam-allowance`, `list-seam-allowances`, and `retopologize --mode`; MCP has 80 tools (16 new) and `retopologize_mesh` mode/relax_iterations. Measured on VM `w8f40yayit` (release CLI): field-aligned lean prompt workflow **1,810.0 ms** wall median with 4,575 quads (quad ratio 1.0000), **898** edge loops, **526** boundary edges, 23.8 deg field alignment; target-edge **948.1 ms**; fixed-pattern field retopo: T-shirt 475 loops, panel 96, ensemble 607. Full tables in [docs/PERFORMANCE.md](docs/PERFORMANCE.md) and `docs/benchmarks/v2.1.0*.{json,md}`. SVG/DXF import of notch/seam-allowance metadata is still open.
- **Offline AI workflow, target-edge retopo, UV overlap check, and baked fabric textures (v2.0.0):** `generate.rs` runs prompt/spec/sketch -> pattern -> sew -> avatar fit loop -> target-edge quad retopo -> seam-aware UV with a real island-overlap report -> fabric-paint texture -> textured OBJ/FBX/glTF/GLB, fully local and deterministic. `muslin generate` and `muslin generate-sketch` write 14 files; MCP adds `generate_garment`, `generate_from_sketch`, `retopologize_mesh`, `unwrap_uv`, `bake_fabric_texture`, and `export_textured_mesh` (64 tools). The AI Studio editor workspace (`--mode ai`) shows eight real step previews and a 3D retopo quad overlay in Primer light/dark. Measured on `k11fifbu5e` (release CLI): default prompt workflow **5,399.2 ms** wall median (3 runs), lean prompt workflow **787.5 ms** (10 runs), lean sketch front+back workflow **110.8 ms** (10 runs); full tables in [docs/PERFORMANCE.md](docs/PERFORMANCE.md). See [docs/AI.md](docs/AI.md) for the honest procedural limits.

- **Six-size grading with a real measurement table and graded nests (v1.9.0):** `crates/muslin-core/src/grading.rs` adds `GradeSize { Xs, S, M, L, Xl, Xxl }`, `GradeMeasurements`, `SizeMeasurementRow`, `measurement_table()`, `measurements_for(size)`, `GradingRule`, `grading_rules(base)`, `grading_rule(base, target)`, `grade_in_place`, `grade_pattern(pattern, base, target)`, and `grade_nest(pattern, base, sizes, spacing_mm)`. Table in cm: XS 82/64/88/38/39, S 88/70/94/39.5/40, M 94/76/100/41/41, L 102/84/108/43/42, XL 110/92/116/45/43, XXL 118/100/124/47/44 (bust, waist, hip, shoulder, back length). A rule scales X by the bust ratio and Y by the back-length ratio about each piece's bounding-box centre, and scales outlines, internal lines, darts, pins, tacks, pleats, trims, and buttonholes with their piece. `grade_nest` lays one copy per size side by side with `@{size}` ids and `[SIZE]` names and remaps every reference. Editor Grading panel shows the table, base size, nest gap, Show graded nest, Grade to size, and Export all sizes (12 SVG/DXF files, one pair per size); CLI `grade table|rules|apply|nest`; MCP `grade_table`, `grade_rules`, `grade_pattern`. Measured on `k11fifbu5e` (release CLI, median of 10 runs): grade M -> XXL **4.440 ms** (4.102-5.491 ms), six-size nest **5.544 ms** (5.456-7.642 ms).
- **Full dart and pleat editing (v1.9.0):** new core edits `move_dart` (dx/dy), `resize_dart` (intake and/or length), `remove_dart`, `move_pleat`, `resize_pleat` (width/depth), `set_pleat_spacing`, and `set_pleat_fold`. `Pleat` gains `spacing_mm` (pitch for repeated pleats; 0 uses width) and `fold_direction` (+1/-1 knife fold side; box folds both sides), validated and scaled by auto-fit; the mesher builds repeated pleats at the pitch and mirrors knife pleats for -1, with default output unchanged. Editor adds Place dart, Intake/Length DragValues, Move X/Y, Rotate, Delete, and per-pleat Width/Depth/Spacing/Move X/fold kind/side controls; Add pleat modal has spacing and fold side. Edits call the live worker simulation, update the 2D canvas and 3D viewport, are undoable, persist in `.muslin` (schema `1`, serde defaults), and export to SVG/DXF. CLI `move-dart`, `resize-dart`, `remove-dart`, `move-pleat`, `resize-pleat`, `set-pleat-spacing`, `set-pleat-fold`, plus `--spacing`/`--fold-direction` on `add-pleat`; MCP `edit_piece` actions `move_dart`, `resize_dart`, `remove_dart`, `move_pleat`, `resize_pleat`, `set_pleat_spacing`, `set_pleat_fold`.
- **Real BVH and ASCII FBX motion capture import, retime, rig retarget, and clip blend (v1.9.0):** `crates/muslin-core/src/motion.rs` adds `MotionClip`, `MotionJointTrack`, `MotionRetime`, `import_bvh_motion`, `import_fbx_motion`, `import_motion_file`, `retime_motion_clip`, `blend_motion_clips`, `motion_joint_mapping`, `retarget_motion_to_rig`, `blend_rig_clips`, `write_motion_clip`, and `load_motion_clip`. Samples `examples/motion/walk.bvh` (13 joints, 31 frames, 30 fps) and `examples/motion/wave.fbx` (ASCII FBX 7.4 animation curves, 13 models, 31 frames, 30 fps) parse with real channel data. Joint names map to the generated 13-joint rig (hips/pelvis -> root, arms/legs/lower limbs by name); retime applies speed, start offset, optional duration, and sample FPS; blend matches joints by normalized name with quaternion slerp. Editor Motion capture panel imports a clip, retimes, applies it to the rig, blends two clips by weight, and the existing timeline transport plays/scrubs the selected clip. CLI `import-motion`, `retime-motion`, `blend-motion`, `retarget-motion`; MCP `import_motion`, `retime_motion`, `blend_motion`, `apply_motion_to_rig`. Measured on `k11fifbu5e` (release CLI, median of 10 runs): BVH import **2.652 ms**, FBX import **3.229 ms**, retime **2.902 ms**, blend **4.057 ms**, retarget onto the T-shirt rig result **14.596 ms**.
- **SVG and ASCII DXF pattern export with round-trip (v1.9.0):** `crates/muslin-core/src/pattern_export.rs` adds `export_pattern_svg`, `export_pattern_dxf`, and `write_pattern_file`. Exports draw outlines, seams, internal lines, full darts, and pleats as ordinary vector geometry and embed the full pattern as metadata; `import_pattern_str` restores pieces, seams, internal lines, darts, pleats, and sewing exactly. CLI `export-pattern`; MCP `export_pattern`; measured on `k11fifbu5e` (release CLI, median of 10 runs): SVG **4.859 ms**, DXF **5.872 ms** for the ensemble (5 pieces, 6 pleats, 8 darts; 41,309-byte SVG).
- **v1.8.0 rows now closed (v1.9.0):** grading is built (v1.8 had no grading), dart and pleat manipulation is complete in UI/CLI/MCP with live updates (v1.8 only had intake and +/-5 degree rotate), real motion-capture clips load and retime onto the rig (v1.8 only had procedural walk/turn), and patterns export to SVG/DXF with darts and pleats restored (v1.8 only imported). Still open: binary FBX, notches and seam-allowance parsing, curved internal cut shapes, hardware-mouse/window-manager checks, signed/notarised macOS builds, and collaboration/cloud/plugins. See [ROADMAP.md](docs/ROADMAP.md#v190---grading-dart-and-pleat-editing-motion-import-and-pattern-export-shipped-2026-12-22) and [releases/v1.9.0.md](docs/releases/v1.9.0.md).
- **Full-quality UI (v1.9.0):** Grading, Dart and pleat, and Motion capture panels use Primer tokens light/dark and existing Octicon SVGs only (no typed glyphs or emoji), above the fold at 1440 x 900. New `--ui-demo grading|dart-pleat|motion-import` states captured six 1440 x 900 screenshots in `assets/showcase/v19-*.png`, inspected in both themes.

## What works in v1.8.0

- **Real SVG and DXF pattern import (v1.8.0):** `crates/muslin-core/src/pattern_import.rs` adds `import_pattern_file`/`import_pattern_str`, `PatternImportOptions { scale, layer, sew_matching_edges }`, and `PatternImportReport`. SVG reads paths, polygons/polylines, lines, circles, and rects with mm user units from the viewBox width; DXF reads ASCII lines, circles, and closed lwpolylines with `$INSUNITS` conversion. Pieces become validated blocks with outlines, grain lines, and closed holes stored as `InternalLineKind::Hole` internal cut lines (closed and simple, drawn in the app, not cut out of the mesh). Matching piece edges within 0.5 mm become seam lines and ordinary v1.7 arbitrary sewing relations; imported pieces survive a drape. Samples `examples/patterns/muslin_sample_tee.svg` and `.dxf` each hold 2 pieces, 1 hole, 2 grain lines, and yield 2 sewing relations. Editor top-bar upload Octicon opens the Pattern import dialog; CLI `muslin import-pattern`; MCP `import_pattern`. Measured on `k11fifbu5e` (release CLI, median of 10 runs): SVG **0.069 ms** (0.062-0.088 ms), DXF **0.048 ms** (0.045-0.081 ms); process wall median 1.70 ms / 1.48 ms.
- **Layered garments with per-layer fabric and pressure (v1.8.0):** `SimConfig.layer_settings: Vec<LayerSetting { layer, fabric, pressure_scale }>`; `pressure_scale` is 0..=2, per-layer fabric overrides the default (piece fabrics take precedence), and pressure applies `pressure_pa * pressure_scale`. Cross-layer collision keeps layers apart through a full drape. Editor Layer stack panel at the top of the inspector (per-layer pill, fabric combo, pressure DragValue, Body motion, Cycles); CLI `simulate --layer-fabric LAYER=FABRIC` and `--layer-pressure LAYER=SCALE`; MCP `run_simulation.layer_settings`. Measured on `k11fifbu5e` (release, 5-run medians): `pressure_layers_1` **72.7 ms** (772 particles), `pressure_layers_2` **146.9 ms** (1544 particles, 2.02x single), `pressure_layers_3` **218.0 ms** (2316 particles, 3.00x single).
- **Walk and turn body motion (v1.8.0):** `BodyMotion { None, Walk, Turn }` and `body_motion_cycles`; step-wise procedural rig transforms (walk limb swings, turn yaw sweep ±0.85 rad) require `avatar = true` and no imported avatar. Captured frames follow the body through the cycle and stay sewn. Editor Body motion/Cycles controls plus timeline Loop playback and speed cycle 0.5x/1x/2x; CLI `simulate --body-motion walk|turn --motion-cycles N`; MCP `run_simulation.body_motion`/`body_motion_cycles`. On `k11fifbu5e` (release, 45 steps, spacing 40, substeps 1, iterations 8): frames at steps 0/15/30/45, motion steps 1..=45 one cycle; final max stitch gap still 0.53 mm, walk 0.65 mm, turn 3.80 mm; peak centroid displacement walk 1.48 mm, turn 6.67 mm; bench 45-step scenes 5-run medians `motion_still_45` **52.4 ms**, `motion_walk_45` **52.4 ms**, `motion_turn_45` **52.9 ms** (585 particles).
- **Compact spatial-hash self-collision broad phase (v1.8.0):** packed `u64` cell keys in an open-addressed table map to contiguous particle buckets in `SelfCollisionScratch`; ascending particle order preserves the original pair visitation order and output. Before/after on fixed scene `pressure_layers_3` on the same VM `k11fifbu5e`: legacy HashMap grid **223.5 ms** wall median (3 runs) vs compact spatial hash **218.0 ms** (5 runs), **-5.5 ms (-2.5%)**. All four reference scene hashes are unchanged (`3ab2837072a18f9a`, `70f381628236a3d7`, `2ece042284727d65`, `e97757c3dc0e5c79`). No general speedup is claimed.
- **Live window check and UI (v1.8.0):** a real release `muslin-editor` window ran under Xvfb with llvmpipe Vulkan on `k11fifbu5e` and was driven with xdotool: clicked the top-bar upload Octicon, typed the DXF path with ctrl+a, clicked Import, changed L1 fabric via combo, dragged L0 pressure 1.00x to 2.00x, selected Walk cycle, and clicked speed 2.0x, loop, and play. New `--ui-demo pattern|layer-stack|motion` states work headless and live; screenshots in both themes and live captures are listed in the showcase above. All new controls use Primer tokens light/dark and existing Octicon SVGs only, above the fold at 1440 x 900.
- **Rigid trim bodies and per-tooth zipper (v1.7.0):** `TrimBodySpec`/`TrimBodyKind` generate rigid button bodies, zipper sliders, and pulls bound to cloth triangles; the solver integrates each body with gravity, a tether spring to its bound points, triangle collision and friction against cloth, and push-out on nearby cloth particles (reported as `trim_body_count`, `trim_body_collision_count`, `contacts_solved`). Zipper mesh now generates every tooth with per-tooth open/side state; `ResultTrim.teeth` reports each tooth and slider travel, opening follows the slider position tooth by tooth, and `ResultZipperTooth`/`ResultTrimBody` are public result fields. Editor Trim panel shows zipper open/tooth counts, slider, rigid trim body counts and contacts; result summary and validation cover the new fields.
- **Arbitrary seam sewing (v1.7.0):** `sew_seams(pattern, piece_a, seam_a, piece_b, seam_b, name, reverse_b)` sews any seam line to any other seam line on any piece (including two seams on the same piece) regardless of sleeve/armhole/side/shoulder roles; `unsew_seams` removes a relation; `list_sewing` lists every relation with both seam lines, stage, timing, and whether both seams exist. Sewn seams survive a drape, leave the pattern unchanged on failure, and are exposed in the editor Blocks panel (Seam A / Seam B combos, Sew seams, list with unsew), CLI `sew-seams`/`unsew-seams`/`list-sewing`, and MCP `sew_seams`/`unsew_seams`/`list_sewing`.
- **Rig editor (v1.7.0):** `rig.rs` adds `add_joint`, `remove_joint`, `move_joint`, `rename_joint`, `set_joint_parent`, `add_ik_handle`, `solve_ik_handle` (CCD), `apply_ik_handle`, and `retarget_clip`, plus `RigData.ik_handles` (serde default) and validation. Removing a joint remaps skin weights, clip tracks, and IK handles, and skin joint indices stay `0..n` in order for glTF validity. Editor Rig panel edits joints, IK handles, retargets clips, and exports GLB/rig JSON; CLI `rig list|add-joint|remove-joint|move-joint|rename-joint|set-parent|add-ik|solve-ik|retarget` and `export-rig`; MCP `edit_rig`, `retarget_rig`, `export_rig`. Exported GLB checked with Khronos glTF-Validator 2.0.0-dev.3.10: 0 errors, 0 warnings (4 infos, 9 hints; `animationCount: 4`, `hasSkins: true`).
- **Live window check (v1.7.0):** a real `muslin-editor` window ran under Xvfb on `rqsekr2v1k` with llvmpipe Vulkan and was driven with xdotool: typed a trim name, dragged the spacing control and zipper slider, opened and selected Material/Piece combos, added a trim, opened Seam A/Seam B combos and sewed a relation, typed a joint name, dragged a joint coordinate, opened the joint combo, added/solved an IK handle, and retargeted a clip. Captures are in `assets/showcase/v17-live-*.png`; see release notes for the exact recipe.
- **Measured cost (v1.7.0, release build, host `rqsekr2v1k`, 2 logical CPUs, AMD Ryzen 7 3800X):** `ensemble_trims_avatar_60` **612.0 ms wall / 610.0 ms CPU / 8.5 MiB peak RSS** (median of 3 runs), against the v1.6.0 baseline **450.7 ms / 450.0 ms / 8.8 MiB** measured on the same VM and scene. The difference is +161.3 ms wall (+35.8%) for rigid trim bodies and per-tooth zippers. Other v1.7.0 scenes: `tshirt_avatar_60` 181.4 ms / 8.3 MiB, `layered_outfit_avatar_40` 152.6 ms / 8.5 MiB, `stack_three_layer_flat_60` 62.0 ms / 8.5 MiB. Report: `docs/benchmarks/v1.7.0.json`.
- **Trim physics and closures (v1.6.0):** buttons and zippers carry collider volumes (`TrimCollider::Sphere`/`Capsule`) that project non-owning cloth particles out, so trims no longer pass through cloth. Pattern pieces hold `Buttonhole { id, name, piece, at, angle_deg, length_mm }`; a button trim links to a hole and fastens/unfastens through it (projected closure excluded from self-collision). A zipper has `open_fraction`; open stations get an open rest gap (`0.65 * size_mm`) and change garment shape in simulation, viewport, renders, exports, and result JSON (`buttonholes[]`, trim closure fields, and summary counts). Editor Trim panel adds Buttonholes controls, hole list with Fasten/Unfasten, and zipper open slider. CLI `add-buttonhole`, `list-buttonholes`, `remove-buttonhole`, `fasten-button`, `unfasten-button`, `set-zipper`; MCP `add_buttonhole`, `list_buttonholes`, `remove_buttonhole`, `fasten_button`, `unfasten_button`, `set_zipper`.
- **Blocks that sew (v1.6.0):** `sew_block(pattern, piece_id, target)` and `unsew_block` connect block seams at seam lines; a sleeve block maps `cap_front`/`cap_back` to the front/back armholes and underarms pair; generic blocks pair side/shoulder seams. Darts and seam lines stay editable and failure leaves the pattern unchanged. The `ensemble` template now includes a sleeve block with three sleeve relations and five buttonholes (front buttons fastened through `placket-hole-1`). Editor Blocks panel Sew block/Unsew block; CLI `sew-block`, `unsew-block`; MCP `sew_block`, `unsew_block`.
- **Rigging and animation export (v1.6.0):** `rig.rs` fits a generated 13-joint humanoid skeleton to the garment bounds, computes two-nearest-joint inverse-square skin weights, and bakes `walk` and `turn` clips on solver frame times. glTF/GLB export writes `JOINTS_0`/`WEIGHTS_0`, joint nodes, a skin with inverse bind matrices, and `cloth_baked`/`walk`/`turn` animations; Khronos glTF-Validator reports 0 errors and 0 warnings. `simulate --rig-animation`, `export-rig`, MCP `run_simulation.rig_animation`/`rig`, and the export modal rig checkbox expose it.
- **Benchmark harness with memory (v1.6.0):** `muslin bench --runs N --json PATH --markdown PATH [--json-stdout]` runs four fixed scenes and records wall time, CPU time (`/proc/self/stat`), peak RSS (`/proc/self/status` VmHWM), hostname, CPU count/model, per-run arrays, medians, and determinism hashes. First report: `docs/benchmarks/v1.6.0.json`.
- **Trim and hardware (v1.5.0):** `Pattern.trims` stores `Trim { id, name, piece, kind: button|zipper|piping, attachment: seam|internal_line, spacing_mm, size_mm, offset_mm, start_mm, material }`. Geometry builders in `muslin-core::trims` create a button with disc, shank, and crossed thread bars; a zipper with two tape strips, alternating teeth, slider, and pull; and an 8-sided rounded piping tube with caps. Each trim vertex binds to the nearest cloth triangle with barycentric weights and a local frame offset, so trims follow the cloth drape without a separate rigid-body solver. The 3D viewport, PNG renders, OBJ/FBX/glTF/GLB exports include trim bodies plus a `trim_thread` accent material. Editor: Trim panel (type picker, piece and edge selection, spacing, size, offset, start, material, add, list, offset move, remove). CLI: `add-trim`, `list-trims`, `move-trim`, `remove-trim`. MCP: `add_trim`, `list_trims`, `move_trim`, `remove_trim`. Validation checks ids, ranges, and that the piece and seam or internal line exist.
- **Garment blocks (v1.5.0):** `muslin-core::blocks` ships bodice, sleeve, and skirt blocks in sizes XS, S, M, L, and XL (15 blocks). Bodice front and back have a curved neckline and armholes, shoulder and side seams, waist darts, and grainlines; the sleeve has cap curves, underarm seams, hem, and grainline; the skirt has side seams, waist darts, and hem. Inserting a block adds normal editable pieces (rename, move points, edit seams and darts like any piece). Editor: Blocks panel (kind, size cards, measurement preview, Insert block). CLI: `blocks list`, `blocks show`, `add-block`. MCP: `list_blocks`, `insert_block`.
- **Knife and box pleats with count (v1.5.0):** `Pleat` gains `kind: knife|box` and `count` (1..=64). Count repeats parallel pleats at the width pitch; knife folds to one side of the fold line and box spreads and lifts on both sides. The mesher writes offsets, lifts, and crease pairs for both kinds; the solver enforces them. Editor Add pleat modal and pleat rows show kind and count; CLI `add-pleat --kind knife|box --count N`; MCP `edit_piece add_pleat` accepts `pleat_kind` and `pleat_count`; batch `add_pleat kind=... count=...`.
- **New `ensemble` template:** size-M bodice and skirt blocks as a shirt and pleated skirt on the avatar, with sewn side and shoulder seams, box and knife pleats, waist tacks, a centre-front zipper, four placket buttons, and neckline piping. Available as CLI/MCP template `ensemble`, editor `--ui-demo trim` / `--ui-demo blocks`, and showcase renders.

- **Full darts (v1.3.0):** `DartSpec { apex, leg_a, leg_b }` on an internal line of kind `dart`, with derived mouth centre, intake (mm), and length, and validation of zero intake/degenerate legs. The mesher closes the wedge between the legs in the rest shape and adds lift plus crease pairs; the solver uses those crease constraints. Editor: the Dart tool creates a full dart on drag, canvas handles drag the apex and both legs, and the selected piece inspector edits intake and rotates ±5°. CLI: `add-dart`, `set-dart`, `rotate-dart`, `transfer-dart`. MCP: `edit_piece` actions `add_dart`, `set_dart`, `rotate_dart`, `transfer_dart`. Legacy straight `dart` internal lines keep the old fold behaviour.
- **All-quad retopology (v1.3.0):** default retopo OBJ is a true quad mesh with three quads per source triangle from one linear Catmull-Clark step, UVs interpolated from the seam-aware layout, smooth quad normals, `quad_only: true`, and zero leftover triangles. Optional QEM budget (`--retopo-quads`, MCP `retopo_quads`, editor export modal Quad budget) decimates seam-preserving before subdivision; the budget is a target and seam constraints can keep the actual count above it (always reported). The v1.2 QEM decimation and uniform remesh tools remain.
- **Explicit sewing, pin, and tack release timing (v1.3.0):** each sewing relation can set `start_step` and `release_step` (1-based, release > start) to override its stage schedule and release a stitch again; each pin group and tack has a `release_step` that frees it at that step. Pins are held until their release step, and released pins and tacks no longer constrain the cloth. The timeline draws green ticks for sewing starts and amber ticks for seam, pin, and tack releases, with a cue count in the frame readout. Timing is saved in the `.muslin` project (schema `1`, serde defaults keep older files valid). Editor: Start/Release fields in the Add sewing form and a selected-relation timing editor with Clear. CLI: `add-sewing --start-step --release-step`, `set-sewing-timing`, `set-pin-release`, `set-tack-release`; MCP: `add_sewing` timing args, `set_sewing_timing`, and `edit_piece` actions `set_pin_release`, `set_tack_release`, `add_tack` `release_step`; batch `add_sewing` accepts the timing options.
- **OBJ material sidecars and texture maps (v1.3.0):** OBJ exports write `<stem>.mtl` plus generated 64 x 64 diffuse and roughness PNG maps (`<stem>_fabric_<name>_diffuse.png`, `<stem>_fabric_<name>_roughness.png`) beside the OBJ and add `mtllib`. The `.mtl` has one `newmtl fabric_<name>` per fabric with `Kd`, `Ks`, `Ns`, `d`, `Pr` factors plus `map_Kd` and `map_Pr` texture paths. Open the pair in a DCC: in **Blender** use File > Import > Wavefront (.obj) and choose `<stem>.obj` (the `.mtl` and PNG maps load from the same folder); in **Autodesk Maya** use File > Import > Wavefront (OBJ), select `<stem>.obj`, and keep material import enabled. OBJ import still does not read `.mtl`.
- **GitHub Primer UI (v1.2.0):** `crates/muslin-app/src/primer.rs` carries the real `@primer/primitives` 11.10.1 light and dark palettes, type scale, 4 px spacing scale, radii, control sizes, Primer visuals for egui built-ins, and custom Primer widgets (icon button, action/primary/danger button, checkbox with octicon check, slider, segmented control, status pill, section label, mark). Every panel, menu, button, input, list, table, tab, toggle, slider, dialog, and modal is restyled: top bar and file actions, 2D pattern canvas chrome and seam labels, 3D viewport toolbar and overlays, left tool rail, sewing list, layers and piece panel, fit readout, design assistant, export modal, pattern library, Save As, validation banner, dirty prompt, settings, timeline, and status bar. The Theme setting follows the system by default and offers System/Light/Dark in Settings; CLI `--theme system|light|dark` overrides for one run. Icons are 38 unmodified `@primer/octicons` 19.44.0 SVGs in `crates/muslin-app/assets/octicons/`, parsed from their real paths and rasterised to cached alpha textures tinted with the active theme. New `--ui-demo settings` and `--ui-demo physics` states capture the theme control and the lower inspector. Real windowed captures in both modes are in the showcase above.
- **Sewing order:** every sewing relation has a stage (0 = sewn first, up to 999). Stage 0 is held from step 1; stage k starts at step `1 + ceil(ramp * k / (max_stage + 1))`, where `ramp` is the step count or `--sewing-ramp-steps`. Editor: Stage field in the Add sewing modal, `stage N` on every sewing row, Stage −/+ controls for the selected relation; v1.3.0 adds explicit start/release step timing (above). CLI: `add-sewing --stage N`, `set-sewing-stage --id ID --stage N`, `simulate --sewing-ramp-steps N`. MCP: `add_sewing` `stage`, `set_sewing_stage`, `run_simulation` `sewing_ramp_steps`. Batch: `add_sewing ... stage=N`, `set_sewing_stage`, `simulate ... sewing_ramp_steps=N`. All-zero stages keep v1.0.0 behaviour bit-identical; the summary records `sewing_max_stage` and `sewing_ramp_steps`.
- **Auto-fit for any pattern:** the editor **Auto-fit pattern** button runs the fit loop in a worker (baseline plus up to 2 candidates, keeps the best fit score, applies the best pattern through undo, refreshes fit metrics and reports the kept iteration and score). CLI `auto-fit` writes the best pattern, result, and fit report; MCP `auto_fit_pattern` commits the best pattern and result. Width ease is uniform about X = 0 and length scales about the Y origin; pins, tacks, internal lines, and pleats transform with the pattern. It is uniform resizing, not point-level tailoring, and uses the same heuristic fit score as the design flow.
- **Core loop without JSON:** draft a T-shirt from a template, edit curves, points, internal lines, seams, pieces, layers, tacks, pleats, and sewing, set sewing stages, validate, save/open the pattern library, set avatar measurements and pose, simulate with staged sewing, review fit, auto-fit, switch materials, render, retopo/decimate, and export through the CLI, batch, MCP, and the headless editor UI. Run `./scripts/core-loop.sh`; recorded output is in [docs/CORE_LOOP.md](docs/CORE_LOOP.md).
- **Task matrix and gap list:** [docs/MATRIX.md](docs/MATRIX.md) lists 51 core-loop tasks with status (**51 yes, 0 partial, 0 no**), UI/CLI/MCP paths, evidence, and Marvelous Designer comparison notes. The gap list is empty.
- **Editor additions:** validation banner and red piece/segment highlight (ring and alert icon for zero-length segments), unsaved-changes prompt on New/Open/close, mm rulers and 5 mm snapping (`N`), pattern library and Save As with "Save to library", piece delete/rename/layer controls, segment Line/Cubic toggle, cubic handle dragging, internal line list with delete, remove sewing, fit readout (fit score, fit ok, body penetration, silhouette coverage), FBX in the export modal, and new `--ui-demo` states `validation`, `library`, `save-as`, `dirty`.
- **CLI, batch, and MCP parity:** `validate`, `remove-sewing`, `library list|save|open|remove`; batch `validate`, `library`, and all pattern edit commands plus avatar measurements/pose blend/per-piece fabrics/pressure mode/solver and `no_avatar`/`no_floor`; MCP had 25 tools at v1.0.0; v1.1.0 added `set_sewing_stage` and `auto_fit_pattern` (27), and v1.3.0 adds `set_sewing_timing` (28).
- **All v0.7.0 features remain:** seam-aware UVs, QEM decimation/uniform remesh, ASCII FBX export/import, per-fabric glTF materials, Blender 4.2.9 load check, and the v0.6.0 3D studio, v0.5.0 solver hardening, v0.4.0 design assistant, and v0.3.0 physics.

### v0.5.0 editor depth

- **Editor depth** (all headless-testable):
  - **Seam-length mismatch hints:** the 2D canvas shows both seam lengths and the signed difference for every mapped pair while editing, with a 2% warning tolerance; mismatched seams and sewing rows change colour, and the inspector lists all pair lengths and mismatches. Labels are hidden when the canvas is narrower than 700 px (studio split) to avoid overlap; full 2D mode shows them.
  - **Custom avatar measurements and pose blending:** height, chest, waist, and hip in centimetres override the S/M/L preset, with a reset button; pose blending interpolates From/To poses with a 0.0-1.0 slider and readout. Both affect the wrap, collision body, and 3D mannequin.
  - **Per-piece fabric overrides:** override the top-level fabric per piece in the physics inspector, CLI, MCP, or scene config; unknown piece ids are rejected.
  - **Multi-format export:** the Export modal writes triangle OBJ, retopo OBJ, glTF, GLB, frame sequences, or animation cache using the same writers as CLI/MCP. Headless flags `--export-format` and `--export-out` make it testable without a display.
  - **Drag-edited tacks and pleats:** tack anchor/target/line handles and pleat start/end handles draw on the 2D canvas and drag with the pointer, recording edits in undo/redo history.
- **Solver hardening and evaluation:**
  - **Implicit pressure:** `--pressure-mode implicit` applies an implicit CFL-capped normal-velocity update so high pressure on light fabric stays bounded; direct pressure remains the default and unchanged.
  - **Wind fix:** backward-Euler wind drag keeps light silk stable at high wind; high-wind runaway and collision-grid overflow at extreme coordinates are fixed, and body collision ellipsoids are kept inside the wrap radius.
  - **Regression scene pack:** 8 scenes in `examples/regression/` cover cotton T-shirt, layered wool T-pose, pleated skirt denim, high-wind silk, high-pressure organza implicit, stretchy knit with custom measurements/pose blend, fast/tight silk, and layered per-piece fabric. `muslin regression` checks determinism (FNV-1a 64 hash over nanometre-quantised final positions and counts) and stability bounds over repeated runs.
  - **XPBD evaluated:** optional `--solver xpbd` with compliance and Lagrange multipliers; on the 8-scene pack it was deterministic and stable but about 10% slower overall with higher mean stretch on 6 of 8 scenes, so PBD stays the default (raw numbers in [docs/PERFORMANCE.md](docs/PERFORMANCE.md)).
  - **Tunnelling/stress tests:** fast/tight silk wind and body-penetration checks, plus config parsing/validation tests.

- **Design assistant** (`muslin-core::design`, `sketch`, `sewing`, `fit`, `patch`, `pipeline`):
  - **Prompt to pattern:** deterministic grammar with synonyms for garment type (T-shirt, shirt, dress A-line/fitted, skirt straight/A-line/pleated, trousers, hoodie, jacket, coat), length, fit, sleeves, neckline, collar, pleats, fabric, and colour. It prints what it understood (prompt/inferred/spec per field), assumptions, and unrecognised words; prompts without a supported garment are rejected. Structured garment specs can be passed instead through CLI `--spec` or MCP `design_from_spec`.
  - **Sketch to pattern:** SVG paths/shapes and PNG rasters (built-in decoder, threshold + Sobel edge detection, contour following, simplification, cubic Bezier fitting) become a closed validated piece scaled to 560 mm by default, with a mirrored back piece and sewing proposal. Samples: `examples/sketch-dress.svg` and `examples/sketch-dress.png`. How to draw one: [docs/AI.md](docs/AI.md).
  - **Review gate and sewing plan:** label/side/length seam matching with armhole-cap, side, shoulder, underarm, outseam and leg-tube rules, a length-mismatch report, unpaired seams and open edges listed separately. CLI previews by default and requires `--accept`/`--apply`; the editor shows a Design assistant draft panel with **Accept and simulate**, **Edit first**, and **Discard**; MCP keeps drafts separate until `accept_design`.
  - **Validation and repair:** every draft, accepted pattern, and iteration candidate runs core validation; invalid pieces or references are dropped and recorded, never emitted.
  - **Simulate, critique, retry:** measures cloth strain (mean/max), body penetration and gap, same-piece collision pairs, stitch gap, ground contact, and silhouette coverage; scores 0-100; adjusts ease (0..420 mm) and length scale (0.75..1.35) with a recorded reason; default 2 retries (max 4), keeps the best score (ties keep the earlier run), and records every iteration. Fit scoring is a transparent heuristic, not a tailoring standard.
  - **End to end:** `muslin design-to-mesh` / MCP `simulate_design` + `export_mesh` / the editor panel produce validated pattern, simulation, report, SVG preview, triangle OBJ, retopo OBJ with UVs, glTF, and GLB (plus animation cache with frames).
- **CLI, MCP, and editor parity:** v0.5.0 adds `muslin regression`, simulate flags for measurements/pose blend/per-piece fabric/pressure mode/solver, MCP `run_regression` (21 tools total) and matching `run_simulation` arguments, and editor/headless controls. v0.4.0 design tools (`muslin design`, `sketch`, `sewing-proposal`, `design-to-mesh`, 7 MCP tools, Design assistant panel) remain.
- **All v0.3.0 features remain:** spatial-hash self-collision with layer ordering and cloth friction, eight fabric presets, wind/gusts, pressure, tacks, pleats, solver-driven internal lines/darts, avatar S/M/L and four poses, glTF/GLB/OBJ-frame/animation-cache/retopo+UV exports, layered showcase, and the physics inspector (now extended by the v0.5.0 controls above).
- **Docs and examples:** [docs/AI.md](docs/AI.md) covers the v0.4.0 design assistant; [examples/README.md](examples/README.md) documents prompt, sketch, spec, regression, and editor-depth runs; `examples/pleated-skirt.muslin` and the `examples/regression/` pack are shipped; new v0.5.0 showcase images are in `assets/showcase/`.
- **Tests:** v0.5 adds implicit pressure, per-piece fabric, XPBD finiteness, fast/tight wind silt tunnelling/body checks, seam report, regression determinism, CLI/MCP measurement/pose/fabric/pressure/solver/regression tests, and app tests for export formats, tack/pleat drag edits, settings-to-config mapping, and all six exports; all earlier v0.1-v0.4 tests remain.

## What the assistant and UI cannot do in v1.9.0

- **Grading is proportional, not a factory rule book.** One rule per size scales the whole pattern about each piece's bounding-box centre (X by bust ratio, Y by back-length ratio); it does not move individual grade points, shoulder slopes, or dart tips independently, and it does not draft new pattern shapes per size. The measurement table is one consistent body chart in centimetres; it is not a regional standard.
- **Motion import is BVH and ASCII FBX animation only.** Binary FBX is rejected with a clear error. FBX Euler order XYZ only; animation curves are resampled onto a common key grid; retargeting maps source joint names to the generated 13-joint rig by name heuristics, not to arbitrary skeletons. Imported clips are rig clips for export and timeline preview; they do not drive cloth simulation or imported avatars.
- **Pattern SVG/DXF export carries Muslin metadata.** Other tools see ordinary vector geometry, but full round-trip (sewing, exact cubics, dart and pleat fields) depends on the embedded JSON metadata or Muslin's class/layer conventions. External files with notches or seam allowance are not parsed.
- **What remains open from v1.8.0:** layer settings and body motion stay app/sim settings, not `.muslin`; live input is headless and Xvfb-based, not a hardware-mouse or window-manager test; hardware GPU and macOS/Windows smoke checks remain open.

## What the assistant and UI cannot do in v1.8.0

- **Pattern import is simple geometry with greedy edge matching.** SVG accepts paths, polygons/polylines, lines, circles, and rects with mm user units from the viewBox width; DXF accepts ASCII lines, circles, and closed lwpolylines with `$INSUNITS` conversion. Holes are stored as closed `InternalLineKind::Hole` cut lines and drawn, not cut out of the cloth mesh. Matching edges become seam lines within 0.5 mm greedily; there is no grading, notches, or seam-allowance parsing.
- **Layer settings and body motion are simulation and app settings.** Per-layer fabric and pressure live in `SimConfig.layer_settings` and the editor settings, not in `.muslin`. Built-in walk/turn cycles are procedural transforms on the parametric rig and cannot drive an imported avatar. Motion tests use short 45-step runs and keep stitch gaps at millimetre scale (turn max 3.80 mm at the tested spacing).
- **Self-collision gain is small and scene-specific.** The compact spatial hash measured -5.5 ms (-2.5%) on `pressure_layers_3` with unchanged reference hashes; other scenes are within run-to-run noise.

## What the assistant and UI cannot do in v1.7.0
Say it plainly; use the CLI or MCP for what the UI lacks, and edit drafts before relying on them:

- **Trims are simplified rigid bodies, not full rigid-body dynamics.** Rigid trim bodies integrate gravity, a tether spring, triangle collision/friction, and cloth push-out per step; they do not use a full constraint solver, jointed cloth contacts, or per-tooth collision between adjacent teeth. Zipper opening is a per-tooth state driven by slider position, not a tearable zipper tape.
- **Rig editing acts on the generated rig and result JSON.** The Rig panel edits joints, IK handles, clips, and retargeting on the generated 13-joint skeleton; it does not paint skin weights, edit keyframes, create arbitrary skeletons, or retarget between unrelated skeletons without matching joint names. IK is CCD against handle targets, not a physics-based solver.
- **Live Xvfb input was tested through xdotool, not a hardware mouse or window manager.** The live check ran without a window manager; window focus was set explicitly with X11 calls. Menu/dialog keyboard navigation, multi-touch, drag-and-drop, and resizing were not exercised.

- **It is not a neural model or LLM.** It is a rule-based grammar plus parametric blocks; arbitrary prose is rejected or falls back to defaults with ignored words listed. It cannot invent new garment types.
- **The generated blocks are simple garment studies**, not tailored production patterns: no built-in dart drafting, grading, lining, closures, pockets, or fitted sleeve shaping (you can add full darts to any piece after the draft). The prompt skirt pools at the floor and the sketch dress wraps as a simple poncho-like block (see the showcase images).
- **Sketch tracing is geometric and single-contour.** It does not interpret sleeves, darts, seams, pockets, or multiple pieces; PNG needs a plain background and one dark silhouette/outline; the back piece is a mirror.
- **Sewing matching is a greedy label/side/length heuristic.** Arbitrary seam names are reported as unpaired, not guessed.
- **Fit critique is a heuristic.** The score weights and thresholds are not validated fit standards, the loop changes only ease and length, and the collision metric is a particle-pair proxy. On the tested prompt skirt it stops at 74.3/100 because mean strain is 2.14% against a 2% target.
- **The Design panel reviews a draft and relies on the canvas tools after Edit first**; there are no form editors for parsed spec fields.
- **Some physics controls remain narrower in the app than in the CLI/MCP:** wind direction is an azimuth slider (no vertical component or numeric vector), gust frequency is not in the UI, pressure piece selection is all or selected piece (not an arbitrary list), and frame exports use the frames captured by the app's simulation. Seam mismatch labels are hidden when the 2D canvas is narrower than 700 px; no multi-select or copy/paste.
- **Implicit pressure is a CFL-capped velocity update**, not a closed-volume gas model. Direct pressure is still the default and can destabilise high pressure on light fabric.
- **XPBD is an opt-in evaluation path** with one compliance mapping; PBD remains the default and is recommended. Regression hashes are deterministic on one machine/build, not a cross-architecture bit-equality guarantee. The fast/tight scene is a stress test, not continuous collision detection.
- **Retopology is linear, not field-aligned.** v1.3.0 writes all-quad output with an optional QEM quad budget, but it does not create edge loops, curvature-aligned quad flow, or a hard face-count guarantee; seam-pinned boundaries can keep the count above the budget. Seam-aware UVs, QEM decimation, and uniform remesh remain available at export, and glTF/GLB carry per-fabric PBR factors and sheen but no textures.
- **Windowed rendering is verified; live pointer interaction is not.** v1.2.0 captured the running editor window in both themes under Xvfb on llvmpipe, which proves the window opens, renders the full UI, and switches themes. v1.3.0 adds headless captures of the dart state, sewing timing with timeline cue markers, and retopo export modal in `assets/showcase/v13-*`, plus Rust tests for dart handle drags, edits, timing, pin/tack release, retopo, and MTL/PNG writing. A human has not clicked through pointer drags (including the new dart handles), typed into intake/timing fields, used keyboard shortcuts, clicked modal buttons, or clicked the Settings theme control in a live session. Settings persistence uses `~/.muslin/ui-theme` and was not tested through a real click in this VM.
- **Primer is a native port, with font stand-ins.** Primer React cannot be embedded in egui, so egui built-ins are styled through Primer visuals and the key components are custom widgets. egui cannot query OS font stacks; bundled Inter and JetBrains Mono stand in for Primer's Mona Sans/system sans and monospace stacks. The 3D viewport scene keeps the renderer's studio lighting and background in both themes; surrounding chrome, overlays, and canvas switch with the theme. The SVG software preview and 3D studio render output are not restyled.
- **The 3D studio materials are procedural shader patterns**, not scan-accurate textures or measured BRDFs; there is no HDRI/image-based lighting and no external texture assets. glTF/GLB and FBX export write material factors only; OBJ writes a `.mtl` sidecar with fabric colours, scalar factors, and generated procedural diffuse/roughness PNG maps (not measured scan textures).
- **FBX is ASCII 7.4 only.** Muslin writes and reads its documented ASCII subset (mesh, normals, UVs, per-piece groups, material factors); binary FBX, FBX animation/skinning/textures, and general FBX files are not supported. Blender 4.2.9 rejects ASCII FBX, so use glTF/GLB or OBJ for Blender.
- **Seam-aware UVs reduce mean distortion on the test scenes**, but max stretch can be higher than the legacy shelf layout on one island; `--uv-mode shelf` remains available. Decimation preserves seam edges exactly and keeps boundaries as boundaries, but boundary edge count can decrease and the requested triangle target is not guaranteed under seam/boundary constraints. glTF/GLB animation is omitted when decimation/remesh changes topology.
- **Camera presets are fixed bookmarks** (front/back/side/three-quarter); user-saved bookmarks are not implemented. Fit uses the last simulation result's cloth bounds. Turntable output is a PNG frame sequence, not a video/GIF encoder. Overlays are render-only and not exported; collision points are sampled from the final result.
- **Windowed camera dragging and live pointer/modal interaction were not manually tested** in the cloud VM; v1.2.0 verified windowed rendering under Xvfb, and interaction verification used headless screenshots with real UI state plus Rust tests of the settings/camera mapping. Performance numbers are wall times on one cloud VM with llvmpipe; no windowed FPS or hardware GPU claim is made.
- **Core-loop gaps:** there are no partial or `no` rows left in v1.3.0. Remaining limits: darts are straight and dart transfer is CLI/MCP only; retopology is linear and its budget can stay above target under seam constraints; **auto-fit is uniform resizing**, not point-level tailoring (cannot show fit pressure maps, and its score is the same heuristic as v0.4.0); **sewing** has stage scheduling plus explicit start/release steps, but no per-seam ramp or stitch tension control, and batch has no `set_sewing_timing` command. Live pointer interaction with the new dart handles/timing fields, Stage −/+ and Auto-fit controls was not tested in the cloud VM; window rendering was verified under Xvfb in v1.2.0. See [docs/MATRIX.md](docs/MATRIX.md).

## What the assistant and UI cannot do in v1.6.0

- **Trims collide by projection, not rigid bodies.** Each trim vertex follows one cloth triangle through barycentric weights and a local offset; button spheres and zipper capsules push non-owning cloth particles out with a 0.4 mm margin, but trims have no mass or collision response. Buttonholes and fastening project the button particle to the hole; zipper opening changes rest gap at open stations. Piping follows the sampled edge polyline. Trim material selects a fabric preset's rendered material; it does not change the cloth solver.
- **Blocks are simplified fixed charts and role-based sewing.** The 15 blocks use one fixed measurement chart per size (no grading rules, ease inputs, or custom measurements) and insert full front/back panels. `sew_block` maps sleeve cap/underarm seams to armholes/underarms or generic side/shoulder seams; it is not an arbitrary seam-pairing editor. The `ensemble` template includes a sleeve sewn into the armhole with three relations. Inserted blocks are normal pieces after insertion, so all existing edit tools apply.
- **Box and knife pleats are construction folds, not permanent press.** They add rest offsets, lifts, and crease constraints, so they open and relax with the solver; there is no steam/heat setting, tack stitches along the fold, or pleat-specific collision.
- **Rigging is generated and baked.** The 13-joint humanoid skeleton is fitted to garment bounds with two-joint inverse-square weights; `walk` and `turn` are baked clips. There is no rig editor, IK, retargeting, or manual skin painting, and rig export is omitted when the mesh is decimated/remeshed.
- **Benchmarks are one process on one VM.** `muslin bench` reports real measured wall/CPU/peak RSS with the VM hostname and CPU count; CPU ticks are 100 Hz quantized, peak RSS is a process high-water mark, and no hardware GPU or competitor comparison is claimed.
- **Live mouse interaction in this release** was checked with headless egui pointer events (Unfasten click, zipper slider drag, Sew block click) because the cloud VM has no X server, Xvfb, or xdotool; a live physical mouse session, combo popups, and typing were not exercised by hand.

## Quick start

Requirements: a stable Rust toolchain (tested with `rustc 1.100.1`). The core, CLI, and MCP server need no GPU or display. The editor and `render-3d` need a Vulkan-capable graphics stack; on Linux without a GPU, install Mesa's lavapipe (`mesa-vulkan-drivers`) and the Vulkan loader (`libvulkan1`). A desktop session also needs the usual X11 or Wayland libraries.

```sh
git clone https://github.com/opencodepers/muslin.git
cd muslin
cargo build --release --locked -p muslin-cli -p muslin-app
./target/release/muslin --version
./target/release/muslin-editor --help
```

Release archives for v1.8.0 are on the [Releases page](https://github.com/opencodepers/muslin/releases/tag/v1.8.0). They contain `muslin`, `muslin-editor`, `README.md`, `LICENSE`, and the `examples/` folder: `tshirt.muslin`, `layered.muslin`, `pleated-skirt.muslin`, `sketch-dress.svg`, `sketch-dress.png`, `pleated-skirt.spec.json`, `patterns/muslin_sample_tee.svg` and `.dxf`, and the `regression/` scene pack with its README.

### Primer UI and theme selection (v1.2.0)

```sh
# Choose a theme for one run; omit --theme to follow the OS, or use the saved Settings pick.
./target/release/muslin-editor --theme light
./target/release/muslin-editor --theme dark
./target/release/muslin-editor --screenshot dark.png --theme dark --width 1600 --height 1000 --ui-demo settings

# The saved preference lives in ~/.muslin/ui-theme (System, light, or dark).
# Settings -> Theme is a System / Light / Dark segmented control that applies immediately.
```

The token tables and component rules are in [docs/BRAND.md](docs/BRAND.md); the Xvfb capture recipe and new timings are in [docs/PERFORMANCE.md](docs/PERFORMANCE.md); decisions D-65 to D-67 are in [docs/DECISIONS.md](docs/DECISIONS.md).

### Sewing order and auto-fit from the CLI and editor (v1.1.0)

```sh
# Set sewing stages: body seams first (stage 0), then shoulders (stage 1), then sleeves (stage 2).
./target/release/muslin new tshirt.muslin --template tshirt
./target/release/muslin set-sewing-stage tshirt.muslin --id shoulder-left --stage 1
./target/release/muslin set-sewing-stage tshirt.muslin --id sleeve-right-underarm --stage 2
./target/release/muslin simulate tshirt.muslin --avatar --steps 120 --spacing 30 --sewing-ramp-steps 100 \
  --save-result staged.sim.json

# Auto-fit an existing pattern: baseline plus up to 2 resized candidates, keeps the best fit score.
./target/release/muslin auto-fit tshirt.muslin --max-iterations 2 --steps 80 --spacing 45 \
  --fabric cotton-poplin --output fitted.muslin --result fitted.sim.json --report fitted.report.json

# The same loop in batch, and the editor's real headless auto-fit state.
./target/release/muslin batch <<< 'new tshirt.muslin template=tshirt
set_sewing_stage id=shoulder-left stage=1
simulate avatar=true steps=60 spacing=40 sewing_ramp_steps=40'
./target/release/muslin-editor --pattern tshirt.muslin --mode studio --ui-demo auto-fit --steps 30 \
  --screenshot auto-fit.png
```

Fit is uniform width ease about X = 0 and length scaling about the Y origin; see [docs/AI.md](docs/AI.md) for the critique metrics and [docs/SPEC.md](docs/SPEC.md) section 18 for the stage activation formula.

### Core loop from the CLI and headless editor (v1.0.0)

```sh
# Run the whole loop: draft, edit, validate, library save/open, avatar + pose,
# simulate, retopo/decimate, render, batch, and headless editor states.
./scripts/core-loop.sh /tmp/muslin-core-loop

# Or drive it a step at a time.
./target/release/muslin new tshirt.muslin --template tshirt --name "Core loop tee"
./target/release/muslin set-segment tshirt.muslin --piece front --segment bottom --kind cubic
./target/release/muslin set-point tshirt.muslin --piece front --segment bottom --field c1 --x=-320 --y 40
./target/release/muslin validate tshirt.muslin
./target/release/muslin library save tshirt.muslin --name "Core loop tee"
./target/release/muslin library list
./target/release/muslin simulate tshirt.muslin --avatar --steps 20 --spacing 60 --iterations 6 \
  --height-cm 172 --chest-cm 92 --waist-cm 74 --hip-cm 98 --pose-blend a-pose:t-pose:0.2 \
  --piece-fabric front=denim --piece-fabric back=knit-jersey --pressure 10 --pressure-mode implicit \
  --save-result core.sim.json --obj core.obj --fbx core.fbx --glb core.glb --mesh-report core.report.json
./target/release/muslin export core.sim.json --obj-retopo core.retopo.obj --decimate 150
./target/release/muslin render-3d core.sim.json --png core.png --width 640 --height 800 \
  --camera-preset three-quarter --fabric denim --lighting studio --background clean
./target/release/muslin-editor --screenshot validation.png --mode 2d --pattern tshirt.muslin --ui-demo validation
```

Recorded output and the MCP path are in [docs/CORE_LOOP.md](docs/CORE_LOOP.md). The task matrix is in [docs/MATRIX.md](docs/MATRIX.md).

### Solver hardening and editor depth from the CLI (v0.5.0)

```sh
# Run the 8-scene regression pack twice per scene (deterministic hash + stability).
./target/release/muslin regression --dir examples/regression --runs 2

# Custom measurements, pose blend, implicit pressure, per-piece fabric, optional XPBD.
./target/release/muslin simulate examples/tshirt.muslin --avatar --fabric organza \
  --steps 40 --spacing 35 --iterations 8 --pressure 6000 --pressure-mode implicit \
  --height-cm 182 --chest-cm 104 --waist-cm 88 --hip-cm 106 \
  --pose-blend a-pose:t-pose:0.45 --summary measurements.json
./target/release/muslin simulate examples/layered.muslin --avatar --steps 30 --spacing 40 \
  --fabric wool --piece-fabric shirt_front=silk --piece-fabric shirt_back=silk \
  --piece-fabric skirt_front=denim --piece-fabric skirt_back=denim --solver xpbd

# Headless editor demos and multi-format export (no display server).
./target/release/muslin-editor --pattern examples/tshirt.muslin --mode 2d \
  --ui-demo mismatch --steps 10 --screenshot seam-mismatch.png
./target/release/muslin-editor --pattern examples/tshirt.muslin --mode studio \
  --ui-demo measurements --height-cm 182 --chest-cm 104 --waist-cm 88 --hip-cm 106 \
  --pose-blend a-pose:t-pose:0.45 --steps 20 --screenshot measurements.png
./target/release/muslin-editor --pattern examples/tshirt.muslin --mode 3d \
  --ui-demo export-dialog --steps 20 --screenshot export-dialog.png
./target/release/muslin-editor --pattern examples/tshirt.muslin --mode 2d --steps 8 \
  --export-format glb --export-out editor.glb --screenshot export-state.png
```

Implicit pressure is a CFL-capped velocity update (not a closed-volume gas law); see [docs/DECISIONS.md](docs/DECISIONS.md#d-41-implicit-pressure-is-a-velocity-limited-cfl-cap-not-a-gas-law). PBD stays the default after the XPBD evaluation; raw per-scene timings are in [docs/PERFORMANCE.md](docs/PERFORMANCE.md).

### 3D studio from the CLI (v0.6.0)

```sh
# Simulate the T-shirt, then render a clean studio showcase image.
./target/release/muslin simulate examples/tshirt.muslin --avatar --steps 120 \
  --spacing 30 --iterations 10 --fabric denim --save-result tshirt.sim.json
./target/release/muslin render-3d tshirt.sim.json --png studio-clean.png \
  --width 900 --height 900 --camera-preset three-quarter --lighting studio \
  --background clean --floor-style plain --fabric denim

# Material previews (procedural WGSL patterns; no image assets).
./target/release/muslin render-3d tshirt.sim.json --png material-leather.png \
  --width 700 --height 700 --camera-preset three-quarter --distance 2.1 \
  --target-y 1.15 --lighting studio --background clean --floor-style plain --fabric leather

# Inspection overlays: selection, seams, pins, tacks, collision, wireframe, measurements.
./target/release/muslin render-3d tshirt.sim.json --png overlays.png \
  --width 900 --height 900 --camera-preset front --overlay all --selected-piece 0

# Orthographic fit-to-garment and a 12-frame turntable.
./target/release/muslin render-3d tshirt.sim.json --png ortho.png \
  --camera-preset side --ortho --fit --lighting neutral --background neutral --floor-style plain
./target/release/muslin render-3d tshirt.sim.json --png turn.png \
  --width 700 --height 700 --camera-preset three-quarter --lighting studio \
  --background neutral --floor-style grid --turntable 12 --turntable-dir turn --turntable-prefix frame

# Headless editor studio state with all overlays and the Studio inspector visible.
./target/release/muslin-editor --pattern examples/tshirt.muslin --mode studio \
  --ui-demo studio-overlays --steps 30 --fabric denim --screenshot studio-panel.png
```

### Design from a prompt or sketch (v0.4.0)

```sh
# Preview what the offline design assistant understood; nothing is written.
./target/release/muslin design "pleated midi skirt in denim"

# Full flow with the default fit loop: prompt -> validated pattern -> sewing ->
# avatar simulation -> critique/retry -> retopo + UVs -> glTF/GLB/OBJ.
./target/release/muslin design-to-mesh "pleated midi skirt in denim" --out-dir skirt-flow --accept

# Same flow from the shipped PNG sketch or structured spec.
./target/release/muslin design-to-mesh --sketch examples/sketch-dress.png --out-dir dress-flow --accept
./target/release/muslin design-to-mesh --spec examples/pleated-skirt.spec.json --out-dir spec-flow --accept

# Review a draft manually and accept it as a pattern.
./target/release/muslin sketch examples/sketch-dress.svg -o dress.muslin --accept
./target/release/muslin sewing-proposal dress.muslin
```

Outputs land in the `--out-dir`: `pattern.muslin`, `result.json`, `report.json`, `preview.svg`, `mesh.obj`, `mesh-retopo.obj`, `mesh.gltf`, `mesh.glb` (and `animation.json` with `--frames`). No network or API key is used. See [docs/AI.md](docs/AI.md) for what it does and cannot do.

### Layered outfit showcase from the CLI

```sh
# Simulate the layered outfit with wind, jacket pressure, and frames, and write every export
./target/release/muslin simulate examples/layered.muslin --avatar \
  --steps 90 --spacing 35 --substeps 2 --iterations 8 \
  --fabric cotton-poplin --wind-speed 4 --wind-direction 1,0,0.2 \
  --pressure 25 --pressure-pieces jacket_front,jacket_back \
  --body-size m --body-pose a-pose --frames 15 \
  --save-result layered.sim.json --summary layered.summary.json \
  --obj-retopo layered.retopo.obj --gltf layered.gltf --glb layered.glb \
  --obj-frames frames --animation-cache layered.cache.json

# Render the wgpu viewport headlessly (no display server)
./target/release/muslin render-3d layered.sim.json --png layered.png \
  --width 1200 --height 1500 --yaw 26 --pitch 8

# Re-export any format later from the saved result
./target/release/muslin export layered.sim.json --glb layered.glb \
  --obj-retopo layered.retopo.obj --obj-frames-dir frames \
  --animation-cache layered.cache.json
```

### T-shirt on the avatar from the CLI

```sh
./target/release/muslin new tshirt.muslin --template tshirt
./target/release/muslin simulate tshirt.muslin --avatar --steps 240 --spacing 25 \
  --iterations 12 --save-result tshirt.sim.json --obj tshirt.obj
./target/release/muslin render-3d tshirt.sim.json --png tshirt.png \
  --width 1200 --height 1500 --yaw 24 --pitch 7 --distance 3.55
```

### Open the desktop app

```sh
./target/release/muslin-editor
./target/release/muslin-editor examples/layered.muslin
```

Headless screenshot path (no display server needed; runs the real UI code through offscreen wgpu):

```sh
./target/release/muslin-editor --screenshot editor.png --width 1600 --height 1000 --mode studio
./target/release/muslin-editor --screenshot design-draft.png --width 1600 --height 1000 --mode 2d \
  --design-prompt "pleated midi skirt in denim"
./target/release/muslin-editor --pattern examples/layered.muslin \
  --screenshot layered.png --width 1600 --height 1000 --mode studio --steps 90 \
  --fabric cotton-poplin --wind-speed 4 --wind-gust 2 --wind-direction 78 \
  --pressure 25 --pressure-pieces jacket_front,jacket_back --body-size m --body-pose a-pose
```

Full command and batch reference: [docs/CLI.md](docs/CLI.md).

## Built-in MCP server

`muslin mcp` starts a Model Context Protocol server on stdin/stdout. `--load <pattern.muslin>` preloads a pattern. Example client config:

```json
{
  "mcpServers": {
    "muslin": {
      "command": "/absolute/path/to/muslin",
      "args": ["mcp", "--load", "/absolute/path/to/pattern.muslin"]
    }
  }
}
```

Tools (50): `get_state`, `create_pattern`, `open_pattern`, `import_pattern`, `save_pattern`, `get_pattern`, `add_panel`, `edit_piece`, `add_trim`, `list_trims`, `move_trim`, `remove_trim`, `add_buttonhole`, `list_buttonholes`, `remove_buttonhole`, `fasten_button`, `unfasten_button`, `set_zipper`, `list_blocks`, `insert_block`, `sew_block`, `unsew_block`, `sew_seams`, `unsew_seams`, `list_sewing`, `edit_rig`, `retarget_rig`, `export_rig`, `add_sewing`, `remove_sewing`, `set_sewing_stage`, `set_sewing_timing`, `validate_pattern`, `pattern_library`, `run_simulation`, `auto_fit_pattern`, `export_obj`, `export_mesh`, `import_mesh`, `render_preview`, `render_viewport`, `design_from_prompt`, `design_from_spec`, `design_from_sketch`, `review_design`, `accept_design`, `propose_sewing`, `simulate_design`, `run_regression`, `search_fabrics`.

The server supports protocol versions `2025-06-18`, `2025-03-26`, and `2024-11-05` (newline-delimited JSON-RPC 2.0, one message per line). See [docs/MCP.md](docs/MCP.md) for tool schemas, error behavior, and examples.

## Measured on this machine

v1.8.0 benchmark measured on host **`k11fifbu5e`** (2 logical CPUs, AMD Ryzen 7 3800X 8-Core Processor, linux x86_64, release build, 5 runs, `muslin bench`): `tshirt_avatar_60` **177.8 ms wall / 180.0 ms CPU / 8.6 MiB peak RSS** (1410 particles); `layered_outfit_avatar_40` **140.7 ms / 140.0 ms / 8.8 MiB** (1644 particles); `ensemble_trims_avatar_60` **596.8 ms / 600.0 ms / 8.9 MiB** (1282 particles); `stack_three_layer_flat_60` **61.2 ms / 60.2 ms / 8.9 MiB** (810 particles); `pressure_layers_1/2/3` **72.7 / 146.9 / 218.0 ms** wall (772 / 1544 / 2316 particles); `motion_still/walk/turn_45` **52.4 / 52.4 / 52.9 ms** wall (585 particles). Same-VM before/after for the compact self-collision spatial hash on `pressure_layers_3`: 223.5 ms (legacy, 3 runs) -> 218.0 ms (5 runs), -5.5 ms (-2.5%). Import time on the same VM (release CLI, median of 10 runs): SVG 0.069 ms, DXF 0.048 ms. CPU is `/proc/self/stat` 100 Hz ticks; peak RSS is `/proc/self/status` VmHWM. Report JSON: `docs/benchmarks/v1.8.0.json`; commands and caveats are in [docs/PERFORMANCE.md](docs/PERFORMANCE.md). v1.7.0 benchmark numbers were measured on other VMs and are not compared as speedups.


These are local numbers from small runs, not a benchmark or a cross-machine claim. v1.3.0 numbers were measured on **2026-12-20** on the same **Freebuff cloud VM, host `67qoucsytw`** as v1.1.0 and v1.2.0 (Ubuntu 24.04.5, Linux 7.0.0-38-generic x86_64): an Intel Xeon E-2386G with **2 exposed vCPUs**, **3.8 GiB RAM**, Rust 1.100.1, **release profile** (`lto = "thin"`, `codegen-units = 1`, `strip = true`), and **llvmpipe (llvmpipe 17.0.6, 256 bits) software Vulkan** because no GPU is exposed. Each workload ran three times; wall time includes process startup, simulation where applicable, rendering, and PNG encoding. v1.2.0 numbers were measured on the same VM before the v1.3 features, so differences are standalone numbers with no speedup claim; earlier numbers are kept in [docs/PERFORMANCE.md](docs/PERFORMANCE.md).

| Measurement (v1.3.0, release profile) | Result |
| --- | --- |
| `muslin export --obj-retopo` all-quad, T-shirt scene (451 source triangles -> 1,353 quads, 1,482 vertices) | 6 ms median (runs 5, 6, 8 ms) |
| `muslin export --obj-retopo --retopo-quads 600` (600 quads, 712 vertices) | 25 ms median (runs 29, 24, 25 ms) |
| `muslin simulate` T-shirt with a full dart, 20 steps, 60 mm, 1 substep, 6 iterations | 9 ms median (runs 9, 9, 10 ms) |
| `muslin simulate` baseline T-shirt, no dart (same flags) | 9 ms median (runs 9, 9, 9 ms; no timing difference claimed at this resolution) |
| `scripts/core-loop.sh` (full loop, 8 editor screenshots, 2 renders) | 9665 ms median (runs 9739, 9650, 9665 ms) |
| Showcase images (v1.3.0, headless llvmpipe, 1600 x 1000) | `v13-dart-light.png` 389,288; `v13-dart-dark.png` 412,983; `v13-sewing-timing-dark.png` 457,806; `v13-timeline-markers-dark.png` 622,031; `v13-export-retopo-light.png` 493,490 bytes |
| Existing v1.2.0, v1.1.0, v1.0.0, and older behaviour | still passes; the v1.2.0 numbers were light 1470 ms, dark 1512 ms, core-loop 9653 ms on the same VM and are kept in [docs/PERFORMANCE.md](docs/PERFORMANCE.md) |

No FPS value is derived from these numbers. Windowed frame rate and hardware GPU rendering were not measured; windowed captures under Xvfb from v1.2.0 prove the window renders in both modes but are not a timing benchmark. See [docs/DECISIONS.md](docs/DECISIONS.md) for D-68 to D-74 and [docs/PERFORMANCE.md](docs/PERFORMANCE.md) for commands, all runs, showcase sizes, and caveats.

## How it fits together

```text
crates/muslin-core   pattern model, SVG/DXF pattern import, layered pressure settings, trims, buttonholes, trim colliders, blocks/sew_block, pleats, rig, bench, validation, templates, design assistant (prompt/sketch/sewing/fit/pipeline), avatar sizes/custom measurements/pose blend, fabrics, meshing, solver (PBD/XPBD, direct/implicit pressure), regression runner, OBJ/SVG/glTF/GLB/retopo/animation-cache export
crates/muslin-render wgpu 3D studio renderer (avatar, cloth, procedural fabric materials, lighting/background/floor presets, camera presets/ortho/fit, overlays, turntable, PNG readback)
crates/muslin-app    muslin-editor binary: egui UI, 2D pattern canvas with seam hints, pin markers, drag handles and readout, 3D studio viewport with Studio inspector/toolbar, worker simulation, timeline, physics/avatar/trim/blocks/export + design assistant + AI Studio (eight real step previews, retopo overlay)
crates/muslin-mcp    stdio MCP server (JSON-RPC 2.0), state, 80 tools, protocol tests
crates/muslin-cli    muslin binary: new, open, design, sketch, generate, generate-sketch, sewing-proposal, design-to-mesh, simulate, auto-fit, export, render, render-3d, regression, bench, export-rig, pattern edits (including trims, buttonholes, blocks, sew-block, set-sewing-stage), batch, mcp
docs/                SPEC, AI, CLI, MCP, FABRIC, ROADMAP, CHANGELOG, DECISIONS, BRAND, PERFORMANCE
examples/            ready-to-run pattern files (tshirt, layered, pleated-skirt, drape, panel), patterns/ SVG and DXF samples, regression scene pack (8 scenes + README), sample sketches, pleated-skirt.spec.json, batch script, MCP config, quickstart
assets/showcase/     real app screenshots and wgpu studio renders, including v1.3.0 dart/timing/retopo UI states, v1.2.0 Primer light/dark window captures and UI states, v0.6 material previews, clean render, overlays, turntable frames, Studio panel, and v0.5 editor depth images
scripts/             release packaging helpers
```

Dependencies are deliberately small: `serde`/`serde_json` for files, `spade` for constrained Delaunay triangulation, `thiserror` in core, `clap` and `anyhow` in the CLI, `wgpu` 24 + `png` + `pollster` in the renderer, and `eframe`/`egui` 0.31 in the app. glTF/GLB and retopology are written by project code without new crates. There is no async runtime.

### Pattern file at a glance

`.muslin` files are pretty-printed JSON in millimetres, with `schema_version: 1`. New fields are optional with defaults, so v0.1/v0.2 files still load:

```json
{
  "schema_version": 1,
  "name": "Layered outfit",
  "units": "mm",
  "pieces": [
    {
      "id": "shirt_front",
      "name": "Shirt front",
      "layer": 0,
      "outline": { "start": [-480.0, 0.0], "segments": ["..."], "closed": true },
      "seam_lines": ["..."],
      "internal_lines": ["..."]
    }
  ],
  "sewing": ["..."],
  "pins": [],
  "tacks": [
    {
      "id": "tack-skirt-front-waist",
      "name": "Skirt front waist tack",
      "piece_a": "skirt_front",
      "at_a": [-240.0, 450.0],
      "target": { "kind": "line", "piece": "shirt_front", "start": [-420.0, 430.0], "end": [-60.0, 430.0] }
    }
  ],
  "pleats": [
    {
      "id": "skirt-front-pleat-1",
      "name": "Skirt front pleat 1",
      "piece": "skirt_front",
      "start": [-390.0, -120.0],
      "end": [-390.0, 430.0],
      "width_mm": 64.0,
      "depth_mm": 28.0
    }
  ]
}
```

The snippet is abridged. The full schema, validation rules, mesh algorithm, solver equations, export formats, and v0.3.0/v0.4.0/v0.5.0/v0.6.0 additions are in [docs/SPEC.md](docs/SPEC.md).

## Roadmap

- **Done, v0.1.0**: foundation, core solver, CLI, MCP server, docs, CI, release pipeline.
- **Done, v0.2.0**: desktop app, 2D pattern editor, 3D wgpu viewport, avatar mannequin and body collision, T-shirt example, sewing UI, timeline playback, headless 3D PNG rendering, real showcase images.
- **Done, v0.3.0**: self-collision, cloth-to-cloth friction, layering, fabric presets, wind/gusts, pressure, tacks, pleats, solver-driven internal lines/darts, avatar S/M/L sizes and poses, glTF/GLB/OBJ frames/animation cache/retopo+UV export, CLI/MCP parity, layered showcase, headless UI for the new physics.
- **Done, v0.4.0**: offline deterministic AI design workflow pulled forward from the old v0.7.0 slot — prompt/spec/sketch to validated pattern, automatic sewing proposal with mismatch report, editor Design assistant review panel, fit critique and ease/length retry loop with recorded iterations, one-command flow to retopo/UV and glTF/GLB/OBJ, 7 new MCP tools, `docs/AI.md`, sample sketch/spec, real showcase renders.
- **Done, v0.5.0**: solver hardening and editor depth — live seam-length hints, custom measurements and pose blend, per-piece fabric overrides, drag-edited tacks/pleats, multi-format UI export, implicit pressure, regression scene pack with deterministic hashes, XPBD evaluation (PBD kept), wind/grid/collider fixes, headless flags and tests.
- **Done, v0.6.0**: 3D studio — procedural fabric material previews, inspection overlays, camera presets with orthographic/focus/fit, studio lighting/background/floor presets, clean renders, turntable frames, measured performance, CLI/MCP/editor parity, real showcase images.
- **Done, v0.7.0**: retopology, UVs, and export — seam-aware UV unwrap with distortion stats and padded atlas, seam/boundary-preserving QEM decimation and uniform remesh with quality reports, ASCII FBX 7.4 export/import, OBJ and mesh JSON import, per-fabric PBR materials with `KHR_materials_sheen` in glTF/GLB, Blender 4.2.9 third-party load check, CLI/batch/MCP parity, real showcase images.
- **Done, v1.0.0**: core loop — task matrix and gap list (29 yes, 3 partial, 1 no), validation with piece/segment highlighting, dirty-state prompt, mm rulers and snapping, pattern library with save-as, layer controls, fit readout, CLI/batch/MCP parity for the full edit loop (MCP 25 tools), core-loop test and script, real showcase images.
- **Done, v1.1.0**: sewing order — sewing relation stages (0..=999) with staged activation in PBD/XPBD, editor Stage field/rows/controls, CLI/batch/MCP parity; auto-fit any pattern — `auto_fit_pattern` reuses the critique/retry loop, editor Auto-fit button with worker and undo, CLI `auto-fit`, MCP `auto_fit_pattern`; matrix 31 yes, 2 partial, 0 no (gap list: darts, retopology); MCP 27 tools; measured v1.1.0 run; real showcase images.
- **Done, v1.3.0**: full two-leg darts (apex/legs/intake, rest-shape wedge closure, Dart tool + drag handles + intake/rotate controls, CLI/MCP add/set/rotate/transfer), all-quad linear QEM + Catmull-Clark retopology with optional quad budget, explicit per-relation sewing start/release timing (CLI/MCP/UI/batch), OBJ `.mtl` material sidecars; matrix 33 yes, 0 partial, 0 no; MCP 28 tools; measured v1.3.0 run; real v1.3 showcase captures.
- **Done, v1.2.0**: GitHub Primer UI — real `@primer/primitives` 11.10.1 light/dark tokens, type scale, 4 px spacing, radii, and control sizes ported to `primer.rs`; every panel, menu, button, input, list, table, tab, toggle, slider, dialog, and modal restyled; 38 real `@primer/octicons` 19.44.0 SVG icons; System/Light/Dark theme setting saved to `~/.muslin/ui-theme` plus CLI `--theme`; real Xvfb + llvmpipe window captures in both modes; brand/UI docs rewritten; matrix unchanged at 31 yes, 2 partial, 0 no.
- **Done, v1.8.0**: real SVG/DXF pattern import (outlines, holes as closed cut lines, grain lines, matching-edge seam lines and sewing relations), layered garments with per-layer fabric and pressure 0..2x and inter-layer collision, walk/turn body motion in CLI/MCP/editor, compact spatial-hash self-collision broad phase with before/after timings on `k11fifbu5e`, finished Primer Pattern import dialog/Layer stack/playback UI in light and dark, real Xvfb + xdotool window drive of the new controls; MCP 50 tools; docs, showcase, and release.
- **Done, v1.7.0**: rigid trim bodies with collision/friction/cloth push-out, per-tooth zipper slider/pull animation, arbitrary seam sewing with CLI/MCP/editor, rig editor with joint editing/IK/retargeting and valid GLB export, live Xvfb+xdotool window drive of Trim/Blocks/Rig, Primer Rig panel and trim controls with Octicon SVGs only, measured benchmark on `rqsekr2v1k`; MCP 49 tools; docs, showcase, and release.
- **Done, v1.6.0**: trim physics and closures (colliders, buttonholes/fastening, opening zippers), sewn blocks, rigging and animation export with skin weights and baked walk/turn clips, benchmark harness with CPU and peak memory, Primer UI for the new controls; MCP 43 tools; docs, showcase, and release.
- **Next, beyond 60%**: collaboration and plugin surfaces, industry interchange, signed/notarised installers, further solver optimisation. See [docs/ROADMAP.md](docs/ROADMAP.md).

Tick boxes and exit criteria are in [docs/ROADMAP.md](docs/ROADMAP.md). The AI reorder is explained in [docs/DECISIONS.md](docs/DECISIONS.md#d-34-v040-pulls-the-ai-workflow-forward-and-renumbers-the-roadmap); v0.5.0 decisions are D-41 to D-46; v0.6.0 decisions are D-47 to D-52; v0.7.0 decisions are D-53 to D-57; v1.0.0 decisions are D-58 to D-61; v1.1.0 decisions are D-62 to D-64; v1.2.0 decisions are D-65 to D-67; v1.3.0 decisions are D-68 to D-72; v1.5.0 decisions are D-81 to D-85; v1.6.0 decisions are D-86 to D-91; v1.7.0 decisions are D-92 to D-97; v1.8.0 decisions are D-98 to D-103.

## Decisions, brand, and status

Choices made without Cudic are recorded in [docs/DECISIONS.md](docs/DECISIONS.md). Since v1.2.0 the interface follows GitHub Primer (light and dark) with real `@primer/primitives` tokens and `@primer/octicons` icons, as documented in [docs/BRAND.md](docs/BRAND.md). The earlier Meridian v1.1 guide was replaced by the Primer port (D-65).

- Changes: [docs/CHANGELOG.md](docs/CHANGELOG.md)
- Core-loop task matrix and gap list: [docs/MATRIX.md](docs/MATRIX.md)
- Core-loop verification and recorded output: [docs/CORE_LOOP.md](docs/CORE_LOOP.md)
- Export/import formats, UVs, decimation, and third-party check: [docs/EXPORT.md](docs/EXPORT.md)
- Design assistant, offline path, and limits: [docs/AI.md](docs/AI.md)
- Fabric values and honesty: [docs/FABRIC.md](docs/FABRIC.md)
- Contributing: [CONTRIBUTING.md](CONTRIBUTING.md)
- License: [MIT](LICENSE), copyright 2026 Cudic (opencodepers)
