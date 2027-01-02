## Unreleased - 2027-01-02 round 12 (v3.1.0 shipped): threaded solve, share hardening, Blender FBX validation, browser evidence, docs and release

- **Round docs batch:** README, ROADMAP, CHANGELOG, `docs/PARITY.md`, `docs/releases/v3.1.0.md`, `docs/measurements/v3.1.0-r6-item{1..6}.md` and JSON evidence record round 6 with measured figures, the machine named, and what only the owner can check by eye. Final round figures, main CI runs, tag and release assets are in `docs/measurements/v3.1.0-r6-item6.md`; triage answers are in `docs/measurements/v3.1.0-r6-item1.md`.
- **Triage (item 1):** 0 open issues and 0 open PRs at start and end. Main `e8765e8` had no CI run because it was docs-only under `paths-ignore`; last main run on `11a59e1` (53189842440) was green. Bot comments on PRs #58-#61 read and answered: Codex review failed on its usage limit with no findings, CodeRabbit skipped, no inline or human comments. One real CI failure on PR #58 (unused `MuslinJobMarker` under clippy without the threads feature) was fixed in `5e33823`. PRs #59, #58, #60, #61 and the docs PR merged with all required jobs green; branches deleted; main never pushed directly.
- **Threaded cloth solve (item 2, PR #58, merged `850a869`):** the v3.1.0 item 5 blocker was resolved with the preferred route: safe core `integrate_range` in `crates/muslin-core/src/sim.rs` (shared by single solver and worker pool, `IntegrateHook`), `crates/muslin-web/src/threads.rs` (`--features threads`, shared memory with atomics, `tm_thread_reserve`, `tm_thread_start`, `tm_worker_run`), JS pool in `web/src/threads.js` + `web/src/threads-worker.js` (each worker instantiates the module on one shared `WebAssembly.Memory` with its own 256 KiB stack via `__stack_pointer`), `web/src/sim-worker.js` auto-selects threaded only when cross-origin isolated and the threaded wasm exists, `web/src/wasm.js` shared loader, `build-web.mjs` copies `MUSLIN_THREADED_WASM` to `dist/muslin_web_threads.wasm` and records it; `serve-web.mjs --coop-coep` local headers. CI web job builds the threaded wasm with nightly `-Z build-std=std,panic_abort` and runs the threaded check. Measured on the 4-core VM, default T-shirt 60 steps / 45 mm / 1 substep / 4 iterations / 482 particles, 10 alternating runs each: single median **35.540 ms**, threaded median **36.370 ms**, speed-up **0.977x (2.3% slower)**; 3 workers + main = 4 threads; vertex SHA-256 `3d3c5daf17d643d9fa2c6c2dcad647d78fac1d9b82efc54d2342edb80e0670f2` bit-identical across all 10 vs 10 runs; wasm memory single 8,912,896 B vs threaded shared 5,046,272 B + stacks 786,432 B = 5,832,704 B; threaded wasm 3,225,734 B. Honest limit: no meaningful speed-up because only per-particle integration is parallel and the constraint solve stays sequential for bit-identical output; whole-process peak RSS not measured. Hosted GitHub Pages build stays single-thread (no COOP/COEP); `check-threads-fallback.mjs` 17/17. Proof `docs/measurements/v3.1.0-r6-item2.md`.
- **Browser evidence (item 3, PR #61):** `check-web.mjs` now records the unmasked WebGL renderer and marks software renderers as not hardware; on this VM it reports `ANGLE (Google, Vulkan 1.3.0 (SwiftShader Device (Subzero) (0x0000C0DE)), SwiftShader driver)`, `hardware: false`, so no hardware-GPU result exists here. `check-firefox.mjs` performs a real webgl2/webgl probe with `webglcontextcreationerror`; headless Firefox 162 passed 9/9 UI/core checks and WebGL was refused with `WebGL creation failed: tryNativeGL (); Exhausted GL driver options. (FEATURE_FAILURE_WEBGL_EXHAUSTED_DRIVERS)` (report keeps `webgl.ok=false` and the exact refusal; app default label recorded separately). The 390 x 844 phone section now drives the cloth panel (T-shirt, avatar+rig, 20 steps -> 482 particles, 785 triangles, 13 joints, clips walk/turn), clip editor (creates `phoneclip`) and paint view (left_upper_arm, 2 strokes, 21 vertices, max delta 0.6000), all layout scans `scrollWidth 390/390`, no clipping, no console errors; screenshots `docs/measurements/v3.1.0-r6-item3-phone-390-{cloth-panel,clip-editor,paint-view}.png`. Local check-web **281/281** (was 277). Proof `docs/measurements/v3.1.0-r6-item3.md` and JSON including the Firefox report.
- **Share server hardening (item 4, PR #59, merged `c253030`):** `crates/muslin-share-server` gains per-link expiry (`--ttl-seconds`, default 604800 s, 0 disables; `GET /<id>` and `GET /api/share/<id>` return **410** with `share link under '<id>' has expired`, re-create returns 201 with the same id), a per-peer rate limit (`--rate-limit`, `--rate-window-seconds`, default 600/60 s; refusal **429** with `Retry-After: 59` and `rate limit exceeded: 4 requests per 60 s from this address`), and still refuses 64,001 chars with **413**; `docs/SHARE_SERVER.md` documents the reverse-proxy TLS/auth requirement and names what is missing (no TLS in the binary, no self-signed mode, no auth, no deletion, unencrypted data dir, desktop client http:// only). Server tests 6/6, `check-share-links.mjs` 14/14. Measured web short-link POST median **5.100 ms** (min 3.900, max 6.400) and GET median **5.100 ms** (min 3.900, max 5.400), 50 runs each; offline fallback unchanged. Proof `docs/measurements/v3.1.0-r6-item4.md`.
- **Binary FBX third-party validation (item 5, PR #60, merged `1e5cdb1`):** `crates/muslin-core/src/fbx_binary.rs` writer fixed to standard FBX: object names `Name\x00\x01Class`, P-property labels (`Number`/`Integer`/empty/`Time`), standard connection directions (joint Model -> Cluster, AnimationCurveNode -> joint via `OP` with `Lcl Rotation`/`Lcl Translation`), no self connection `OO 0 0`, raw array compressed-length = raw length; reader accepts both connection directions; fixtures `examples/fbx/*.fbx` regenerated; `v34_fbx_binary` 4 passed. Headless Blender 4.2.9 LTS via `scripts/check-fbx-blender.py` imports `mesh_v31.fbx` (2 objects, 2 meshes, 7 vertices, 3 polygons), `rigmesh_v31.fbx` and `euler_only_v31.fbx` (3 objects, 2 meshes, 7 vertices, 3 polygons, 1 armature, 14 bones, 5 vertex groups, 2 actions with frame ranges [1, 26]) and refuses `bad_offsets_v31.fbx` with `failed to read nested block sentinel, expected all bytes to be 0`. New CI job `fbx-blender` downloads the same Blender, installs shared libs and runs the script; raw JSON `docs/measurements/v3.1.0-r6-item5-blender.json`. Proof `docs/measurements/v3.1.0-r6-item5.md`.
- **Docs and release (item 6):** README, ROADMAP, CHANGELOG, PARITY and `docs/releases/v3.1.0.md` moved from draft to final; tag `v3.1.0` cut on the docs batch merge commit with a GitHub Release; release assets built by `.github/workflows/release.yml` (Linux tar.gz/deb/AppImage, macOS tar.gz/dmg, Windows zip/NSIS exe, per-file `.sha256`, source archive + `.sha256`, combined `muslin-v3.1.0-SHA256SUMS.txt`); live Pages build SHA-256 recorded in `docs/measurements/v3.1.0-r6-item6.md`.

## Unreleased - 2027-01-01 round 11 (v3.1.0): server short links and link history, binary FBX with rig/skin/clips, wasm threads findings and fallback, v3.0.0 tag

- **Round docs batch:** README, ROADMAP, CHANGELOG, `docs/PARITY.md`, `docs/releases/v3.1.0.md` (draft) and `docs/measurements/v3.1.0-item{1..6}.md` record this round with measured figures, the machine named, and what tests prove and what only the owner can check. Item 1 (triage) and the final round numbers are in `docs/measurements/v3.1.0-item6.md`.

- **Triage and v3.0.0 tag (item 2, PR #50):** 0 open issues and 0 open PRs at round start. `ci.yml` dispatched on `main` `e3cf1c5`: run 53173319385, all five jobs success. `docs/releases/v3.0.0.md` finished to match what shipped; annotated tag `v3.0.0` cut on the merge commit `f8cc89b` with a GitHub Release (id 506817313) carrying those notes; ROADMAP and CHANGELOG moved forward to v3.1.0. The tag push Release run failed because no GitHub Release existed yet; the release-published run built source, Linux and macOS archives but failed on Windows. the repository owner force-moved tag `v3.0.0` twice while this round was still open: first to `10fd6a2` (`packaging/windows/muslin.ico` rewritten as a standard multi-size bitmap `.ico`, 372,526 bytes; pushed to `main` as `fa4f58f`), which still failed on Windows, then to `4c87718` (absolute paths to makensis in `scripts/package-windows.ps1`, icon default in `packaging/windows/muslin.nsi` made script-relative, the 1,430-byte icon restored; pushed to `main` as `11a59e1`). The final tag target is `4c87718`, and the Release workflow run 53189838879 on it succeeded: source, Linux, Windows and macOS builds, the release-notes note and the combined checksums all attached to the GitHub Release. Helper PRs #55 and #56 (the same NSIS absolute-path fix, opened before the owner's direct commits) were closed unmerged. Full record `docs/measurements/v3.1.0-item2.md`.

- **Server short links and link history (item 3, PR #51, merged `2a5f3b6`):** new std-only crate `crates/muslin-share-server` (`POST /api/share` -> `201 {id,url,chars}`, `GET /<id>`, `GET /api/share/<id>`, `GET /health`, CORS, 400/404/405/413/415 named errors, 64,000-char payload cap, `--bind`, `--base-url`, `--data-dir` persistence; 4 integration tests) and shared rules in `muslin_core::share_link` (cap, base URL normalisation, 13-char base36 id, URL parse, history cap 50; 6 unit tests) with wasm wrappers. Browser Share panel: base URL field (saved in `localStorage`, `window.MUSLIN_SHARE_BASE`, `?shareBase=`), Create short link, Copy short link, short box, history rows with Reopen and Clear (`muslin.shareHistory.v1`); pasted short links resolve via GET; unchanged offline fallback to the long link; fixed an older 8,000-char copy guard that blocked copying v5 links. Desktop Run link dialog: base field saved in `~/.muslin/share_base` (`MUSLIN_SHARE_BASE` overrides), plain-HTTP std client (http:// only, 4 s timeout), short link box, history `~/.muslin/share_history.json` with Reopen and Clear. Measured on host `jv9r5ww1y4`, loopback server: long v5 run link 36,243 characters (payload 62,773 bytes) -> 36-char short link (`http://127.0.0.1:<port>/13aq2s3qe0b9d`); history entry 237 chars JSON vs 36,243-char long URL; web 50 runs POST median 5.100 ms (3.6-8.6), GET median 5.100 ms (3.6-5.4); desktop 30 runs POST median 5.088 ms (4.856-5.203), GET 5.089 ms (3.410-5.462); over-cap probe 126,051 chars refused by the link builder, 64,001 chars refused by the shared cap and by the server with HTTP 413, 64,000 accepted; no-base fallback keeps the long link and sends nothing, unreachable server gives a named error and the page keeps working; `web/scripts/check-share-links.mjs` 11/11 (proof `docs/measurements/v3.1.0-item3.md`). Still open: TLS, remote hosting, real-display mouse use, Safari/Firefox/iOS.

- **Binary FBX import and export (item 4, PR #52, merged `dbf8399`):** before, `fbx.rs` was ASCII FBX 7.4 mesh-only (binary refused as missing `FBXHeaderExtension`; no FBX rig/skin/clips). Added `crates/muslin-core/src/fbx_binary.rs`: binary FBX 7.4 record container (32-bit offsets, 13-byte null records, version 7100-7700 read with 64-bit records for >= 7500, all scalar/string/raw types, raw + zlib array records via `flate2` pure-Rust backend, deterministic output, resource limits, named refusals for not-binary/version/truncated/bad offsets/unknown type or compression/bad zlib/over-cap) and `export_fbx_binary_rig` / `import_fbx_binary` / `import_fbx_auto`: Geometry/Model, LimbNode joints + bind Pose, Deformer Skin + per-joint Cluster (Indexes/Weights/Transform/TransformLink), AnimationStack/Layer/CurveNode/Curve clips (FBX tick KeyTime, Euler XYZ curves, plus `Muslin*` data keeping exact quaternions, translations, times and easing); `ik_handles` and `secondary_rig` not carried. Same core path in wasm (`fbx-binary` export, `tm_import_mesh` auto-detect text/base64; Download binary FBX button), desktop (`ExportFormat::FbxBinary`, import auto-detect) and CLI (`--fbx-binary`, `import-mesh --format fbx-binary`); muslin-web test proves browser export bytes equal core bytes; muslin-app test proves the desktop path. Fixtures `examples/fbx/{mesh_v31,rigmesh_v31,euler_only_v31,bad_offsets_v31}.fbx` (6,658 / 28,235 / 27,036 / 6,658 bytes), tests `crates/muslin-core/tests/v34_fbx_binary.rs`. Measured release medians of 25 runs, default T-shirt 12 steps (179 vertices, 255 triangles) + 14-joint rig, 2 clips: binary export 12.6776 ms, binary import 1.3398 ms, ASCII export 1.2784 ms, ASCII import 0.2704 ms; binary 72,626 bytes vs ASCII 43,909; 235 zlib arrays (56,464 -> 26,963 bytes, saved 29,501) and 42 raw arrays (1,560 bytes); weights after round trip 179 vertices max |sum - 1| 0e0 (within 1e-6), joint indices exact on the 7-vertex fixture (proof `docs/measurements/v3.1.0-item4.md`). Still open: no Autodesk FBX SDK/Blender/Maya run here.

- **Wasm threads for the cloth solve (item 5, PR #53, merged `14e9cac`): NOT delivered.** Measured this turn: stable toolchain cannot link shared memory (`--shared-memory is disallowed ... not compiled with atomics or bulk-memory`); nightly 1.103 + `rust-src` + `-Z build-std=std,panic_abort` with `+atomics,+bulk-memory` links a `std::thread::spawn` module (59,214 bytes, import `env.memory` only) but calling it with a shared `WebAssembly.Memory` traps (`unreachable`): no thread runtime on wasm32-unknown-unknown; a threaded solve needs a JS worker pool + exported worker entry with unsafe raw-pointer dispatch (workspace forbids `unsafe_code` in core) or a wasm-bindgen ABI rewrite. Delivered instead: `web/src/threads.js` `detectSolverThreads`/`planWorkerPool` (auto single-thread when `SharedArrayBuffer` absent, `crossOriginIsolated` false, no threaded wasm shipped, or `hardwareConcurrency < 2`; pool = `hw - 1` clamped 1..=7, max 8 threads), `window.__muslin.solverThreads()` probes, `serve-web.mjs --coop-coep`, `web/scripts/check-threads-fallback.mjs` (15 checks passed: no-header hosted-style -> single-thread, reason SharedArrayBuffer absent; COOP/COEP -> isolated, SharedArrayBuffer present, still single-thread because no threaded wasm is shipped; planned pool 3 workers + main = 4 threads on the 4-core VM; plan table 1,2,4,8,16 -> 1,1,3,7,7). GitHub Pages cannot send COOP/COEP, so the hosted build always takes the single-thread fallback; no `pages.yml` change (proof `docs/measurements/v3.1.0-item5.md`). Open: the threaded solve, worker pool executing solver work, single vs multi wall clock, speed-up, bit-for-bit parity.

- **Fixes on main after the round:** PR #54 (merged `a4995cc`) fixes `crates/muslin-share-server/src/lib.rs`: accepted sockets are set blocking (macOS/BSD inherit non-blocking from the listener, which made the first read return `WouldBlock` and report 408 in a sub-second test); `read_some` retries `Interrupted`, treats `WouldBlock`/`TimedOut` as 408 only after the 10 s deadline and names other I/O errors as 400. Main CI run 53185126843 on `14e9cac` was red on `Test (macos-15-intel)` for this; CI run 53187279504 on `a4995cc` passed all five jobs. Owner commits on `main` after the round: `fa4f58f` (icon rewrite, `.gitattributes` `*.ico binary`) and `11a59e1` (absolute NSIS paths, script-relative icon default, original icon restored); main CI green on `fa4f58f` (53188610679) and `11a59e1` (53189842440); helper PRs #55 and #56 closed unmerged as superseded.


## v3.0.0 - 2027-01-01 (round 10): desktop paint/clip editor, desktop 3D IK drag, DXF arrays/annotations, hosted preview check, docs

- **Round docs batch:** README, ROADMAP, CHANGELOG, `docs/PARITY.md`, `docs/releases/v3.0.0.md` and `docs/measurements/v3.0.0-item{1..5}.md` record this round with measured figures, the machine named, and what tests prove and what only real hardware, a real display, a CAD app or a third-party glTF viewer can prove. Final combined check, hosted build and round close are in `docs/measurements/v3.0.0-item6.md`. Item 1 (triage) is recorded there too.

- **Triage (item 1):** 0 open issues and 0 open PRs at the start of the round. Bot comments on PRs #45-#48 read and answered: CodeRabbit auto review skipped for this repository, Codex review failed on usage limits, no inline findings, no human comments. One real CI finding on PR #45 answered and fixed (macOS libm difference). 0 open issues and 0 open PRs at round close.

- **Desktop skin weight painting, clip editor and rig JSON open (item 2, PR #45):** desktop egui Rig panel Skin weights section (paint joint, Smooth/Linear/Constant falloff, radius 0.12 m, strength 0.6, Paint mode, Undo stroke, Reset weights, `PaintReport` status), 3D cloth brush (nearest cloth vertex within 60 px, dab every 8 px, one snapshot per stroke), Clip authoring section (clip picker, Create/Delete clip with keys `[0.0, 0.5]` s, key time/joint, Quaternion X/Y/Z/W, Set key, Delete key, easing picker, Set easing, key list) and Open rig JSON (path field, parses core `RigData`, validates against the drape vertex count); browser `web/src/app.js` gains a visible Open rig JSON file input using the existing `tm_rig_import` path. No new rig or clip fields: desktop and browser read and write the same core `RigData` JSON and `RigClip` format. Committed fixture `examples/rig/v30_fixture.rig.json` (41,682 bytes, default T-shirt, steps 12, spacing 80 mm, iterations 3, rig animation on, avatar on; 13 joints, 2 clips `walk`/`turn`, 179 skinned vertices). Measured on host `jv9r5ww1y4` (llvmpipe software Vulkan), release medians of 25 runs: paint pass (5 smooth dabs, radius 0.12 m, strength 0.6 on `left_upper_arm`) **0.0119 ms**, paint + JSON round trip **0.1210 ms**, clip edit + JSON round trip **0.1130 ms**; 115 vertex affects, max weight delta 0.2969, weight sum 1.0000..1.0000, painted JSON 41,775 bytes; clip edit keys `[0.0, 0.25]` s easings `[ease_in, step]`, JSON round trip identical; core `v30_desktop_paint` 2 tests; screenshots `docs/measurements/v3.0.0-item2-{rig-paint,rig-clips}-{dark,light}.png`; `docs/measurements/v3.0.0-item2.md`. CI found the fixture equality test failed on macOS by 1.6e-15 m (platform libm); fixed with an exact structure check and 1e-9 m tolerance for simulated numbers.

- **Desktop 3D IK target drag (item 3, PR #46):** core `IK_TARGET_X_MIN_M`/`MAX_M` (-0.6/0.6), `IK_TARGET_Y_MIN_M`/`MAX_M` (0/1.8), `IK_TARGET_DRAG_M_PER_PX` (0.001), `IK_DEFAULT_ITERATIONS` (16), `drag_ik_target` and `drag_ik_target_step` use the browser pad formula; desktop 3D view draws every IK handle target (ring, dot, ticks, `IK <id>` label) and a press within 16 px starts a live drag that stores the clamped target, solves with the handle iterations, updates Target X/Y/Z and shows the measured report. Core has no per-joint IK angle limits; the limits that exist are the target clamp, iteration count and chain-root rule (grandparent), and the desktop adds none. Parity on the default 20-step T-shirt rig (13 joints, 482 particles, `left_forearm`, 3-joint chain, 16 iterations, start target `[-0.1748, 1.3374, 0.0267]` m, 30 px right / 20 px up): browser and desktop store `[-0.1448, 1.3574, 0.0267]` m and the same clip rotations; before error 0.11488980031859154 vs 0.11488980031859104 m, after error 1.6965243692947324e-7 vs 1.6965662123838148e-7 m. Cost: desktop release `solve_ik_handle_report` median **0.0041 ms** (200 runs) and `drag_ik_target_step` **0.0033 ms**; headless Chromium wasm `tm_rig_apply apply_ik` mean **0.0858 ms** per call (1000 calls), JSON bridge alone 0.0716 ms, solve+clip write about 0.0142 ms; browser round trip vs desktop drag frame **+0.0825 ms**. Tests `v33_ik_target_drag` (2 passed, 1 ignored measurement) and a muslin-web parity test; screenshots `docs/measurements/v3.0.0-item3-rig-ik-{dark,light}.png` and `-rig-ik-drag-dark.png`; `docs/measurements/v3.0.0-item3.md`.

- **DXF associative arrays, DIMENSION, LEADER and MLEADER (item 4, PR #47):** `ARRAY` entities expand (block name, columns/rows `70/71`, spacing `44/45`, R12 `40/41` fallback, cap 64 instances); `*U` associative-array block INSERTs expand through the existing block path; `DIMENSION` becomes `DIMENSION_<type>_<n>` from the override (`1`), measurement (`42`, `$INSUNITS` converted) or definition points (`13/14`); `LEADER` resolves the TEXT/MTEXT handle in group `340`, imports the text once at the leader end as `LEADER_<n>`; `MLEADER` imports `304` text lines as `MLEADER_<n>`; anonymous `*D...` dimension picture block INSERTs and unreadable cases are named refusals with layer and reason. New hand-authored fixtures `examples/patterns/cad_v30_arrays.dxf` (9 pieces, 0 annotations, 1 approximation, 5 refusals; median of 10, dev build, **0.2590 ms**) and `examples/patterns/cad_v30_annotations.dxf` (1 piece, 4 annotations `HEM 15 mm`, `40.0 mm`, `Cut on fold`, `Grain line direction\nSew 15 mm hem`, 0 approximations, 5 refusals; **0.2401 ms**); browser `importPatternFile` -> `tm_import_pattern` and desktop/CLI call the same `muslin_core::import_pattern_str`; muslin-web test `import_pattern_matches_the_core_dxf_report_on_every_fixture` asserts equal reports; core `v33_dxf_arrays_annotations` 3 tests; `docs/measurements/v3.0.0-item4.md`.

- **Hosted preview URL check (item 5, PR #48):** GitHub Pages cannot host a second URL for this repository: the Pages API reports one site (`https://opencodepers.github.io/muslin/`, `build_type: workflow`, source `main`), `https://opencodepers.github.io/muslin/preview/` and `https://opencodepers.github.io/muslin-preview/` return HTTP 404, and a preview deployment on the same site would replace the stable build. Preview stays the workflow artifact with the not-stable banner; manual run <https://github.com/opencodepers/muslin/actions/runs/53166561004> (success, `main` `1910624`) produced artifact `muslin-preview-53166561004` (1,245,148 bytes zip, 20 app files, wasm 2,959,727 bytes, SHA-256 `5f8e8b290bcf031d72e0e69b1f302c8f47b1b29fdc9d9fc89cc01af5d75247ea`); preview `index.html` keeps the banner; artifact download 401 without a token, run page 200; stable `build.json` stayed at `45d89f1` after the preview run. `docs/DEPLOYMENT.md` updated; `docs/measurements/v3.0.0-item5.md`.

## Unreleased - 2027-01-01 round 9 (v2.9.0): browser IK handles and clip editing, live clip playback, skin weight painting, SVG text/DXF ATTRIB arrays, docs

- **Round docs batch:** README, ROADMAP, CHANGELOG, `docs/PARITY.md` and `docs/measurements/v2.9.0-item{1,2,3,4,5,6}.md` record this round with measured figures, the machine named, and what tests prove and what only real hardware, GPU, Safari/Firefox, a CAD app or the desktop display can prove. Final combined check and wasm build are recorded in `docs/measurements/v2.9.0-item6.md`.

- **Triage:** 0 open issues and 0 open PRs at the start of the round (PRs #39-#43 during the round); CodeRabbit auto review skipped for this repository and Codex review failed on usage limits, no inline findings; a triage note was posted on each PR. All required CI jobs green on each merged head.

- **Browser IK handles and clip editing (items 1 and 2, PR #42):** core `update_ik_handle`, `remove_ik_handle`, `solve_ik_handle_report`, `apply_ik_handle_report`, `IkSolveReport`, `ClipEasing`, `set_clip_easing`, `delete_clip_key`, `second_rig`, `bake_clip_for_export` and translation key support; wasm actions `update_ik`, `remove_ik`, `set_easing`, `delete_key`, `retarget` and `tm_rig_import`; browser panel IK handle picker, create/update/remove/solve, drag target pad, translation key fields, delete key, easing picker, retarget picker and rig JSON import. Measured T-shirt 20 steps: `ik_arm` on `left_forearm` chain root `chest`, drag `(0.0300, 0.0200, 0.0000)` m, error 0.080617 m -> 0.000000 m, 3 chain joints, 32 iterations, clip `ik_arm_clip` 2 keys; `v29clip` keys `[0, 0.25, 0.5]` s easings `[ease_in_out, ease_out, linear]`, translation Y 0.02 m at 0.25 s, second rig 13 joints with `v29clip_short`; glTF 97,001 bytes animations `[cloth_baked, walk, turn, ik_arm_clip, v29clip, v29clip_short]`, GLB 75,652 bytes, Rig JSON 141,221 bytes, fresh page import 0 errors; core `v31_rig_ik_clips` 2 tests; `docs/measurements/v2.9.0-item1.md`, `v2.9.0-item2.md`.

- **Authored clip drives live cloth before export (item 3, PR #39):** core `pose_rig_clip` / `RigClipPose` and wasm `pose_clip`; browser and desktop live preview controls with skeleton overlay. Default T-shirt 585 particles / 982 triangles: 24 pose scrubs mean 0.358 ms per pose in the browser, 0.2332 ms core debug; 45-degree spine turn moves 371 of 585 vertices up to 0.2413 m; skeleton overlay 2,289 pixels; glTF 110,421 bytes with `live_bend`, Rig JSON 77,501 bytes; core `v32_live_clip_pose` 2 tests. Fix PR #43 makes `pose_rig_clip` honor per-segment clip easing so live preview matches baked export. `docs/measurements/v2.9.0-item3.md`.

- **Browser skin weight painting (item 4, PR #40):** core `auto_skin_weights`, `paint_skin_weights`, `reset_skin_weights`, `skin_pose_positions`, `skin_deformed_positions`; wasm actions `weights`, `paint_weights`, `reset_weights`, `undo_weights`, `skin_preview`; browser paint joint picker, radius, strength, falloff, Paint mode pointer brush on 3D cloth, deformed pose preview, Undo stroke, Reset weights. Measured T-shirt 482 vertices: probe vertex 344 weight 0.7985 -> 0.9430, drag changed 66 vertices max delta 0.7172, last dab 32 vertices max 0.6599, 45-degree Z pose moves 335 vertices max 171.86 mm; rig JSON 65,009 bytes, glTF 91,977 bytes with weight max error 3.0e-8 and weight sums 0.99999997..1.00000006, GLB 71,024 bytes, Undo and Reset error 0; core `v31_skin_weights` 2 tests; `docs/measurements/v2.9.0-item4.md`. Desktop panel has no paint UI in this round (shared core functions only).

- **SVG text annotation export and DXF ATTRIB/arrays (item 5, PR #41):** `export_pattern_svg` writes escaped real `<text class="muslin-annotation">` in `<g id="annotations">` and includes annotations in `viewBox`; DXF import expands `INSERT`/`MINSERT` arrays (columns 70, rows 71, spacing 44/45, up to 64 instances, spacing along rotated axes and not scaled), imports attached `ATTRIB` tag/value pairs as named annotations, and refuses over-limit arrays, missing blocks, invisible/orphan/empty ATTRIB and associative `ARRAY` by name; wasm `tm_pattern_svg` and browser Download pattern SVG button. Fixture `examples/patterns/cad_attrib_array.dxf` (820 bytes) imports 9 pieces, 4 annotations (`PART`, `QTY`, `SIZE`, `NOTES`), 2 array approximation lines, 0 refusals; browser SVG 24,997 bytes, 4 `<text class="muslin-annotation">` elements, escaped `front &amp; back panel</text>`; core `v31_svg_text_dxf_attrib` 5 tests; `docs/measurements/v2.9.0-item5.md`. Still open: real CAD-app visual round trips, associative DXF ARRAY conversion and other DXF annotation entities.

## Unreleased - 2026-12-31 round 8 (v2.8.0): browser rig editing/export, CAD import step 2, share links v5, installers, triage and docs

- **Round docs batch:** README, ROADMAP, CHANGELOG, `docs/PARITY.md` and `docs/measurements/v2.8.0-item{1,2,3,4,5,6}.md` record this round with the machine named and measured figures. Final combined browser check **267/267 passed** (`web/checks/report.json`); final wasm **2,771,824 bytes**, SHA-256 `0ec3830f9e2bc14756ef8e0c7184df5c017b4f74055a358a1c1e8e26f9b9f292` (2,706.9 KB, `2.7.0-web.12`, core `2.7.0`, commit `ea731d3`). The docs state what automated tests prove and what only a real display/GPU, Safari/Firefox, a CAD app or Windows/macOS/Linux installer hardware can prove.

- **Triage:** 0 open issues and 0 open PRs at start and end of round; every bot review comment on PRs #34-#38 read and answered (CodeRabbit auto reviews off for repositories under 10 stars, Codex usage limit/failed, no actionable findings); `docs/measurements/v2.8.0-item1.md`.

- **Browser rig editing, bind pose, clip authoring and rigged glTF export:** shared core `set_bind_pose_joint`, `create_clip`, `set_clip_key`, `delete_clip`, `rename_clip` in `muslin_core::rig`; wasm `tm_rig_apply` (joint edit/add/remove, bind pose, clips, keys, IK actions) and `tm_rig_export` (`glb`, `gltf`, `rig_json`), full rig JSON from `tm_simulate`; browser Pattern panel Rig editor and Export panel rig buttons `#btn-export-rig-gltf`/`-glb`/`-json`. Measured T-shirt 20 steps: 13 -> 14 joints, bind X delta 0.0249737813 m, parent kept, authored clip 4 keys `[0, 0.05, 0.25, 0.5]` s / 1 track (qz 0.382683 at quarter turn); glTF 92,703 bytes with animations `[cloth_baked, walk, turn, authored]` and 14 skin joints, GLB 71,704 bytes, Rig JSON 65,839 bytes; core `v30_rig_authoring` 2 tests pass; browser check 259 -> 262 on the branch (264 -> 267 combined), screenshot `web/checks/desktop-rig-editor-1440.png`; `docs/measurements/v2.8.0-item2.md`. Browser clip limits listed in PARITY (no UI for IK handles, retargeting/blending, key deletion/easing, skin weights, clip-driven cloth playback before export, translation key fields).

- **CAD-grade SVG/DXF import step 2:** DXF `LWPOLYLINE`/`POLYLINE` bulge arcs approximated to sagitta <= 0.10 mm; `SPLINE` de Boor/adaptive chord approximation max deviation <= 0.25 mm (fixture 4 control points -> 57 points); nested/scaled/rotated `INSERT` blocks with depth > 8, missing blocks and arrays refused by name; `TEXT`/`MTEXT` as `Pattern.annotations` (empty text refused); `HATCH` named in `ignored_metadata` and `refusals` with layer and pattern; `PatternImportReport` gains `approximations`, `refusals`, `annotation_count`, `annotations`; `export_pattern_dxf` writes `PIECE_<id>`, `MUSLIN_NOTCH_I...` and `MUSLIN_ANNOTATION_<name>` layers with table entries; fixtures `metadata_sample.dxf` and 753-byte `cad_sample.dxf`; core `v29_cad_import` 3 tests (22 core tests passed on branch), clippy allow fixed, browser check 259 -> 260; `docs/measurements/v2.8.0-item3.md`. SVG `<text>`, DXF arrays/ATTRIB and real CAD-app visual round trips remain open.

- **Share links v5:** `#pattern=v5z...` / `#run=v5z...` extend v4 with `t` timeline frames (up to 120, 0.1 mm int16 xyz), `g` full `RigData` joints/clips (validated by core `RigData::validate`) and `c` view/camera/theme/panel/current frame/loop/speed under a measured **64,000-character** cap (`V5_MAX`), refusing over-cap links with contributors and no truncation; old v1-v4 links still open; new wasm `tm_rig_json`, `tm_load_shared_drape` rig validation. Measured 60 steps, 7 frames at 12 fps, 482 particles / 785 triangles, 13 joints, walk 7 keys/7 tracks, turn 7 keys/1 track; pattern link 36,067 chars (payload 62,538 bytes), run link 36,214 chars (payload 62,775 bytes); over-cap probe 126,051 chars refused; fresh-page restore 7/7 frames, current frame 1, 2x speed, loop off, light theme, 2D view, same camera, rig clips, 0 errors; check 259 -> 263, wasm 2,663,745 bytes SHA-256 `8717ab73...`; `docs/measurements/v2.8.0-item4.md`.

- **Installer polish:** `scripts/package-linux.sh` builds `.deb` and `.AppImage` with `muslin.desktop` and icon; `scripts/package-macos.sh` builds `.dmg` from the existing unsigned `.app` with `README-INSTALL.txt` unsigned right-click **Open** note; `scripts/package-windows.ps1` keeps portable zip and runs NSIS when `makensis` exists; `.github/workflows/release.yml` uploads/checksums them and appends installer notes; `docs/INSTALLERS.md`, `docs/releases/v2.8.0.md`. Measured Linux: `.deb` 10,807,954 bytes SHA-256 `5a212f76...`, `.AppImage` 14,120,128 bytes SHA-256 `7784f828...`; unsigned and not notarised (notarisation needs a paid Apple Developer account); Windows/macOS builds not executable in the Linux VM; `docs/measurements/v2.8.0-item5.md`.

## Unreleased - seam ease and gather change stitch distribution

- **Round docs batch:** README, ROADMAP, CHANGELOG, `docs/PARITY.md` and `docs/measurements/v2.7.0-item{1,2,3,4,5,6}.md` record this round: browser animation clips/rigs/body motion, SVG/DXF pattern import metadata, v4 share links, the separate preview channel, and the browser check going 250 -> 252 -> 255 -> 259 checks (259/259 passing locally). The docs call out what automated tests prove and what only a real display, GPU, Safari or Firefox can prove. Local wasm build at the end: 2,630,043 bytes (`web/dist/build.json`, `2.7.0-web.12`).

- **Separate preview deployment channel:** new `.github/workflows/preview.yml` builds approved changes (manual `workflow_dispatch` with a `ref`, or adding the `preview` label to a pull request) and uploads artifact `muslin-preview-<run id>` containing a `preview/` folder with its own small page (`PREVIEW BUILD — this is not the stable Muslin Web release.`), `build-info.json` and the built app under `preview/app/`. `web/scripts/build-preview.mjs` copies `web/dist` and verifies `web/dist` hashes are unchanged before and after. GitHub Pages serves one deployment per repository and the stable `pages.yml` build owns it, so there is no second Pages deployment and the preview workflow never calls `actions/deploy-pages`; the stable workflow is unchanged. Documented in `docs/DEPLOYMENT.md` and `web/README.md`; local measured build of the preview folder: 3,184-byte page, 20 app files, 3,666,420 bytes, stable `web/dist` 20 files / 3,666,420 bytes with the same wasm SHA-256 `5d25404be272…`; measurements in `docs/measurements/v2.7.0-item4.md`.

- **Share links v4 carry the opened pattern, manual UV edits and final drape:** `share.js` adds `#pattern=v4…` and `#run=v4…` links (`buildShareLink` with `fullPattern` / `drape`) carrying the full pattern object (so patterns opened from a `.muslin` file and manual UV edits saved in `Pattern::uv_edit` travel), run settings on run links, and final drape positions quantized to 0.1 mm (little-endian int16 xyz base64url + core summary); length stays under the existing 8,000-character whole-URL cap and over-cap full links are refused with length, cap, measured contributors and blocked copy, with no truncation. New wasm `tm_load_shared_drape` rebuilds the core mesh topology from the carried pattern and spacing, checks particle/triangle counts against the summary and constructs and validates a real `SimulationResult`; the browser restores the full pattern, UV layout, and drape without running the solver. Legacy `#pattern=v1` / `#run=v2` links still behave as before; v4 links are offered in the Share panel (**Full link**, **Full run link**, and the Link / Run link fields for a `.muslin`-opened pattern). Still not carried in v4: animation timeline frames, rig clips, resolved trim/buttonhole/tack overlays, undo/redo history, view, camera, theme and panel state. Browser check **255 -> 259** (+4: v4 build with opened `.muslin` + manual UV seam + drape, fresh-page pattern v4 restore with same 482 particles/785 triangles at 20 steps and max position delta 5e-5 m, fresh-page run v4 restore with same counts and delta, over-cap refusal of a 13,647-character full link); measured links 6,195 / 6,330 chars; screenshot `web/checks/desktop-share-v4-full-drape-1440.png`; measurements in `docs/measurements/v2.7.0-item3.md`.

- **Browser animation clips, rigs and body motion (shared core):** wasm `tm_simulate` now accepts `bodyMotion` (`none|walk|turn`), `bodyMotionCycles` and `rigAnimation`, returns per-frame body positions for animated imported avatars, `bodyMotionPeakDisplacementM`, the core rig summary (13 joints; `walk` 7 keys/7 tracks and `turn` 7 keys/1 track keyed on the solver frame times) and avatar clip info. New wasm `tm_body_frame` returns the animated body mesh for any captured frame (glTF clip from `frame.body_positions_m`, or the mannequin meshed by core `mannequin_mesh_animated` at `body_motion_phase`), and `tm_avatar_clip` re-imports the held glTF/GLB with a named clip (`body::gltf_animation_names` lists clips). Core `animate_body_primitives` moved to `avatar.rs` so the solver collision body and the visible browser body use one implementation; `avatar_mesh_from_positions` adds shared normals. Browser Pattern panel adds **Body motion**, **Motion cycles**, **Rig animation**, an **Animation clip** picker and a motion status line; timeline scrubbing/playback calls `tm_body_frame` and the playback interval is the core frame spacing divided by speed (0.08333 s = 12.00 fps at 1x for the checked 60-step/stride-10 run). Browser check **252 -> 255** (+3: body-motion Walk/rig check, glTF `sway` clip check, no-console-error check): T-shirt 482 particles/785 triangles; Walk peak cloth centroid displacement 8.24 mm, body vertex checksum delta frame 0 -> 3 116784.3, cloth centroid delta 4.64 mm, rig 13 joints with 7-key clips; imported `examples/avatar-rigged.glb` (242 vertices/480 triangles) clip `sway` 2 s, body checksum range 5604.8, cloth centroid delta frame 0 -> 6 27.23 mm, frame times 0/0.08333/0.16667/0.25/0.33333/0.41667/0.5 s. Core test `crates/muslin-core/tests/v28_browser_animation.rs` (2 tests: animated mannequin phase/delta, glTF clip names/pose delta) passes. Measurements in `docs/measurements/v2.7.0-item2.md`; screenshots `web-body-motion.png`, `web-gltf-clip.png`. Not in the browser: rig export/editing.

- **Pattern import carries notch, seam-allowance and grainline metadata:** `import_pattern_str` / CLI `import-pattern` / desktop Pattern import / browser **Import SVG or DXF pattern** now restore `Pattern.notches` (`muslin-notch` in SVG, `MUSLIN_NOTCH` XDATA/layer in DXF) and `Pattern.seam_allowances` (piece-level and per-edge rules, `muslin-seam-allowance` / `MUSLIN_SEAM_ALLOWANCE`), with `--scale` scaling notch depth and allowance millimetres. `PatternImportReport` adds `notch_count`, `seam_allowance_count` and `ignored_metadata`; the parser lists every dropped item by exact label (SVG `<title>`, `<text>`, unknown `data-*`, presentation attributes; DXF header variables other than `$INSUNITS`, unsupported entities, extra group codes, ignored `muslin_` layers). After export of a pattern with notches and allowances, both embedded metadata and the plain external vector entities restore the same notches, allowance rules, outlines, sewing and grain lines: fixture `examples/patterns/metadata_sample.svg` and `.dxf` (2 pieces, 1 grain line, 1 V notch `notch-1` at t=0.4 depth 9.5 mm, 3 allowance rules; SVG reports 4 ignored items, DXF 3) round-trip in `crates/muslin-core/tests/v27_pattern_import_metadata.rs` (2 tests). Core test suites v18/v19/v21/v27 pass (4 + 6 + 5 + 2 tests). Browser check 250 -> 252 (+2 checks, one SVG and one DXF import through wasm `tm_import_pattern`); the browser note and desktop/CLI messages show the counts and ignored metadata. Measurements in `docs/measurements/v2.7.0-item5.md`.

- **Browser 3D cloth texture mapping:** the browser 3D cloth now samples the core-baked fabric texture (`muslin_core::solid_fabric_texture`, 256 px PNG already used by the texture preview) through UVs built from the simulation's `patternPositions` at a 160 mm repeat. Weave contrast is centred on the texture mean, so light presets and dark denim both show their pattern on the cloth; the same texture is used for the normal drape and the avatar mapping preview. Fabric/pattern changes drop stale preview image loads by a token, fixing a race where a late image could be uploaded under a newer pattern. Browser check 249 -> 250: denim/denim_twill mapped (`uvMapped true`, UV range u -1.875..1.875 v 0..3.125, 1034x563 pixels hash 1830532530 mean 59.01) differs from denim/plain (hash 225027789 mean 59.03); screenshot and numbers in `docs/measurements/web-cloth-texture.md` and `web-cloth-texture.png`. Still desktop-only: animation clips, rigs and body motion; trim texture/sheen/roughness shading.
- **Run link carries body and avatar on desktop and web:** web `#run=v2` run links now carry `bodySize`, `bodyPose`, optional `avatarMeasurements`, `poseBlend` and `importedAvatar` in addition to the pattern and solver settings; opening a link restores them in the controls and runs with the same body/avatar, so the result matches (imported avatar is carried when the whole link fits under the 8,000-character cap). Old links without these keys still open with defaults (`m`, `a_pose`, no custom measurements, pose blend or imported avatar); led by `#run=v1` legacy links and an old `#run=v2` link test. Desktop now has **Run link** (open or copy) at the bottom of the inspector: `#run=v3p` carries the full pattern plus the same run/body/avatar fields under a 200,000-character cap, validates every field, and restores body size, pose, custom measurements, pose blend and imported avatar; the browser opens `#run=v3p` links as well (local web test opens a v3 link with a full pattern and `l t_pose` body). Desktop tests: `run_link_roundtrip_carries_body_and_avatar_and_restores_them`, `run_link_old_link_without_body_fields_opens_with_defaults`, `run_link_malformed_or_over_cap_link_keeps_the_run`. Browser check 246 -> 249: old v2 link opens with body `m a_pose` and link avatar; new v2 link with `l t_pose` and imported OBJ (242 vertices / 480 triangles) is 4,936 chars and a fresh page restores body, avatar and drape result (196 particles / 312 triangles, max position delta 0.00e+0 m); desktop v3p link (2,359 chars) opens and runs with the full pattern and `l t_pose` body; proof screenshot `docs/measurements/web-run-link-body-avatar.png`, `docs/measurements/run-link-body-avatar.md`. Wasm host tests check `tm_avatar_wrap` accepts a link-carried imported avatar.

- **`SewingRelation.ease` now changes the stitch pairs:** `muslin-core` meshing keeps the old equal-fraction pairing for `ease: None` (old files stay bit-identical), pairs every particle of the other seam to the absorbing seam for `a_ease`/`b_ease` (one smooth band, slope 0.75..1.25), and warps the absorbing seam stride with two periodic bands for `a_gather`/`b_gather` (extra material bunches, ends stay matched). `SewingMeshReport` now reports the choice and min/mean/max stitch spacing for both seams. Proof: `crates/muslin-core/tests/seam_ease_distribution.rs` and `docs/measurements/seam-ease-distribution.md` (T-shirt A 390 mm / B 454 mm: none 21 stitches, A ease 24, A gather 24 with A spacing 19.50-39.00 mm, B gather spacing mean 28.37 vs ease 23.89 mm; ease vs gather final pose differs by up to 39.18 mm; save/open keeps the pairs and spacing). Web host test `seam_ease_and_gather_change_web_stitch_distribution` checks the same through the wasm ABI. Desktop and web share the core mesher, so both get the new distribution.

- **Browser 3D avatar mapping preview:** core `AvatarWrapMap` and `avatar_wrap_map(pattern, config)` expose the drape's `avatar_wrap_positions` wrap placement without running the solver; `crates/muslin-core/tests/avatar_wrap_map.rs` checks the map matches `simulate_with_frames` frame 0 positions within 1e-12, has equal triangles, changes with body size/pose, and returns the desktop errors (`avatar layout needs at least one body piece` for a sleeve-only pattern and the core wording for tiny bodies). Wasm `tm_avatar_wrap` returns particles, triangles, positions, pattern positions, triangle indices, pieces, layer spacing, body size/pose and avatar mesh, with exact core errors; host test `avatar_wrap_matches_core_map_and_reports_core_errors` checks numbers and errors. Web Views panel adds **Map pattern on avatar** and draws the mapped pattern on the avatar body; browser check 244 -> 246 (l t_pose: 546 particles, 960 triangles, layer spacing 6.3 mm, first mapped position equals drape frame 0 with max delta 0.00e+0; T-shirt with shirt front/back removed is refused with the exact core error), screenshot `docs/measurements/web-avatar-mapping.png`, workbench card `mapping`. Desktop and browser share the core wrap placement, so numbers and errors match.

## v2.7.0 - Validation UI, seam mapping hints, collision overlay and browser fabric/avatar (2026-12-28; web 2.7.0-web.12)

- **Web UI fixes from this round:** the status bar stays on one row at desktop widths (validation count added, limits text shortened with full text in tooltip), fabric swatch names no longer overlap the next row, and the seam-warning/validation panels use readable subtle colours with auto-height rows. Details and screenshots in `docs/DESIGN_AUDIT.md` Round 3 rows 6-8.
- **Desktop 2D measurement callouts** now stack in a measured band above the piece with leader lines and a `3 more` overflow badge; the band is reserved by the fit view and does not change with zoom (`primitives::layout_callout_band`, two unit tests). Workbench: shell layout chrome card.
- **Inspector headers** have a fixed token height (`inspector_header_height` 136 comfortable / 112 compact from generated density tokens) on desktop and web; only the list scrolls. The web inspector gains a search field. Old `app.rs` layout constants moved to generated tokens.
- **Validation errors in the UI** (was unchecked since v0.2.0): desktop and browser show every error from the core validator with the same wording, highlight the offending piece outline and segment in 2D, select the piece/segment on click, and show the count in the status bar. Core tests: open outline, bad sewing relation, invalid internal line; web loads `.muslin` leniently so issues are visible.
- **Interactive seam mapping** (was unchecked since v0.3.0): desktop modal and web panel show both seam lengths, the difference in millimetres and percent, warn past the 15 % tolerance before the relation exists, and require choosing which side absorbs the difference (ease or gathering). The choice is stored as `ease` on `SewingRelation`. (Superseded in Unreleased: the solver now applies ease and gather to the stitch pairs.)
- **Collision visualisation overlay** (was unchecked since v0.3.0): new core `collision_overlay_vec3` returns same-piece, far-in-flat-pattern contact pairs with midpoint and depth; desktop 3D viewport and browser overlay draw contacts coloured shallow/deep, off by default, with pair count, deepest depth, build time and frame. Desktop follows the timeline frame; the browser reports the final frame. Measured overlay cost on the desktop build: 6.58 ms on the T-shirt final frame (1410 particles, 18 contact pairs, deepest 0.25 mm) and 18.33 ms on the layered outfit final frame (2974 particles, 0 contact pairs); the Firefox probe measured 1.00 ms on its 196-particle default drape. The badge sits above the viewport hint strip (UI defect fixed in the same turn, `docs/DESIGN_AUDIT.md` Round 3 row 5).
- **Browser timeline playback**: wasm `tm_simulate` accepts `frames` and `frameStride` and calls core `simulate_with_frames`, returning step, time and positions per frame; the web view adds a timeline bar with the desktop state names (`frames`, `current_frame`, `playing`, `loop_playback`, `playback_speed`) and controls Play/Pause timeline, Previous frame, Next frame, Loop playback, 0.5x/1x/2x speed and scrub. Desktop timeline actions moved into helpers with a test (`timeline_controls_use_the_shared_state_names_and_step_frames`); wasm host test checks frame count, steps, position length and final frame equality. Browser check 242 -> 244: 7 frames at steps 0,10..60, scrub to frame 1/7 at 0.00 s, render pixels differ (mean 48.22 vs 48.43), play 1 -> 6 in 500 ms, pause; screenshot `docs/measurements/web-timeline.png`, workbench `docs/measurements/workbench-web-timeline-1440-{dark,light}.png`.
- **Browser 3D avatar mesh drawing**: `muslin-core` now exposes `mannequin_mesh_custom`, `mannequin_mesh` and `imported_avatar_mesh` with the same tessellation the desktop renderer uses; the renderer calls `mannequin_mesh_custom` so both clients draw identical vertices, normals and triangles. Wasm `tm_simulate` returns `avatarMesh` (source, size, pose, positions, normals, indices) and parses `avatarMeasurements` / `poseBlend` like desktop; the web 3D view draws the body in the cloth centre/scale, before the cloth, with depth test. Browser check 240 -> 242 (mannequin mesh present before import: 8,088 vertices / 14,664 triangles; imported OBJ mesh 242 vertices / 480 triangles; 182,201 body pixels of 612,128 at 1034x592); screenshot `docs/measurements/web-avatar-mesh.png`; wasm host test asserts the mannequin vertices and indices equal `mannequin_mesh_custom` and the imported mesh vertex count equals the import summary.
- **Browser fabric swatches, texture preview and avatar import**: 20 fabric presets and material factors come from `muslin_core::FabricKind::ALL`; swatch grid and core-baked full-square texture preview (`solid_fabric_texture`, PNG via wasm) replace the static card; avatar S/M/L sizes and A-pose/T-pose/arms-down/sitting poses come from the core enums; OBJ/glTF/GLB avatar import through the core parser stores the mesh for body collision in the next run. Not in the browser: animation clip playback, rigs/body motion, texture mapping on the 3D cloth (drawing the avatar mesh, timeline playback and avatar mapping preview are in the browser).
- **Firefox evidence**: `web/scripts/check-firefox.mjs` ran headless Firefox 162 on the built web app (9/9 checks: simulation, 20 swatches, core-baked preview, seam preview, collision toggle/readout, avatar import, validation count, no console errors) and wrote `web/checks/firefox-report.json`. WebGL did not start in that headless environment, so the Firefox 3D WebGL view was not exercised; Safari, iOS Safari and hardware GPU remain untested.
- Version bump: workspace 2.7.0, web package 2.7.0-web.12.

## [Unreleased] - 2026-12-28 round 8: design-system gate (tokens tiers, 23 primitives, workbench, re-audit)

- **Full engineering quality contract.** Expanded AGENTS.md to require end-to-end functionality, real pattern/simulation/export workflows, regression and failure-path tests, project-file integrity, security, reliability, performance, accessibility, cross-platform parity and evidence-based Spectrum 2 visual QA.

Desktop 2.6.0, web 2.7.0-web.11. Work in branch `feat/design-system-workbench`.

- **Tokens:** generator emits Tier 1 (2,737), Tier 2 (84) and Tier 3 (66) tokens, density blocks and reduced-motion off; `web/vendor/spectrum2.css` 6,481 lines / 6,416 custom property declarations; Rust module gets tier counts, `z`, `density_comfortable`, `density_compact`; desktop `--density comfortable|compact`.
- **Primitives:** new desktop `crates/muslin-app/src/primitives.rs` and expanded `web/src/primitives.js` with the same 23 names and shapes; token-only `web/src/primitives.css`.
- **Workbench:** desktop `--ui-demo spectrum-workbench` / `spectrum-workbench-bottom`; web `workbench.html`; screenshots in `docs/measurements/workbench-*.png`; every primitive in default/hover/active/focus/disabled/loading/error/empty, dark/light, comfortable/compact.
- **Audit fixes:** web slider fill follows value, floating S2 tooltip, dialog focus trap + focus restore, clipped edit fields, combo list overlap, state-label wrapping, 390 split-pane overflow, status-bar limits clipping; desktop clipped 3D hint ellipsized with hover tooltip, hard-coded colours/font sizes/radii replaced by tokens.
- **Checks:** `check-spectrum.mjs` covers all new web files and desktop `app.rs`, `spectrum.rs`, `primitives.rs`, `workbench.rs`; README showcase images updated; audit gate added to `AGENTS.md` and `docs/ROADMAP.md`.
- **Docs:** `docs/DESIGN_AUDIT.md` round 2, `docs/SPECTRUM2.md` tiers/primitives/workbench, `docs/releases/web-2.7.0-web.11.md`.

# Changelog

All notable changes to Muslin are documented here. The format follows [Keep a Changelog](https://keepachangelog.com/en/1.1.0/) and the project uses [Semantic Versioning](https://semver.org/).

## [Unreleased] - 2026-12-28 Spectrum 2 redesign (desktop 2.5.0, web 2.7.0-web.10)

Full Adobe Spectrum 2 rebuild of the desktop app (`muslin-editor`) and Muslin Web, layout from the 25tonsna mockup, full visual design audit, component gallery and enforcing checks. No core API change. Workspace version 2.4.0 -> 2.5.0; web 2.7.0-web.9 -> 2.7.0-web.10; local wasm 1,987,161 bytes, SHA-256 `40b3fece…47ee3e` (same size as round 7); web check 228 -> 232 (all passing); desktop fmt / clippy clean, `cargo test -p muslin-app` 29 passed.

- **Token foundation.** Pinned `@adobe/spectrum-tokens` 15.9.1 (Apache-2.0, 91 JSON files, LICENSE, PIN.json); committed generator `design/gen-spectrum2.mjs` reads 2,724 tokens (707 colour-set, 980 scale-set, 1,037 base) and writes one CSS file (`web/vendor/spectrum2.css`, 6,212 lines, 6,167 custom properties) and one Rust module (`crates/muslin-app/src/spectrum_tokens.rs`, 275,055 bytes / dark 705, light 705, base_color 104, desktop 980, mobile 980, base_number 678, text 14, motion 7). Motion from `@react-spectrum/s2` 1.9.0 (`--spectrum-motion-*`, `spectrum_tokens::motion`). Fonts: `adobe-clean` first, then bundled Source Sans 3 6.0.1 and Inter 6.0.1 with their SIL OFL files; Adobe Clean is not copied, so Source Sans 3 draws on a machine without it. Old Primer vendor CSS deleted.
- **Web.** `index.html`, `app.css`, `app.js` rebuilt: narrow full-height left icon rail, toolbar with segmented theme control and build field, main card (header row + 3D/2D tabs, chip rows, centre view on dark canvas with small view chip top-left, transport row, three preview cards Pattern / UV atlas / Texture), right inspector with collapsible sections, thin three-group status bar; breakpoints 1180 / 900 / 480 px. Every control rebuilt as its S2 component (Button, ActionButton, Slider, NumberField, TextField, Picker, Tabs, SegmentedControl, Switch, Checkbox, Section/Disclosure, Badge, Link, Card, Tooltip hint, scrollbar, focus ring). Canvas and preview colours read from tokens at runtime; no hard-coded colour, font size or spacing remains. Fixes found in the audit: 2D title moved bottom-left (no view-chip overlap), neutral texture preview, no tick on unchecked checkboxes, section titles wrap at 390 px, one-line limits summary with full text in `title` and the Status dialog, 3D handles hidden without a result. New `web/scripts/check-spectrum.mjs` static checker and CI step `Spectrum 2 static check` before the browser check; runtime S2 scan in `check-web.mjs` (every visible control on desktop page, Export panel and phone page carries a `spectrum-…` class; font stack, background token and focus ring tokens resolve).
- **Desktop.** `spectrum.rs` replaces `primer.rs`; `opencodepers-ui` removed from `Cargo.toml` and `Cargo.lock`; JetBrains Mono removed; bundled Source Sans 3 and Inter (OFL). Widgets rebuilt to S2 (Button, ActionButton, Slider, Checkbox, Switch, Segmented, Tabs, TextField, Section, Badge/chips, focus ring). Layout from the mockup (rail, toolbar, main card, three preview cards, inspector with collapsible section rows, three-group status bar). New `--ui-demo spectrum-gallery`; snapshots regenerated.
- **Docs and proof.** `docs/SPECTRUM2.md` (tokens, controls-to-components table, honest list of unused S2 components, checks, still-open list), `docs/DESIGN_AUDIT.md` (mockup mapping, 14 web and 5 desktop findings and fixes), `docs/spectrum2-gallery.html` with `docs/measurements/gallery-dark.png` / `gallery-light.png` (web left, desktop right), before/after images for web 1440 and 390 px dark and light, desktop 1440 dark and light, desktop 3D, AI Studio, plus empty state, Status dialog and focus ring; `docs/releases/web-2.7.0-web.10.md`; README and web/README updated.
- **Honest limits.** Web range slider fill is a fixed gradient; no floating S2 tooltip component on either client; web dialogs have no modal focus trap; old README showcase images (v1.x – v2.1.0) keep their Primer look; hardware GPU, Firefox, Safari, iOS and physical phones untested.

## [Unreleased] - 2026-12-27 round 7: 3D item handles, multi-select points/tacks/pleats/allowances, line-target tacks, manual UV with density, FBX and textured exports

Five roadmap gaps in one branch (desktop and web in the same turn). Workspace tests 295 -> 305 (0 failed);
cargo fmt --check and clippy `-D warnings` clean; local wasm 1,795,590 -> 1,987,161 bytes (+191,571), SHA-256
`fbbff4d1…f05ac9`; live Pages build for 2.7.0-web.9 (CI toolchain, `build.json` at commit `d7dcc33`)
1,986,585 bytes, SHA-256 `b6baf09f…944f9fe`; web check 194 -> 228 (all passing).

- **3D drag handles for individual points, trims and buttonholes (desktop and web).** The 3D view now places one
  drag handle per selected `Point`, `Trim` or `Buttonhole` (web `#drag3d-items .tm-drag3d-item`, desktop
  `Drag3dKind::Item`, 16 px hit radius) next to the existing whole-piece move ring and rotation knob. The web
  handle sits on the cloth particle nearest the item's pattern anchor; the desktop handle maps the anchor into the
  3D view around the owning piece's cloth mean with the move-ring basis. A drag moves only that one item as one
  `transform_selection` edit, one undo step, and flags the result stale. Desktop test
  `desktop_3d_point_and_trim_handles_move_single_items_with_exact_undo` (+40 mm point, trim moved, undo restores
  pattern and particles bit-identically); web checks (trim offset 0 -> -30 mm, point +30.00 mm asked and
  (950.8, 541.2) -> (980.8, 541.2) mm, the other item unchanged, undo exact). Limits: handles move in the pattern
  XY plane only (not along the cloth surface); only selected items get a handle; no rotation handle inside the 3D
  view.
- **Multi-select of pins, tacks, pleats and seam allowances (desktop and web).** `SelectionItem` gains `Pin`,
  `Tack`, `Pleat` and `SeamAllowance`; `edit::transform_selection` moves pin points, tack anchors and targets
  (point/line), and pleats (a selected piece carries its pins/tacks/pleats too; edge-target tacks, seam pins and
  seam allowances have no free 2D position and stay put), `edit::delete_selection` removes them (a seam-allowance
  delete removes the piece's rules), and `edit::selection_item_anchor` gives the 2D handle positions. Both editors
  draw the markers, take shift+click and a rubber-band drag-select in empty canvas, move/rotate/delete the group
  through the existing handles and Delete/Backspace, each one core edit and one undo step. Desktop test
  `desktop_shift_click_band_select_move_and_delete_cover_pins_tacks_pleats_and_seam_allowance`; web checks
  (shift+click four kinds, band picked 11 items including `pleat:skirt-front-box-pleat`, group move 41.73 mm asked
  and measured, Delete of 4 items in one edit with both seam-allowance rules, undo restores). Limits: seam pins
  and seam allowances have no 2D position; band-select starts only in empty canvas; no multi-select in the 3D view.
- **Line-target tack as a line and as a whole edge or seam (desktop and web).** New `TackTarget::Edge { piece,
  segment, seam }` targets a whole outline segment or a seam line of another piece (exactly one of `segment`/`seam`
  set, validated); `mesh.rs` resolves it to a point-line pair from the edge/seam endpoints. Helpers
  `edit::tack_target_polyline` and `edit::set_tack_edge_target`. Desktop Add/Edit tack modal has a target kind
  Point / Line / Edge segment / Edge seam and keeps a line-target tack a line; web Add/Edit tack form keeps
  `kind: line` and accepts edge targets; the 2D views draw the target line. CLI `add-tack --target-segment/--target-seam`,
  MCP `edit_piece` `set_tack_edge`. Core test
  `tack_edge_target_targets_a_whole_edge_or_seam_and_meshes_as_a_line`, desktop test
  `tack_edit_form_keeps_line_target_as_line_and_accepts_edge_and_seam_targets`, web checks (line added,
  edited as line end [140,60] still `line`, converted to `segment: "hem"` then `seam: "hem"`, 2D target line
  matched the core endpoints [[-510,0],[0,0]]). Limit: an edge-target tack has no free endpoints to drag; change it
  in the form.
- **Manual UV edit combined with decimation and remesh, with UV distortion reported (core, desktop, web).** New
  `decimate::process_manual_layout` splits the manual per-corner layout mesh, maps manual and simulation seams
  onto it, runs QEM decimation or uniform remesh with UV interpolation, validates every output UV finite in
  [0, 1], and reports before/after counts plus UV stretch and area error on the final manual UVs. OBJ, FBX,
  glTF, GLB, textured exports and OBJ animation frames now accept `uv_edit` with a non-identity
  `MeshProcessOptions` (the old refusal is gone). Desktop Export dialog and web Export panel have decimate
  target, remesh mode and target edge controls with the report shown. Core test
  `manual_uv_decimation_and_remesh_keep_uvs_valid_and_report_distortion`, `v23_uv_export` refusal test replaced,
  desktop test `export_manual_uv_with_decimation_keeps_uvs_and_reports_distortion`, web checks (312 -> 156
  triangles at target 156 with manual UV marker, 118 `vt` in [0,1], UV stretch 0.0082 / area 0.0035, seam kept;
  glTF 156 triangles; uniform remesh 20 mm 312 -> 327, method `uniform_remesh`). Limit: mesh density applies to
  the cloth mesh only; automatic (non-manual) processed exports stay static as before.
- **FBX and textured OBJ/MTL/PNG and glTF/GLB exports with round-trip import (desktop and web).** Desktop Export
  dialog gains `ASCII FBX 7.4`, `Textured OBJ`, `Textured glTF` and `Textured GLB` formats plus a fabric paint
  picker (Plain, Stripes, Checks, Denim twill); test
  `editor_exports_fbx_and_textured_obj_gltf_glb_with_fabric_paint`. Web Export panel adds FBX,
  textured OBJ+MTL+PNG, textured glTF and textured GLB downloads with pattern and size pickers, and
  `tm_import_mesh` for round-trip OBJ/FBX import; checks: FBX 46,022 bytes `; FBX 7.4.0` importing 312
  triangles with UVs, textured OBJ set 26,854 / 202 / 196,947 bytes (PNG 256 x 256) re-importing the same face
  count, textured glTF 282,224 bytes, textured GLB 212,172 bytes. Limits: textured exports bake cloth fabric
  paint only; the OBJ set downloads three files.

## [Unreleased] - 2026-12-27 round 6: 3D rotation, window snapshots, mesh state, piece ops, high-res cost

Five roadmap gaps in one branch (desktop and web in the same turn). Workspace tests 281 -> 295 (0 failed);
cargo fmt --check and clippy `-D warnings` clean; local wasm 1,767,597 -> 1,795,590 bytes (+27,993), SHA-256
`ed80b988…a11420`; live Pages build for 2.7.0-web.8 (CI toolchain, `build.json` at commit `dbc239f`)
1,795,014 bytes, SHA-256 `21b8c97e…4eb6d8`; web check 180 -> 194 (see below).

- **3D rotation handle (desktop and web).** The selected piece gets a rotation knob 30 px above its 3D move ring
  (`DRAG3D_ROT_OFFSET_PX = 30` desktop, `DRAG3D_ROT_OFFSET_PX` in `app.js`). Dragging it maps the pointer vector
  from the ring through the inverse handle basis into pattern millimetres and turns the piece about its own pattern
  mean (outline bounding-box centre, the same pivot as the 2D knob) in the cloth plane. Each frame is one
  `transform_selection` edit on the pointer-down pattern; release adds one undo step, flags the stale result and the
  message reads `Rotated piece '<id>' on the 3D cloth by N deg around (x, y) mm in one edit`. Desktop test
  `drag3d_rotation_knob_turns_the_piece_in_one_edit_and_undo_restores_it`: asked 40 deg, measured within 0.01 deg,
  radius preserved within 1e-6 mm, undo restores the pattern exactly. Web check asks 40 deg through the knob and
  measures the piece start turn about the pivot within 0.1 deg (tolerance stated in the check name), then confirms
  the re-simulated particle positions are bit-identical after undo. Limits: moves the whole selected piece only
  (no individual point or trim handle in 3D), no multi-select in the 3D view, angle wraps at +/-180 deg.
- **egui_kittest desktop window snapshots.** `egui_kittest 0.38.1` (`eframe`, `snapshot`, `wgpu`) as a dev-dependency
  of `muslin-app`; `src/window_tests.rs` builds the real `MuslinApp` at 1440x900 light and renders the real 3D
  viewport with wgpu before each snapshot. Four committed reference images in
  `crates/muslin-app/tests/snapshots/`: `desktop-pattern-list.png` (349,439 B), `desktop-2d-view.png` (196,775 B),
  `desktop-3d-view.png` (382,753 B), `desktop-properties-panel.png` (351,310 B). `kittest.toml`: output path
  `tests/snapshots`, threshold 0.6, `max_failed_pixels` 500 on Linux. Ubuntu CI compares all four and passes;
  Windows CI measured 2,881 to 3,317 pixels above the 1.0 threshold against the Linux references (text
  rasterisation and viewport differences), so on non-Linux systems the tests skip with a printed message unless
  platform references are generated there with `UPDATE_SNAPSHOTS=1`. Update command: `UPDATE_SNAPSHOTS=1 cargo test -p muslin-app --locked window_snapshot --
  --test-threads=1`. A corrupted reference fails the test. If no wgpu adapter exists, or the OS is not Linux (no platform
  references committed), the test prints a skip line and returns; on Linux with an adapter it never skips silently. AccessKit name check is off because the app has 27
  unlabelled combo boxes; comparison is pixel-based. Also fixed a real bug: `primer::apply` cached the installed style
  in a process-global `OnceLock`, so a second egui `Context` in one process (every test after the first) never got
  the Primer style; the key now lives in the context's temp data. macOS/Windows snapshots were not run here.
- **Mesh state option for OBJ, glTF and GLB.** `MeshState { Draped (default), Flat }` on `ObjOptions.mesh_state` and
  `GltfOptions.mesh_state`. `Draped` is the unchanged final simulated particle positions; `Flat` writes the pattern
  rest positions in the pattern plane (Z = 0, metres) from `pattern_positions_mm`, clears captured frames (no baked
  animation) and includes the seam-allowance offset outline and pleat/dart rest offsets because the meshed positions
  already contain them. OBJ header says `# mesh state: draped (...)` or `# mesh state: flat pattern (...)`; glTF/GLB
  record `asset.extras.meshState` = `draped` or `flat`. Contents: cloth triangles, UVs, normals, per-fabric
  materials and cloth-bound trims/buttonholes. Not included: avatar body, floor, sewing thread, collar hardware
  outside the cloth, simulation frames for flat. CLI `muslin export --mesh-state draped|flat`, batch
  `export ... mesh_state=...`, MCP `export_mesh` `mesh_state`, app Export dialog Mesh state selector, web Export panel
  selector (buttons send `obj:draped`/`obj:flat` etc. to `tm_export`). Core tests `v26_mesh_state`: draped vs flat OBJ,
  glTF/GLB extras, and a 15 mm seam allowance making the flat pattern 30 mm wider; CLI test covers `--mesh-state` and
  batch; app test `export_mesh_state_draped_and_flat_differ_in_obj_and_gltf`; web check compares flat (all Z = 0,
  header) and draped (non-zero Z) OBJ and glTF meshState.
- **Piece operations (desktop and web, one undo step each).** Core `edit::mirror_piece` reflects a piece about the
  vertical line through its outline bbox centre, reverses the closed outline to keep counter-clockwise winding,
  reverses seam segment lists, maps notches `t -> 1 - t`, reflects internal lines, darts, pleats (and flips
  `fold_direction`), pin/tack points, buttonhole centres/angles (`180 - angle`) and seam-attached trim start
  (`seam_length - start`); ids, names, layer and sewing relations stay. `edit::duplicate_piece` creates a copy with a
  required new id and new name and does not copy trims, buttonholes, pins, tacks, pleats or sewing. `edit::grade_set`
  replaces the pattern with the XS-XXL graded nest (`@{size}` ids) in one edit. Desktop: `Duplicate` (new-name field)
  and `Mirror` buttons in the Selected piece card; `Grade all six sizes` in the Grading panel. Web: `#btn-duplicate-piece`
  now sends `duplicate_piece` using the name field (or a numbered name), `#btn-mirror-piece`, `#btn-grade-set` with a
  nest-gap field. CLI `duplicate-piece`, `mirror-piece`, `grade-set`; batch commands; MCP `edit_piece` actions
  `duplicate_piece`, `mirror_piece`, `grade_set`. Tests: core `v26_piece_ops` (3), CLI `v26_cli` (2), app
  `mirror_duplicate_and_grade_set_are_one_undo_step_each`, web checks for duplicate/new name, mirror centre, grade-all
  nest and undo restore. Limitations: mirror is only vertical about the piece's own centre line; duplicate carries
  the pattern markings listed above but no attachments; grade_set uses the core base-size table (M) and the previous
  pattern is replaced (the base-size copy is the M copy).
- **High-resolution drape cost, measured.** Same garment `tshirt_avatar_60` (examples/tshirt.muslin, avatar, 60 steps)
  at 25 mm (current) and 18 mm (one step up), release CLI on host `1ufca7ihya` (4 logical CPUs, Intel Xeon E-2386G,
  Linux x86_64, Muslin 2.4.0), 3 runs each: particles 1,410 -> 2,637 (x1.87); triangles 2,518 -> 4,861 (x1.93);
  simulation wall median 114.2 -> 215.6 ms (x1.89), 1.903 -> 3.594 ms per step; process peak RSS 15.1 MiB both;
  bench in-process median 126.4 ms wall / 120.0 ms CPU / 9.38 MiB at 25 mm (hash `3ab2837072a18f9a`). Observed quality
  numbers in the scene: stitch gap max 1.042 -> 3.225 mm, mean 0.076 -> 0.115 mm. Honest limit: no browser frame-rate
  or WASM solver timing was measured (CPU-only VM); 60 fps needs <= 16.7 ms per frame including WASM and rendering,
  so the higher resolution is not claimed to hold 60 fps in the browser. Details: `docs/benchmarks/v2.8.0-drape-resolution.md`
  and `.json`, section in `docs/PERFORMANCE.md`.
- Not done: hardware GPU, macOS/Windows platform-specific snapshot references, 3D handles for individual points or trims, browser frame-rate
  measurement, binary FBX, signed/notarised macOS builds.

## [Unreleased] - desktop eframe/egui 0.38 and wgpu 30

- CI follow-up on the same PR:
  - Windows `dx12` build: `wgpu-hal 30.0.2` and `gpu-allocator 0.28.0` both accept
    `windows >=0.53, <=0.62`, but the upgraded `Cargo.lock` kept a stale `windows 0.58.0`
    entry for `gpu-allocator` while `wgpu-hal` resolved `windows 0.62.2`, giving
    `error[E0308]: mismatched types ID3D12Device` at
    `wgpu-hal-30.0.2/src/dx12/suballocation.rs:83` (and
    `ResourceCategory: From<&D3D12_RESOURCE_DESC>` at line 299). The fix is a lockfile
    refresh (`cargo check` after dropping the stale entry): `Cargo.lock` now has one
    `windows 0.62.2`, shared by `gpu-allocator` and `wgpu-hal`; `dx12` stays enabled and
    `cargo tree --target x86_64-pc-windows-msvc -i windows@0.62.2` lists both.
  - `screenshot.rs` calls `free_texture` for `textures_delta.free` and `clear()` on both
    `TexturesDelta` values. epaint 0.38 panics on drop with unapplied deltas
    (`Dropped TexturesDelta with 71 unapplied deltas`), which failed the Linux screenshot
    job and the editor `--screenshot` run.

**Desktop dependency upgrade (item 4): `muslin-app` eframe/egui/egui-wgpu 0.31.1 → 0.38.1 and
wgpu 24 → 30, together with `muslin-render` wgpu 24 → 30.** Workspace version stays `2.4.0`;
the web build and wasm are unchanged.

- **Versions after:** `eframe 0.38.1`, `egui 0.38.1`, `egui-wgpu 0.38.1`, `wgpu 30.0.2` (in
  both `muslin-app` and `muslin-render`; `Cargo.lock` has one wgpu, 30.0.2). Before:
  eframe/egui/egui-wgpu 0.31.1, wgpu 24.0.5.
- **`muslin-render` wgpu 30 changes:** `Instance::new(InstanceDescriptor)` by value with
  `new_without_display_handle()`, `RequestAdapterOptions.apply_limit_buckets`, fallible
  `request_adapter` (`.ok()` then fallback), single-argument `request_device` with
  `experimental_features` and `trace`, `PipelineLayoutDescriptor` `Some` bind group layouts
  and `immediate_size`, `Some` vertex buffer layouts, `multiview_mask`, `depth_slice`,
  `DepthStencilState` `Option` depth fields, line pipeline bias set to
  `DepthBiasState::default()` (wgpu 30 rejects depth bias on line topology),
  `PollType::wait_indefinitely()`, fallible `get_mapped_range()`.
- **`muslin-app` egui 0.38 changes:** `eframe::App::ui(ui, frame)` replaces `update(ctx, frame)`;
  `MuslinApp::ui` takes `&mut egui::Ui`; `TopBottomPanel`/`SidePanel` become `egui::Panel`
  (`top`, `bottom`, `left`, `right`) with `exact_size` and `.show(ui, …)`; `CentralPanel::show(ui, …)`;
  `ctx.screen_rect()` → `ctx.content_rect()`; `ctx.wants_keyboard_input()` →
  `ctx.egui_wants_keyboard_input()`; `primer::apply` uses `ctx.style_of(theme)` /
  `ctx.set_style_of(theme, style)` and drops removed `Visuals::code_bg_color`; `Ui::id()` →
  `Ui::scope_id()`, `Id::new` → `Id::unique`; `ColorImage::new([px, px], pixels)`;
  `ctx.run` → `ctx.run_ui`; `egui_wgpu::Renderer::new(device, format, RendererOptions)` and
  `textures_delta.set` entries are lists of `ImageDelta`; screenshot wgpu 30 fields as above.
- **Tests:** workspace 279 → 280: new
  `seam_allowance_edits_are_one_undo_step_each` (piece rule 12.5 mm and edge rule 16.0 mm
  each one undo step; two undos restore the pattern; redo restores both; an unknown edge is
  rejected with no history entry). `muslin-render` 5 tests pass on wgpu 30 (lavapipe).
- **Not done:** item 5 opencodepers-ui adoption; opencodepers-ui is pinned at `f01f0e1`
  (v0.2.0) and must not use the unpushed local v0.9.0. Desktop live GUI session not checked
  (unit tests, clippy, fmt only); hardware GPU, Firefox, Safari, iOS and real phones not tested.

### Item 5: opencodepers-ui v0.2.0 adoption (pinned `f01f0e1`)

- **Dependency:** `muslin-app` now depends on
  `opencodepers-ui = { git = "https://github.com/opencodepers/opencodepers-ui", rev = "f01f0e1047a3a6d803ffadadde6b02ff4daf5216" }`
  (v0.2.0, 23 components, the pushed `main`). The unpushed local v0.9.0 is not used.
- **Wiring:** `primer::apply` builds `opencodepers_ui::Theme::new(MUSLIN, Mode::Light|Dark,
  Density::Compact)`, calls `opencodepers_ui::install(ctx, &kit)` (tokens, density, kit fonts
  Source Sans 3 / Source Code Pro and kit widget styles), then maps the kit palette onto
  Muslin's semantic `Palette` (`from_kit`); `palette()` returns the kit-mapped palette.
  Control sizing in `apply` comes from kit metrics: `interact_size` height `metrics.control`
  (26 px), button padding x `metrics.pad` (9 px), icon spacing `metrics.gap` (5 px), icon
  width `metrics.icon` (14 px). Muslin custom widgets stay, painted from the kit tokens.
  Added `fg_on_danger` (on_danger) so danger-button text is no longer tied to primary fill colour.
- **Measured fills before (Muslin Primer constants) → after (kit tokens, `MUSLIN` accent #B8307A):**
  - Light: canvas #FFFFFF → #E1E1E1; surface/muted #F6F8FA → #F5F5F5; control rest #F6F8FA →
    #FFFFFF; accent fill #0969DA → #B8307A; text #1F2328 → #222222; muted text #59636E →
    #505050; danger text #D1242F → #AD2027 (kit `danger_text()` darkened 14% to meet AA on the
    lighter canvas as well as surfaces; kit default `danger_text()` on light canvas was 4.24:1).
  - Dark: canvas #0D1117 → #1D1D1D; surface/muted #151B23 → #323232; control rest #212830 →
    #505050; accent fill #1F6FEB → #B8307A; text #F0F6FC → #EFEFEF; muted text #9198A1 →
    #C4C4C4; danger text #F85149 → #F3C3C5 (kit `danger_text()` lightened 45% so it meets AA
    on the #505050 control fill too; kit default `danger_text()` on dark control was 3.44:1).
- **Measured WCAG contrast ratios before → after** (audit test `ui_kit_wcag_audit_before_and_after`
  in `primer.rs`, relative-luminance formula, light / dark):
  - body text on canvas 15.80 / 17.39 → 12.17 / 14.66 (AA 4.5)
  - muted text on surface 5.74 / 5.94 → 7.40 / 7.35 (AA 4.5)
  - accent text on canvas 5.19 / 6.11 → 5.76 / 9.96 (AA 4.5)
  - danger text on canvas 5.24 / 5.65 → 5.33 / 10.78
  - danger text on surface 4.93 / 5.16 → 6.39 / 8.20
  - danger text on control 4.93 / **4.44** → 6.97 / 5.15 (was below AA on dark control)
  - white on primary 4.52 / 4.63 → 5.61 / 5.61
  - white on primary hover 4.94 / **4.08** → 6.82 / 6.82 (was below AA on dark)
  - white on primary active 5.49 / **3.61** → 8.32 / 8.32 (was below AA on dark)
  - white on danger 5.36 / 4.61 → 5.55 / 4.66; hover 5.36 / 4.61 → 6.44 / 5.55; active 7.87 / 6.45 → 7.41 / 6.53
  - focus ring on canvas (UI, 3.0) 5.19 / 4.08 → 5.76 / 9.96
  - strong border on surface (UI, 3.0) 3.24 / 3.26 → 3.94 / 3.25
  - Pairs below AA before (3): dark danger text on control 4.44:1, dark white on primary
    hover 4.08:1, dark white on primary active 3.61:1. After: 0 of 42 pairs below AA.
- **Control sizes before → after:** egui `interact_size` 40 × 32 px (`CONTROL_MEDIUM`),
  small buttons 28 px (`CONTROL_SMALL`) → 40 × 26 px (kit `Density::Compact` control 26 px),
  button padding x 12 px → 9 px, icon spacing 8 px → 5 px, icon width 16 px → 14 px.
  Muslin `paint_button` custom height stays 32 px; all controls are ≥ 24 px (WCAG 2.5.8 AA).
- **Tests:** workspace 280 → 281 (`ui_kit_wcag_audit_before_and_after` added; it asserts the
  kit-mapped palette has no pair below AA and controls are ≥ 24 px).
- **Not done / limits:** desktop live GUI window still not viewed on a display; audit covers
  the token pairs listed above, not every painted pixel; kit is v0.2.0 (23 components), not
  local v0.9.0.

### Web saved-.muslin 3D drag test

- `web/scripts/check-web.mjs` 3D cloth drag section: replaced the placeholder reload note
  with two assertions: (1) after a second 3D drag (+50 mm), Save `.muslin` writes the moved
  start, reloading the file gives that exact start as a `file`-origin pattern with no undo
  history and no result; saved start (−250.00, −0.00) mm, reloaded start (−250.00, −0.00) mm;
  (2) after reload, Run, then a fresh 3D drag moves the loaded piece by +30 mm
  (−250 → −220 mm) as one undo step and one undo restores −250.00 mm exactly.
- Local headless Chromium run: **180/180 checks pass** (`web/checks/report.json`).
  Web app/wasm unchanged, so live version stays **2.7.0-web.7** (1,767,021 bytes live,
  1,767,597 bytes local wasm; figures unchanged).



**Desktop app: the 2D multi-select and rotation that the web build has since
2.7.0-web.6.** Workspace version stays `2.4.0`; the web build and wasm are
unchanged in this change.

### Added

- **Desktop 2D multi-select (`crates/muslin-app/src/app.rs`,
  `crates/muslin-app/src/selection.rs`):** shift+click toggles outline points,
  darts (apex or leg midpoint), trims (2D mesh centre), buttonholes (2D mesh
  centre) and pieces (interior hit). The selection draws a ring on each selected
  item, a centre handle (drag = move) and a rotation knob **44 px** above the
  centre (drag = rotate around the selection bounding-box centre). Delete or
  Backspace deletes the whole selection. Each action is one core
  `transform_selection` or `delete_selection` call and one undo step; undo and
  redo keep a valid selection; opening a `.muslin` file clears the selection and
  resets history, and a move after reload undoes back to the loaded geometry.
- **Tests (`crates/muslin-app/src/app.rs` and `selection.rs`):**
  `desktop_selection_rotates_and_moves_points_with_one_undo_step_each` (two
  shift-clicked points, knob at centre − 44 px, rotation by 40.00°, geometry
  equals the rotated coordinates within 0.001 mm, undo restores and redo
  re-applies; centre drag by (+40, −25) px at zoom 0.5 moves both points by
  (+80, +50) mm, undo restores; history grows by one per action);
  `desktop_selection_deletes_trim_buttonhole_point_and_piece_with_undo_and_reload`
  (trim + buttonhole + point + piece selected by hit tests, Delete removes 4 in
  one edit (trims 3 → 2, buttonholes 5 → 4, pieces 6 → 5, pocket 4 → 3
  segments), undo restores all in one step; deleting a point on a seam line is
  refused with no change and no history entry; a saved `.muslin` reloaded with
  `replace_pattern`, one point moved 60 mm at zoom 0.5 and undone back to the
  loaded pattern with the selection still valid);
  `selection_helpers_cover_trim_and_buttonhole_centres_and_validity`.
- **Hint text:** the Select tool hint now names shift+click, the centre and
  44 px rotation handles and Delete.

- **Desktop 3D cloth drag handle (`crates/muslin-app/src/app.rs`):** in the 3D
  view a ring appears on the selected piece's cloth at the mean of its particles
  from `SimulationResult.pieces[].particle_range`; drag it to move the piece.
  The handle is projected with `muslin_render::project_to_viewport`; the drag
  screen vector is solved through the camera Jacobian at world X and Z (probes
  0.01 m apart) to a pattern-space translation in mm and applied as one
  `transform_selection` piece move. One undo step per drag; the handle follows
  the cloth after re-simulation. A drag within 14 px of the handle takes priority
  over camera orbit. Tests:
  `desktop_3d_drag_moves_selected_piece_and_undo_restores_particles_exactly`:
  handle projects into the viewport; a screen drag for +50 mm pattern X moves
  the piece start by +50 mm (tolerance 0.05 mm); piece particle mean X moves
  more than 0.04 m after re-simulation (measured in the desktop test); history
  grows by one; re-simulated particle positions after undo equal the baseline
  exactly (0.0 m tolerance); a saved `.muslin` reloaded in a fresh app takes a
  fresh 3D drag as one undo step and undo restores the loaded pattern with
  particle positions equal to the baseline exactly.
- **Web 2.7.0-web.7:** `tm_simulate` JSON adds `pieceRegions` (`id` and
  `particles` range) and the 3D view draws the same handle on the selected
  piece's cloth; drag solves the camera Jacobian in CSS pixels and sends one
  `transform_selection` piece edit (one undo step). Web check adds 6 assertions
  (handle sits at projected particle mean, +50 mm drag with one undo step,
  cloth particle mean X moved (+0.0352 m measured), undo restores pattern and
  re-simulated particle positions bit for bit, saved-pattern state, no console
  errors). Local wasm 2.7.0-web.7: 1,767,597 bytes.

### Not done (honest)

- Item 4 (egui 0.31.1 → 0.38 and wgpu 24 → 30 migration for
  `opencodepers-ui`): not started this turn because items 1–3 took the whole
  budget. `muslin-app` and `muslin-render` stay on wgpu 24, `muslin-app` on
  eframe/egui 0.31.1.
- Item 5 (adopt `opencodepers-ui`): blocked by item 4; not started.
- Seam-allowance undo is not separately tested. The 3D drag handle moves the
  piece in the pattern X/Y plane only (world Z component is ignored).
- Untested: hardware GPU, Firefox, Safari, iOS, a physical phone; the desktop
  3D drag was verified by unit tests (projection, start position, history,
  particle positions) and clippy/fmt, not by a live GUI mouse drag.

## [2.7.0-web.7] - 2026-12-27

**3D cloth drag handle: drag the selected piece on the cloth as one edit and
one undo step.** Web tag `web-v2.7.0-web.7`; workspace version stays `2.4.0`.

- **Wasm (`crates/muslin-web/src/lib.rs`):** `tm_simulate` JSON adds
  `pieceRegions`: one `{id, particles: [start, end)}` entry per result piece
  region.
- **Web (`web/src/app.js`, `web/src/app.css`):** the 3D view shows a ring
  (`#drag3d-handle`) on the selected piece's cloth at the mean of its
  `pieceRegions` particles, projected with the same `cameraMatrices` as the
  mesh. A drag within 14 CSS px of the ring takes priority over orbit; the
  screen vector is solved through the camera Jacobian at world X and Z (0.01 m
  probes) to a pattern-space translation and sent as one
  `transform_selection` piece edit (one undo step, clears the stale result like
  every other edit).
- **Check (`web/scripts/check-web.mjs`):** new section "3D cloth drag handle"
  with 6 assertions: handle element sits at the projected particle mean (same
  px), a real mouse drag moves `front` by (+50.00, 0.00) mm with undo depth +1
  and the result cleared, re-simulated cloth particle mean X moves +0.0352 m
  (threshold 0.03 m), undo restores the pattern and the re-simulated particle
  positions bit for bit, a second 3D drag leaves a normal pattern state, no
  console errors. Check total 179/179.
- **Wasm size:** local release build 2.7.0-web.7 = **1,767,597 bytes**, SHA-256
  `49e790f68894d0a417689d04cddc2ae5a17a8ae80f3b616328af6729a515a7bc`.
  Live Pages build (CI toolchain, verified at commit `5f06e51`): **1,767,021 bytes**,
  SHA-256 `209daaa5c747ce0e9290bf6b99714b360a594a1e84c2926342209360ab70e395`.

## [2.7.0-web.6] - 2026-12-27

**2D multi-select, rotation handles, move and delete as one edit; seam
allowance proven in the 3D drape and glTF/GLB export** at
<https://opencodepers.github.io/muslin/> (tag `web-v2.7.0-web.6`). Core + wasm
+ web JS/checks. Desktop workspace version stays `2.4.0` (no desktop UI change).

### Added

- **Core selection edits (`crates/muslin-core/src/edit.rs`):** `SelectionItem`
  (`Point`, `Piece`, `Dart`, `Trim`, `Buttonhole`), `SelectionTransform`
  (`rotate` around a pivot or `translate` by an offset), `transform_selection`
  and `delete_selection`, each one validated edit (all or nothing) exported
  from `muslin_core::edit`. `delete_selection` removes points, darts, trims,
  buttonholes and pieces, skips points/darts on pieces that are also deleted,
  clears button-trim links when a buttonhole goes, and refuses a point whose
  segment a seam line uses. `remove_point` keeps a closed outline's start in
  sync when the first segment is removed.
- **Wasm (`crates/muslin-web/src/lib.rs`):** `tm_edit` ops
  `transform_selection` and `delete_selection` with a `selection` array
  (`point`, `piece`, `dart`, `trim`, `buttonhole`).
- **2D view (`web/src/app.js`):** shift+click toggles a point, dart, trim,
  buttonhole or the piece under the pointer; the selection draws a centre
  handle (drag = move) and a rotation knob 44 CSS px above the centre (drag =
  rotate around the selection bounding-box centre); Delete/Backspace and the
  panel buttons delete all or rotate 90°. One action = one core edit = one undo
  step; undo/redo keep a valid selection; `.muslin` save, reload and reopen
  then move + undo works (`origin: file`).
- **Seam allowance in 3D and export:** verified, no geometry change needed:
  the cloth mesh is built from the offset panel outline. New test
  `crates/muslin-core/tests/v25_seam_allowance_export.rs`: 15 mm allowance on
  a panel, particles 99 → 103, triangles 160 → 164, pattern width 300 → 330 mm,
  glTF vertices 99 → 103, GLB 8,472 → 8,712 bytes. New browser check on the
  panel template: particles 196 → 212, triangles 312 → 340, glTF vertices
  [196, 196] → [212, 212], glTF 19,554 → 21,043 bytes, GLB 15,152 → 16,276
  bytes.
- **Tests:** `crates/muslin-core/tests/v25_selection.rs` (3 tests). Workspace
  tests 271 → 275. Browser check 156 → 173 checks in `web/scripts/check-web.mjs`
  (2D multi-select section + seam allowance in 3D/export section).

### Fixed

- `edit::remove_point` left a closed outline's `start` stale when the first
  segment was removed; it now syncs `start` and the last segment end.

### Design system

- `opencodepers-ui` now exists at <https://github.com/opencodepers/opencodepers-ui>.
  Tag `v0.1.0` is commit `7e8cac6fc7a433adb739ce981c0d655e93c001e4` ("OpenCodePers
  design system for egui desktop apps"). What the repo contains at that tag:
  one crate `opencodepers-ui` with `tokens.rs`, `theme.rs`, `fonts.rs`,
  `primitives.rs`, `components/` (button, dropdown, icon_button, number_input,
  section, slider, tabs, text_input, toggle, tooltip), a showcase crate, and
  docs `theming.md`, `components.md`, `next-batch.md`, `typography.md`,
  `ux.md`. It already carries a `MUSLIN` accent role and `Theme::new(...,
  Mode, Density::Compact)` plus `install(&ctx, &theme)`. `docs/next-batch.md`
  lists ten items as **not started**: splitters, toolbar, tree view, context
  menu, popover, dialog, property inspector, vector input, seed control,
  command palette.
- **Not adopted in this release.** It requires **egui 0.38** ("Your app must
  use egui 0.38. Two egui versions cannot share widgets"). Muslin's desktop app
  uses eframe/egui 0.31.1 and wgpu 24 (`crates/muslin-app`, `crates/muslin-render`);
  eframe 0.38.1 needs wgpu ^30. Pin-and-map alone cannot compile against
  0.31, so adoption needs an egui 0.31 → 0.38 and wgpu 24 → 30 migration of the
  desktop app and renderer first. That migration was not done in this turn;
  the desktop app keeps its egui defaults.

### Measured (local release build, this machine)

- Local wasm 1,745,014 → **1,766,579 bytes** (+21,565), SHA-256
  `112cfd8290542ed086f9b88f532aa37bf72041d6f0ac8f21da09bfa85ca88e9f`.
  Live Pages wasm size for 2.7.0-web.6: recorded in `README.md` after deploy.
- Browser check 173/173 in headless Chromium with SwiftShader (1440 and 390 px,
  dark and light, WebGL 1); `cargo fmt`, clippy `-D warnings` and
  `cargo test --workspace --locked` (275 passed) clean.

### Limits

- Multi-select: points, pieces, darts, trims, buttonholes only (no pins,
  tacks, seam allowances or pleats). Rotation pivot is the selection
  bounding-box centre only. A rotated trim's offset must stay within
  [−200, 200] mm or the core refuses the edit. Deleting a point used by a seam
  line is refused.
- No 3D drag handles; desktop has no multi-select/rotation UI; desktop undo
  covers only existing handles. Hardware GPU, Firefox, Safari, iOS and a
  physical phone are untested.

## [2.7.0-web.5] - 2026-12-26

**Muslin Web: trims painted in their chosen fabric material colour in the 2D
and 3D views** at <https://opencodepers.github.io/muslin/> (tag
`web-v2.7.0-web.5`). Small `crates/muslin-web` change plus web JS; the wasm is
rebuilt. `muslin-core` trims already stored `material` and glTF/GLB already
used the preset colour for trim materials; this release exposes that colour to
the page and paints it.

### Added

- **Core colour in the wasm output (`crates/muslin-web/src/lib.rs`):**
  `tm_attachments` trim records now include `"material"` and `"color"` (the
  linear RGB base colour from `FabricKind::material().base_color`), and
  `tm_simulate` trim records include `"color"` next to `"material"`.
- **2D pattern view (`web/src/app.js`):** each trim mesh is filled with the
  sRGB form of its preset base colour (linear to sRGB, the same encoding a
  glTF viewer uses for `baseColorFactor`), not the old per-kind colours
  (yellow button, cyan zipper, magenta piping). `linearToSrgb` is used only
  for the 2D canvas; the attachment summary records `material`, `colorLinear`
  and `rgb` for checks. Buttonholes stay red.
- **3D drape view:** each simulated trim body is uploaded in the linear preset
  base colour and lit by the same cloth shader as before, instead of the kind
  colour. The thread/teeth accent stays the dark brown and `trim_thread` in
  glTF/GLB stays `[0.86, 0.84, 0.76]`. Buttonhole frames stay red.
- **Status and docs text:** limits line, Pattern panel note, Status dialog,
  `web/README.md`, `README.md` and `docs/ROADMAP.md` now say trims are painted
  in the chosen fabric preset base colour in both views.
- **Test (`crates/muslin-core/tests/v24_trim_material.rs`):** all 20 fabric
  presets have a base colour in 0..1 and all 20 colours are distinct; glTF and
  GLB export (JSON chunk) carry each trim preset's `baseColorFactor`, bind
  `trim_<id>` body primitives to `fabric_<material>`, and keep `trim_thread`.

### Honest limits

- Only the flat base colour of the fabric preset is shown. Texture, sheen,
  roughness and metallic are not drawn in the web views; the 3D view uses the
  page's simple cloth lighting, not a PBR BRDF. glTF/GLB keep the full PBR
  material factors for viewers.
- No colour is invented: all 20 presets in `muslin_core::fabric` have a base
  colour and the tests check all 20 are distinct. Some are close or very
  light: organza (0.92, 0.88, 0.92) and tulle (0.90, 0.86, 0.92) differ by
  about 0.02 per channel, and chiffon, organza, tulle, linen, canvas, fleece
  and cotton poplin are pale neutrals that can look near-white, especially in
  the 3D lit view and the light theme.
- On the 2D canvas the 0.94 alpha fill and the dark triangle strokes change
  pixels from the pure preset sRGB value; the check counts pixels within 24
  of the preset colour. The narrow silk piping on the edited test pattern has
  no counted pixels there (its fill is covered by triangle strokes at that
  zoom), so silk is checked by its recorded rgb and the 3D colour, not by a
  2D pixel count.
- Buttonholes have no fabric material in the core; they stay red in both
  views. Thread and zipper teeth keep the single accent colour.

### Numbers

- Local release wasm: **1,745,014 bytes** (1,704 KB), SHA-256
  `18d5e13bd8eb1764b441d6e1ff772f41eb19ca66a8b3b37960b3413cdc63c666b`
  (2.7.0-web.4: 1,744,053 bytes; **+961 bytes** for `material`/`color` in the
  attachment JSON and `color` in the simulated trim JSON).
- Browser check: **152/152 → 156/156** (4 new checks: 3D preset colours, 2D
  preset colours and pixel counts, glTF colours, GLB colours). 2D pixels within
  24 of preset sRGB on the edited test pattern: leather 65, denim 441, nylon
  855; old kind colours within 20: 0, 0, 0. 3D simulated trim materials:
  denim, leather, silk, nylon (plus leather and nylon on the added trims).
  glTF and GLB `baseColorFactor`: leather `[0.23, 0.16, 0.12, 1]`, nylon
  `[0.16, 0.22, 0.28, 1]`, silk `[0.72, 0.30, 0.36, 1]`, denim
  `[0.19, 0.29, 0.43, 1]`, `trim_thread` `[0.86, 0.84, 0.76, 1]`; `trim-1`
  body `fabric_leather`, `trim-2` body `fabric_nylon`.
- Workspace tests: 269 → **271 passed, 0 failed** (2 new tests in
  `v24_trim_material`). fmt and clippy pass.
- Share links unchanged: 436 / 535 / 1,098 / 968 chars. Layout 1440/1440 and
  390/390, no clipped text. Opening drape unchanged: 60 steps / 196 particles /
  312 triangles.
- Live Pages build: 1,743,477 → **1,744,438 bytes** (+961 on the CI toolchain,
  as predicted), SHA-256
  `4346b24ff9c51feea714cb17d2e902da4d30fe09408b0dcf544b76acf1193a95`,
  commit `e1b320a`, tag `web-v2.7.0-web.5`; Pages workflow success.
- Live verification on <https://opencodepers.github.io/muslin/> (headless
  Chromium with SwiftShader, 1440×900 and 390×844 at 2× DPR, WebGL 2, 0
  console errors, no sideways scroll at either width): build.json, header pill
  `2.7.0-web.5 · e1b320a` and wasm bytes/SHA-256 match the tag; Status dialog
  has the new colour text and limits (base colour only, light presets, organza
  and tulle close, all 20 presets have a colour, buttonholes red) and no old
  "by kind" text; limits line names trims painted in the base colour of the
  20 presets. Ensemble 2D: 8 ring handles (3 trims, 5 buttonholes); trim rgb
  denim (121, 147, 175), leather (132, 111, 97), silk (221, 149, 162); canvas
  pixels within 24: desktop denim 705, leather 100, silk 244; phone denim 461,
  leather 6, silk 166; old kind colours 0 at both widths. Ensemble drape 3D:
  trim bodies denim, leather, silk with linear preset colours, buttonholes red.

### Design system

- `opencodepers-ui` still did not exist (GitHub API 404 on 2026-12-26), so it
  is not adopted here.

## [2.7.0-web.4] - 2026-12-26

**Muslin Web: draggable trim and buttonhole handles in the 2D pattern view** at
<https://opencodepers.github.io/muslin/> (tag `web-v2.7.0-web.4`). Web JS/CSS
only (`web/src/app.js`, `web/src/app.css`, `web/scripts/check-web.mjs`); no
Rust or wasm change, so the wasm stays 1,744,053 bytes in the local release
build.

### Added

- **Ring handles in the 2D pattern view (`web/src/app.js`):** every trim and
  every buttonhole has one ring handle. A trim handle sits at the centre of
  that trim's core-built 2D mesh (`tm_attachments`); a buttonhole handle sits
  at its centre (`at`). A pointer down within 16 CSS px of a handle starts a
  drag (handles are hit before outline points). The drag selects that trim or
  buttonhole in the Pattern panel and picks its piece, draws a larger ring and
  translates the trim/buttonhole preview mesh under the pointer, and on release
  calls `muslin_core::edit` once, so one drag is one edit and one undo step.
- **Trim drag = new start along the edge, new offset from the edge:** the
  page flattens the trim's attachment edge (the seam line's segments or the
  internal line, with the same 10-step cubic sampling as the 2D view) and
  projects the pointer onto it with the core's left-normal convention. New
  start = old start + (pointer arc length - grabbed handle arc length), clamped
  to 0..edge length; new offset = old offset + (pointer signed distance - handle
  signed distance). Values are rounded to 0.1 mm and sent through `set_trim`
  with the trim's name, kind, attach, material, spacing, size and zipper open
  fraction kept. Spacing, size, angle and the attachment edge do not change.
- **Buttonhole drag = new centre:** the pointer delta in millimetres (0.1 mm
  rounding) moves `at` through `set_buttonhole`; angle and length stay as they
  were.
- **Undo and redo:** one undo button press restores the old trim start/offset
  or buttonhole centre, one redo press re-applies the drag. `touch-action: none`
  on `#viewport2d` lets the same drag work with touch pointers; a double-click
  or a release with less than 0.2 mm of movement cancels without an edit.
- **Status and docs text:** the Status dialog, limits line, Pattern panel note
  and `web/README.md` state that the handles are draggable and what a drag can
  and cannot change.

### Check fix

- `sameUvPairs` in `web/scripts/check-web.mjs` now compares UV multiset pairs
  with a 1e-5 tolerance (bucket by u, match v) instead of comparing two sorted
  lists. A plain sorted compare pairs tied coordinates wrongly when a 6-decimal
  OBJ value rounds one 1e-5 unit away; that made the manual-UV OBJ export check
  fail on 12 of 3,573 corners while the OBJ was correct (same UV multiset as
  the UV document: 0 missing, 0 extra, verified from the dumped OBJ and UV
  document). Exports and wasm did not change.

### Honest limits

- A trim handle moves only the trim's start along its attached edge and its
  offset from that edge. It cannot change the attachment edge, spacing, size or
  angle; there is no rotation handle, no multi-select drag and no dragging in
  the 3D view. Start is clamped to the edge length; offset can be negative
  (other side of the edge).
- The preview mesh follows the pointer rigidly. On release the core recomputes
  the placement along the edge; on a curved edge the released handle can land
  slightly away from where the preview was, because the trim's mesh centre is
  projected onto the edge.
- `trim-1` handle test dragged a button trim; the same code path is shared by
  zipper and piping trims (all use `set_trim` and the edge projection). The
  check covers one buttonhole and one button trim drag, not every kind.

### Sizes and numbers

- Local release wasm: **1,744,053 bytes** (1,704 KB), SHA-256
  `a4493ed2a0c159798ddcde55a4d83368016da1590867958537c277b9a3db3f08`,
  unchanged from 2.7.0-web.3 (web JS/CSS only). Live Pages build: **1,743,477
  bytes** (1,703 KB), SHA-256
  `e7c1d337e185d7cb396a01e6762ce456418c64c2a3ee73522023c52e64ede2a6`, commit
  `a19db71` (CI Pages toolchain, same source; unchanged from 2.7.0-web.3).
  Verified live at 1440 x 900 and 390 x 844 in headless Chromium (SwiftShader):
  header `2.7.0-web.4 · a19db71`, WebGL 2, opening drape 60 steps / 196
  particles / 312 triangles, 8 ring handles on the default ensemble (3 trims,
  5 buttonholes), scrollWidth 1440/1440 and 390/390, the Status dialog names
  the 2D drag handles and their limits, zero console errors. Live drags on
  `ensemble` in the 2D view: buttonhole `placket-hole-1` moved (-200, 55) →
  (-137.4, 17.4) mm for a 30, 18 px pointer drag (62.6, -37.56 mm expected),
  angle and length kept, one edit; button trim `front-buttons` moved start 0 →
  0 mm and offset 0 → -54.3 mm for a 26, 12 px drag (the drag was across the
  edge), spacing and size kept, one edit. Not tested live: a physical touch
  screen, a hardware GPU, Firefox, Safari, iOS.
- Share links unchanged (same 7-edit pattern): pattern 436, run 535, plain run
  1,098, legacy v1 968 chars.
- Drag numbers from the check run at 1440 px (1 px = 0.4793 mm on this
  pattern): 11 handles (5 trims, 6 buttonholes). Buttonhole drag of 36, 24 px
  (75.12, -50.08 mm) moved `buttonhole-1` from (31, 12) to (106.1, -38.1) mm,
  error 0.017, 0.022 mm, angle 25° and length 22 mm kept, edit count +1. Trim
  drag of 32, 14 px moved `trim-1` start 4.0 → 70.8 mm and offset 1.5 →
  -27.7 mm, spacing 42 mm and size 16 mm kept, handle moved 18.66 px, edit
  count +1. Undo restored (31, 12) mm and (4.0, 1.5) mm; redo restored the
  dragged values; undo depth 1 and 2, redo 0.
- Layout: desktop scrollWidth 1440/1440, phone 390/390, no clipped text.

### Browser check

**152/152** checks pass in headless Chromium (SwiftShader); was 147/147. New
checks: one ring handle per trim and buttonhole inside the canvas; buttonhole
handle drag moves the centre by the pointer distance in millimetres with one
edit; undo and redo restore the buttonhole centre; trim handle drag sets start
and offset through `set_trim` with one edit; undo and redo restore trim start
and offset.

### Design system

- `opencodepers-ui` did not exist yet when this release was prepared
  (<https://github.com/opencodepers/opencodepers-ui> returned 404 on
  2026-12-26), so this release does not adopt the new design system. Muslin
  still uses Primer for the web page and egui 0.x defaults for the desktop app.

## [2.7.0-web.3] - 2026-12-26

**Muslin Web: trim fabric material picker and kind-specific trim controls** at
<https://opencodepers.github.io/muslin/> (tag `web-v2.7.0-web.3`). Web JS/CSS
plus a small `crates/muslin-web` change on `muslin-core` 2.4.0; the wasm is
rebuilt.

### Added

- **Trim material picker (`web/src/app.js`):** the Add trim and Edit selected
  trim forms have a Material picker with the 20 `muslin_core` fabric presets
  (`FABRICS`). `add_trim` and `set_trim` send `material`; the core validates and
  stores it in `Trim.material`. The trim list shows it, `.muslin` save/reload
  keeps it, `status().pattern.trims` and the simulated trim data report it
  (`"material"` added to the `tm_simulate` trim JSON and `status().simTrims`),
  and glTF/GLB export uses it for the trim material (`fabric_leather`,
  `fabric_nylon`, ...). Template defaults are kept (ensemble buttons leather,
  piping silk, zipper denim).
- **Kind-specific trim controls:** the Add trim form shows the zipper open
  field only for Kind = zipper; the Edit selected trim form shows Buttonhole
  link and Fasten/Unfasten buttons only for a button, Zipper open and Set
  zipper open only for a zipper, and Material plus the common fields for
  piping. Buttonhole link, fasten/unfasten and set-zipper buttons moved into
  the Edit selected trim block for the matching kind (no unused controls).
- **Starting zipper opening on add (`crates/muslin-web/src/lib.rs`):**
  `add_trim` accepts `openFraction` (0..=1, default 0; validated by
  `muslin_core::edit::add_trim`), so a new zipper can start open (the browser
  check adds one at 0.35).

### Honest limit

- The 2D and 3D views still colour trims by kind (yellow button, cyan zipper,
  magenta piping), not by material. The material is stored, saved, reported and
  used in glTF/GLB trim materials; it is not painted in the web views. The
  Status dialog and `web/README.md` say so.

### Sizes

- Local release wasm: **1,744,053 bytes** (1,704 KB), SHA-256
  `a4493ed2a0c159798ddcde55a4d83368016da1590867958537c277b9a3db3f08` (was
  1,743,710 bytes at 2.7.0-web.2; **+343 bytes**).
- Live Pages build: **1,743,477 bytes** (1,703 KB), SHA-256
  `e7c1d337e185d7cb396a01e6762ce456418c64c2a3ee73522023c52e64ede2a6` (CI
  Pages toolchain; 576 bytes smaller than the local release build, same
  source; was 1,743,198 bytes at 2.7.0-web.2). Verified live: header
  `2.7.0-web.3 · 7f8f5fb`, WebGL 2, opening drape 60 steps / 196 particles /
  312 triangles, no sideways scroll at 1440 and 390 px, material picker and
  kind-specific controls work, zero console errors.

### Browser check

**147/147** checks pass in headless Chromium (SwiftShader); was 142/142. New
checks in `web/checks/report.json`:

- Add-trim form shows the zipper open control only for zipper (button false,
  zipper true, piping false) and the Material picker for every kind with 20
  options.
- `add_trim` places a button with material `silk`; `set_trim` edits name,
  spacing, size, offset, start and material to `leather`; `.muslin` save and
  reload restore `material: leather` on that button and `material: nylon` on
  the added zipper.
- Edit form shows button controls only for a button (material silk, buttonhole,
  fasten, unfasten; no zipper open, no set-zipper), zipper controls only for a
  zipper (material nylon, open, set-zipper; no fasten, no buttonhole), and no
  button or zipper controls for piping (material cotton poplin).
- `add_trim` places a zipper with material `nylon` and starting open fraction
  0.35; `set_zipper_open` then sets 0.5 from the edit form field.
- GLB export of the reloaded ensemble lists `fabric_leather` and
  `fabric_nylon` next to `fabric_cotton_poplin`, `fabric_denim`, `fabric_silk`
  and `trim_thread`.

Measured before/after on the same machine (SwiftShader):

- Local wasm `1,743,710` -> `1,744,053` bytes (+343 bytes, +0.02%).
- Same 7-edit ensemble share pattern link: `415` -> `436` characters (payload
  `641` -> `668` bytes, deflate-raw+base64url `284` -> `300` bytes); run link
  `512` -> `535` characters (payload `772` -> `799` bytes, encoded `360` ->
  `377`); plain fallback run link `1,062` -> `1,098`; legacy `#run=v1` link
  `932` -> `968`. All far under the 8,000-character cap.
- Unchanged solver result: drape 60 steps / 196 particles / 312 triangles;
  T-shirt 40 steps / 529 particles / 873 triangles; worker and main-thread
  particles/triangles equal.

## [2.7.0-web.2] - 2026-12-26

**Muslin Web: named not-carried list at copy, per-contributor cap breakdown,
and a single-setting cap warning** at <https://opencodepers.github.io/muslin/>
(tag `web-v2.7.0-web.2`). Web-only change on `muslin-core` 2.4.0: the wasm is
unchanged from 2.7.0-web.1.

### Changed

- **Named "not carried" list at press time (`web/src/app.js`):** pressing
  **Copy link** or **Copy run link** builds the list from the current
  document and shows it by name in the panel and in the copy message:
  `simulated mesh/drape` (steps, particles, triangles), `manual UV edits`
  (manual seams and island transforms), `redo history`, `opened .muslin file
  pattern`, `view state`, `camera state`, `theme state` and `panel state`.
  Items with nothing to leave out are omitted; when nothing applies the panel
  says so. The list is also kept live in the panel (`#share-not-carried`,
  `#share-run-not-carried`) and stored in `notCarriedAtCopy` in
  `window.__muslin.status()`.
- **Over-cap breakdown (`web/src/share.js` `analyzeRunLink` /
  `analyzePatternLink`):** the over-cap warning now names every contributor
  and its measured character cost: the pattern edits total and largest edit,
  and each run setting's link length minus its cheapest tested value (other
  settings held). It states the length, how far over 8,000, the contributor
  list and `Copy is blocked`. Example: 12,000-character pseudo-random rename
  gives a 12,486-character pattern link (4,486 over) and a 12,615-character
  run link (4,615 over), with the rename named as the largest contributor.
- **Single-setting cap warning before the setting is changed:** the Solver
  settings panel and the Run link section measure every allowed value of each
  UI control against the cap with the current pattern edits. If one setting
  value alone crosses 8,000 characters, the panel shows `Warning: … <setting>
  = <value> alone pushes the run link to N characters, X over the 8,000-
  character cap` before the user changes it. If none can, the panel states
  the measured maximum any one setting adds and the current headroom, and
  says the pattern edits decide the length. Measured: a short link (256 /
  8,000 characters, headroom 7,744) has no single-setting breaker; the most
  any one setting adds is 4 characters. With a 7,683-character pseudo-random
  rename the link is 8,000 / 8,000 and `steps = 20` alone gives 8,002
  characters (2 over), which the warning reports before the change.
- **Cap and formats kept:** the whole-URL cap stays 8,000 characters; plain
  fallback `#run=v2p`, pattern links `#pattern=v1p/v1z` and legacy `#run=v1`
  links still work; no link format changed.

### Sizes

- Local release wasm: 1,743,710 bytes (1,703 KB), SHA-256
  `73e1a7c876900a7c15b10e0682af2c173405ca534c46a97f3d936812feac1e9a`
  (unchanged: no Rust changed in this release).
- Live Pages build: 1,743,198 bytes, SHA-256
  `0baa53f315568046d97d44b551ec8ae782f046f306d03c446356503e97f19fd7` (CI
  Pages toolchain; matches 2.5.0-web.1; deployment of 2.7.0-web.2 rebuilds the
  same web-only change).

### Browser check

**142/142** (up from 136). New checks: pressing Copy run link lists
`simulated mesh/drape (10 steps, 686 particles, 1,140 triangles)`, `manual UV
edits (0 manual seams, 1 island transform)`, `view state (2D Pattern view)`,
`camera state (yaw -0.34, pitch 0.57, distance 2.35)`, `theme state (colour
mode light)` and `panel state (current panel: share)` for a 256-character link;
short-link cap check states no single setting alone can break the cap, max
single-setting add 4 characters; tuned rename (7,683 characters) gives a
8,000-character link and the panel warns that `steps = 20` alone gives 8,002
characters (2 over) before the change; setting steps to 20 makes the link
over the cap and the warning lists every contributor (pattern edits +7,796,
largest rename 7,683-character name +7,744; fabric preset `cotton_poplin`
+11; mesh spacing 45 +6; substeps 1 +6; constraint iterations 4 +6; wind 0
+4; avatar on +4; self-collision off +4; steps 20 +3) with `Run link is
8,002 characters, 2 over the 8,000-character cap`. The earlier over-cap
checks now also show the contributor breakdown (12,486 pattern / 12,615 run
characters; 4,486 / 4,615 over).

## [2.7.0-web.1] - 2026-12-26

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
- Live Pages build: 1,743,198 bytes, SHA-256
  `0baa53f315568046d97d44b551ec8ae782f046f306d03c446356503e97f19fd7` (CI
  Pages toolchain; matches 2.5.0-web.1).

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

## [2.6.0-web.1] - 2026-12-26

**Muslin Web: share links that open straight into a run** at
<https://opencodepers.github.io/muslin/> (tag `web-v2.6.0-web.1`). Web-only
change on `muslin-core` 2.4.0: the wasm is unchanged from 2.5.0-web.1.

### Added

- **Run link (`web/src/share.js`, `web/src/app.js`):** the Share panel now
  offers **Copy run link** next to **Copy link**. A run link is
  `#run=v1z.<base64url>` (deflate-raw) or `#run=v1p.<base64url>` (plain
  fallback), the same version 1 URL-fragment format with the same
  8,000-character whole-URL cap. Its payload is
  `{"v":1,"t":"<template id>","e":[<edit ops>],"r":{"steps":<1..1000>,"fabric":"<preset id>"}}`:
  the pattern plus the run settings (steps and fabric preset). Pattern links
  (`#pattern=v1...`) keep their old payload and behavior.
- **Opens straight into a run:** loading a page with `#run=...`, or pasting
  a run link and pressing **Open link**, rebuilds the pattern, restores the
  steps and fabric preset in the controls, starts the drape automatically in
  the Web Worker and shows the result (80 steps, 766 particles, 1,284
  triangles in 265 ms for the check pattern; 3D drape, readout and message).
  A run link that fails to run shows a clear error. Pattern links rebuild the
  pattern and do **not** auto-run (a fresh page with `#pattern=...` and a
  pasted pattern link both leave the result empty with "Press Run
  simulation"); a page with no hash keeps its opening drape.
- **The mesh is computed, not carried (stated in the panel and the docs):**
  a run link carries the pattern and run settings only; the receiving browser
  rebuilds the pattern and runs its own drape. Neither link carries the
  simulated mesh/drape state, manual UV edits or a pattern opened from a
  `.muslin` file.
- **Pre-click cap for both links:** the panel shows the length, payload
  bytes and cap of the pattern link and the run link before any click. Over
  the cap, that link's Copy button is disabled and its warning shows the
  length, how far over it is and that copy is blocked; the link text is not
  truncated.
- **Errors:** malformed data, a URL with no `#pattern=`/`#run=` fragment, an
  unknown template, an unknown fabric preset, run steps that are not an
  integer from 1 to 1000 and unsupported versions (`v2...`) show a clear
  error and keep the current pattern.
- **Browser check:** **133/133** (up from 120). New checks: run link format
  `v1z`, 438 / 8,000 characters, payload 675 → 304 bytes, 80 steps / denim,
  copy enabled, identical on rebuild; panel states steps/fabric, "computed
  here, not carried" and that manual UV is not carried; fresh `#run=` page
  rebuilds the pattern (22.7 ms), restores 80 steps and denim, runs 80 steps /
  766 particles / 1,284 triangles in 265 ms in the worker, shows the result
  and hides the canvas message; plain `#run=v1p` page with
  CompressionStream/DecompressionStream removed opens and runs and builds the
  same 932-character plain link; `#pattern=` fresh page and pasted pattern
  link do not auto-run; malformed layout, `v2`, invalid run steps and unknown
  fabric run links rejected with the pattern kept; over-cap run link (12,522
  characters, 4,522 over) refused before copy; undo restores the run link.
  New screenshots `desktop-share-run-1440.png` and
  `desktop-share-run-opened-1440.png`.

### Sizes

- Local release wasm: 1,743,710 bytes (1,703 KB), SHA-256
  `73e1a7c876900a7c15b10e0682af2c173405ca534c46a97f3d936812feac1e9a`
  (unchanged: no Rust changed in this release).
- Live Pages build: 1,743,198 bytes, SHA-256 `0baa53f315568046d97d44b551ec8ae782f046f306d03c446356503e97f19fd7`.

## [2.5.0-web.1] - 2026-12-26

**Muslin Web: share an edited pattern with a link that needs no backend** at
<https://opencodepers.github.io/muslin/> (tag `web-v2.5.0-web.1`). Web-only
change on `muslin-core` 2.4.0: the wasm is unchanged from 2.4.0-web.1.

### Added

- **Share link (`web/src/share.js`):** the **Share** button and Share panel
  build a compact, versioned link in the URL fragment
  (`#pattern=v1z.<base64url>` with deflate-raw, or `#pattern=v1p.<base64url>`
  when compression is unavailable or does not help). The payload is JSON
  `{"v":1,"t":"<template id>","e":[<edit ops>]}`: the template id and the
  edit operations accepted by `muslin-core`, not the mesh. The fragment never
  goes to the server; there is no backend. The same template and edits give
  the same link in the same browser.
- **Opening a link:** loading a page with `#pattern=...`, or pasting a link or
  fragment into the Share panel and pressing **Open link**, rebuilds the
  pattern by calling `tm_new` with the template and replaying each edit
  through `tm_edit`, then refreshes the core's attachment meshes (trims and
  buttonholes) and shows a short success message. Undo works from the rebuilt
  state; the pattern can be simulated, saved and exported as usual. Other page
  state (view, theme, settings) is kept. A malformed link, a URL without
  `#pattern=`, an unknown template, an edit that fails to replay, or an
  unsupported version (`v2...`) shows a clear error and keeps the current
  pattern.
- **Size cap:** the whole shared URL must be at or under **8,000 characters**.
  The Share panel shows the current link length, payload bytes and cap before
  any click. A link over the cap is refused in the UI: the Copy button is
  disabled, the warning gives the length and how far it is over the cap, and
  the link text is not truncated. Copy also re-checks the cap and does not
  truncate.
- **What a link cannot carry (stated on the page and in the Status dialog):**
  the simulated mesh/drape state, manual UV edits (the UV layout needs the
  simulated mesh) and a pattern opened from a `.muslin` file (links rebuild
  from a template and its edits; such a pattern shows "No share link").
- **Browser check:** 120/120 (up from 105). New share checks: 7 UI edits
  (rename, grade, add seam, add buttonhole, add trim, add pin, add tack), link
  format `v1z`, 415 / 8,000 characters for that pattern, identical link on
  rebuild, fresh-context open rebuilds the same template, pieces, trims,
  buttonholes, pins and tacks (23.8 ms), attachment meshes refreshed, success
  message, malformed / unsupported-version / no-fragment links rejected with
  the current pattern kept, pasted-link rebuild (15.8 ms), an over-cap link
  (12,486 characters, 4,486 over) refused before copy with copy disabled and
  no truncation, and undo restoring the link. New screenshots
  `desktop-share-1440.png` and `desktop-share-opened-1440.png`.

### Sizes

- Local release wasm: 1,743,710 bytes (1,703 KB), SHA-256
  `73e1a7c876900a7c15b10e0682af2c173405ca534c46a97f3d936812feac1e9a`
  (unchanged: no Rust changed in this release).
- Live Pages build: 1,743,198 bytes, SHA-256
  `0baa53f315568046d97d44b551ec8ae782f046f306d03c446356503e97f19fd7`.

## [2.4.0-web.1] - 2026-12-26

**Muslin Web: edit existing trims, buttonholes, pins and tacks, draw trims and
buttonholes in the 2D and 3D views, and carry manual UV edits into OBJ
animation frames** at <https://opencodepers.github.io/muslin/> (tag
`web-v2.4.0-web.1`). Built on `muslin-core` 2.4.0.

### Added

- **`muslin-core` 2.4.0:** `edit::set_pin` and `edit::set_buttonhole`;
  `add_trim`/`set_trim` now validate spacing, size, offset, start, open
  fraction, buttonhole link, piece and seam/internal line through the core's
  trim edge code; `add_buttonhole`/`set_buttonhole` validate piece, finite
  centre/angle and length. Unit test covers add/edit/remove for trims,
  buttonholes, pins and tacks. `export_obj_frame_with_options` carries
  `Pattern::uv_edit` into OBJ animation frames (same per-corner seam cuts and
  island transforms as the final pose, each frame's own positions); the
  automatic layout stays the default for `export_obj_frame_string`, and a
  manual edit with decimation/remesh is refused. Test
  `manual_uv_edit_is_carried_into_obj_animation_frames` in
  `crates/muslin-core/tests/v23_uv_export.rs`.
- **`muslin-web` ABI:** `tm_edit` ops `set_trim`, `set_buttonhole`, `set_pin`,
  `set_tack` (partial updates); `tm_attachments` returns core-built 2D trim and
  buttonhole geometry; `tm_simulate` returns evaluated trim and buttonhole
  meshes at the final pose.
- **Editor UI:** edit an existing trim (name, kind, seam or internal line,
  spacing, size, offset, start, zipper open), buttonhole (name, piece, centre,
  angle, length), pin group (seam/point target, release step) and tack (from
  and target points, release step), and remove each; core-validated, one undo
  step each.
- **Views:** the 2D pattern view draws trims (yellow button, cyan zipper,
  magenta piping) and buttonholes (red) from the core's trim meshes; the 3D
  drape view draws the simulated trim and buttonhole meshes over the cloth.
- **Browser check:** 105/105 (up from 98), adding edits, buttonhole removal,
  `.muslin` save/reload/open/drape with the edited items (32,456 bytes),
  overlay-only 3D pixel count and 2D canvas probes; new screenshots
  `desktop-editor-attachments-drape-1440.png` and
  `desktop-editor-attachments-2d-1440.png`. Page limits, UV note and Status
  dialog state the manual UV scope and the decimation/remesh refusal.
- Local release wasm: 1,743,710 bytes (1,703 KB), SHA-256
  `73e1a7c876900a7c15b10e0682af2c173405ca534c46a97f3d936812feac1e9a`.
  Live Pages build: 1,743,198 bytes, SHA-256
  `0baa53f315568046d97d44b551ec8ae782f046f306d03c446356503e97f19fd7`.

### Measured in the check run

- Edits: trim spacing 42 mm, size 16 mm, offset 1.5 mm, start 4 mm; buttonhole
  at (31, 12) mm, 22 mm, 25°; pin point target (12, -8) mm, release 9; tack
  from (8, 6) to (25, -12) mm, release 11; 3D overlay-only draw 927 pixels
  (722 bright) from 5 trim and 6 buttonhole meshes (15 GL draws, 4,544
  triangles); 2D probe pixels opaque for 5 trims and 6 buttonholes; `.muslin`
  32,456 bytes, 20-step drape after reload (719 particles, 89 ms); worker
  T-shirt 40 steps main 17.7 ms / 0 frames vs worker 21.3 ms / 6 frames,
  identical 529 particles / 873 triangles.
- Limits: tack edits store a point target; trim editor does not change the
  fabric material or buttonhole link; manual UV with decimation/remesh is
  refused; hardware GPU, Firefox, Safari, iOS and phones untested.

## [2.3.0-web.1] - 2026-12-26

**Muslin Web: manual UV edits in OBJ/glTF/GLB exports, trim/buttonhole editing
and pin/tack editing** at <https://opencodepers.github.io/muslin/> (tag
`web-v2.3.0-web.1`).

### Added

- **`muslin-core` 2.3.0:** `ObjOptions::uv_edit` and `GltfOptions::uv_edit`
  (Option<UvEditDocument>) carry `Pattern::uv_edit` into exports through
  `UvEditDocument::exported_layout`; `decimate::expand_layout_vertices` splits
  vertices at manual seam cuts so per-vertex formats keep per-corner UVs;
  `edit::add_pin` and `edit::remove_pin` with a unit test. Core test
  `crates/muslin-core/tests/v23_uv_export.rs` checks OBJ `vt`, glTF/GLB
  `TEXCOORD_0`, difference from the automatic layout, and rejection with
  decimation/remesh.
- **`muslin-web` ABI** (`tm_edit`): `add_trim`, `remove_trim`,
  `fasten_button`, `set_zipper_open`, `add_buttonhole`, `remove_buttonhole`,
  `add_pin`, `remove_pin`, `add_tack`, `remove_tack`; `tm_export` applies
  `Pattern::uv_edit` to OBJ, glTF and GLB when it is present.
- **Editor UI:** trims (button/zipper/piping), buttonholes, fasten/unfasten,
  zipper open fraction, pin groups (seam or point, release step) and tacks
  (point target, release step); every edit is core-validated and adds one undo
  step.
- **Browser check:** 98/98 checks, adding every trim/buttonhole/pin/tack
  control, `.muslin` save/reload/open with those items and manual UV exports
  parsed and compared with `UvEditDocument`. New screenshot
  `desktop-editor-attachments-1440.png`.
- Local release wasm: 1,711,815 bytes, SHA-256
  `dee65ae4149977e23ccab21ff965b385563d3ab9fe3f2dd84802d9193d8d3854`.
  Live Pages build: 1,711,303 bytes, SHA-256
  `5ec11ce9a2b8be7ff8996675ebe24a609e8ddb3cb55772a91a54f1460c731b63`.
- Docs: [web/README.md](../web/README.md),
  `docs/releases/web-2.3.0-web.1.md`, roadmap updated.

### Measured in the check

- `.muslin` with trims, buttonhole, unfastened button, zipper open 0.5, pin
  (release 5) and tack (release 6): 32,420 bytes; restored after reload and
  drapes in 20 steps; UV `.muslin` 33,903 bytes.
- UV export: 3,573 cloth triangle-corner UVs match the UV document in OBJ,
  glTF (224,452 bytes) and GLB (171,832 bytes).
- Worker: T-shirt 40 steps, 529 particles / 873 triangles: main thread 16.1 ms
  / 0 frames vs worker 20.0 ms / 7 frames, identical result.

### Limits

- Manual UV edit is dropped by pattern edits and cannot be combined with
  decimation/remesh in core; `export_obj_frame_string` still uses the automatic
  layout; trims and buttonholes are not drawn in the 2D/3D views; existing
  trim/pin/tack parameters cannot be edited after creation from the page.

## [2.2.0-web.1] - 2026-12-26

**Muslin Web: seam allowance, sewing, pleat add/remove, dart edits, blank piece
and the UV seam/packing editor** at <https://opencodepers.github.io/muslin/>
(tag `web-v2.2.0-web.1`).

### Added

- **`muslin-core` 2.2.0:** `edit::add_blank_piece(pattern, id, name, outline,
  layer)` builds a plain piece from a closed polygon of straight outline
  segments (`edge_1`..`edge_n`) and validates it through `Pattern::validate`.
  It rejects empty ids, fewer than three points, non-finite points, duplicate
  ids and invalid outlines (for example self-intersections). Unit test
  `blank_piece_is_added_from_a_polygon_and_validated` covers the round trip.
- **`muslin-web` ABI** (`tm_edit`): `rotate_dart`, `move_dart`,
  `transfer_dart`, `set_seam_allowance` (piece default or per-edge `segment`),
  `sew_seams`, `remove_sewing`, `add_pleat`, `remove_pleat` and
  `add_blank_piece`, each wrapping the existing `muslin_core::edit` /
  `markings` function. New `tm_uv` exposes
  `muslin_core::uv_edit::UvEditDocument`: `new`, `restore`, `pick`,
  `mark`/`unmark`/`toggle_edge`, `move`/`rotate`/`scale` island, `repack`,
  `undo`, `redo`; it returns UVs, corner UVs, triangles, island boxes, manual
  seam UV edges, distortion stats and the overlap report. Local release wasm:
  1,681,224 bytes, SHA-256
  `a316fa0380ccf0c921aae96cb6f353d0a2d29a0d6062e06e3502a2e2867eaada`.
- **Editor UI:** piece default and per-edge seam allowance, sewing relation add
  and remove, pleat add and remove (knife/box), dart rotate/move/transfer, and a
  blank rectangle piece (id, name, width, height). Every accepted edit is
  core-validated and adds one undo step (8 kept).
- **UV editor:** after a simulation, **Build UV layout** shows the seam-aware
  atlas on a canvas; click near a triangle edge to mark or unmark a manual UV
  seam, choose an island to move/rotate/scale, repack, and undo/redo. The edit
  is stored in `Pattern::uv_edit`, grows the 2D piece label with its seam
  allowance, and saves in `.muslin`. The saved UV edit restores after a reload
  and a new simulation. OBJ/glTF/GLB exports still use the core's automatic UV
  layout and do not use this edit (stated in the app and README).
- **Checks:** 79/79, adding every control above plus a `.muslin` round trip
  with seam allowance rules, a blank piece and the UV edit document, then a
  worker drape of the opened file. New screenshots:
  `desktop-editor-structure-1440.png`, `desktop-editor-uv-1440.png`,
  `desktop-editor-uv-restored-1440.png`.

### Measured in the check run

- Editor: pleat width 140 → 144 mm; dart intake 24.0 → 18.5 mm; dart rotate
  20° moves the mouth 78.77 mm around a fixed apex; dart move (10, -5) mm;
  dart transfer (15, -10) mm keeps intake and length; pleat `pleat-7` knife
  20 × 10 mm added and removed; sewing relation `seam_1` added and removed;
  seam allowance 12 mm on `shirt_front` and 8 mm on `shirt_front/hem`; blank
  piece `pocket` 4 segments, 120 × 160 mm.
- `.muslin` with seam allowance and blank piece: 30,989 bytes, reload + open
  restores the rules and piece, then 20 worker steps drape 6 pieces /
  719 particles.
- UV editor on that 719-vertex / 1,191-triangle mesh: 6 islands, 221 seam-cut
  edges, stretch error max 3.095, overlap-free; one canvas click marks 1 manual
  seam; move + rotate + scale keep 1 transform and 4 undo steps; repack clears
  transforms; undo/redo restore them. Saved `.muslin`: 32,472 bytes with
  `uv_edit` (1 manual seam, 1 transform, 4 undo snapshots); after reload, open
  and a 20-step run, **Restore saved UV edit** gives 6 islands, 1 manual seam,
  1 transform, stretch max 3.095, overlap-free.
- Worker (unchanged code): T-shirt graded M → L, 40 steps, 529 particles /
  873 triangles: main thread 32.5 ms / 0 animation frames vs Web Worker
  20.0 ms / 6 frames, identical result. The worker adds a few milliseconds of
  overhead at this size and keeps the page live; it is not a solver speedup.

### Limits

- OBJ/glTF/GLB exporters do not consume `Pattern::uv_edit`; they compute the
  core's automatic UV layout.
- The UV editor needs a simulation result on the current mesh; pattern edits
  drop a stale UV edit rather than keep it.
- Undo history (pattern and UV) and the last result are in memory; `.muslin`
  saves the pattern and its `uv_edit` document.
- No wasm threads; still headless Chromium with software GL only, no hardware
  GPU, Firefox, Safari, iOS or physical phone test.

## [2.1.0-web.3] - 2026-12-26

**Muslin Web: full pattern editor, `.muslin` open/save and a Web Worker solver**
at <https://opencodepers.github.io/muslin/> (tag `web-v2.1.0-web.3`). Desktop
crate versions and `muslin-core` are unchanged.

### Added

- **`muslin-web` C ABI**: `tm_edit` adds `add_piece` (duplicate with new id),
  `remove_piece`, `rename_piece`, `add_point` (split a segment), `remove_point`,
  `add_dart`, `remove_dart`, `add_notch`, `remove_notch`, `add_seam` (a seam
  line) and `remove_seam`; `tm_load_pattern` opens a `.muslin` file through
  `Pattern::from_json`; `tm_load_result` loads a worker-computed
  `SimulationResult` into the page engine so exports keep working. No new core
  functions were needed: these call existing `muslin_core::edit`,
  `markings` and `pattern` code. Local release wasm is 1,547,454 bytes,
  SHA-256 `a7cacb1bba6390442bb65c482635416eafb47b1bca044a681aecea81623875ac`.
- **Editor UI**: pleat width/depth resize (`resize_pleat`), dart intake
  (`set_dart_intake`), add/remove dart, add/remove V/double/single notch,
  add/remove seam line, split segment and remove outline point, rename /
  duplicate / remove piece. Every accepted edit is core-validated and adds one
  undo step (8 steps are kept).
- **`.muslin` project open/save**: save the edited pattern document as
  `<name>.muslin`; open a `.muslin` file through the core reader and
  validation. Checked that a saved edited pattern survives a page reload and
  drapes in the worker solver.
- **Web Worker simulation**: `web/src/sim-worker.js` owns a second wasm
  instance, parses the current pattern and runs `sim::simulate`; the page
  loads the returned result back into its engine (`tm_load_result`). Falls
  back to the main thread with a labelled message if workers are missing.
- **Browser check**: 59/59 checks, adding worker before/after measurement,
  every editor control, and the `.muslin` save/reload/open round-trip. New
  screenshots `desktop-editor-1440.png`, `desktop-editor-reloaded-1440.png`.
- **Docs**: [web/README.md](../web/README.md), `docs/releases/web-2.1.0-web.3.md`,
  roadmap updated.

### Measured in the check

- Worker: same T-shirt (graded M → L) 40 steps, 45 mm spacing, 4 iterations,
  529 particles / 873 triangles: main thread 17.9 ms with 0 animation frames
  (page blocked) vs Web Worker 21.3 ms with 7 animation frames; identical
  result. The worker adds ~3 ms overhead at this size; it keeps the page live,
  not the solver faster.
- Editor: pleat width 140 → 144 mm; dart intake 24.0 → 18.5 mm; notch,
  seam line, point split (8 → 9 → 8 segments), piece rename/duplicate/remove;
  saved `.muslin` 29,684 bytes and restored after reload (pleat 144 mm, dart
  18.5 mm, double notch, "Front edited"); 20-step worker run on the loaded
  pattern.

## [2.1.0-web.2] - 2026-12-26

**Editable patterns in Muslin Web** at <https://opencodepers.github.io/muslin/>
(tag `web-v2.1.0-web.2`). Desktop crate versions are unchanged and
`muslin-core` is untouched: the edits go through its existing `edit` and
`grading` modules.

### Added

- **`muslin-web` C ABI**: `tm_edit` (`set_point`, `grade`, `resize_pleat`,
  `set_dart_intake`), `tm_undo` and `tm_redo`; `tm_simulate` now drapes the
  current edited pattern (a fresh template is built only when no pattern
  exists or `resetPattern: true` is passed); `tm_new` clears the edit stacks;
  `tm_stats` reports `undoDepth` and `redoDepth`. Undo keeps 8 steps in memory.
  `cargo test -p muslin-web` passes; local release wasm is 1,114,163 bytes,
  SHA-256 `5f1f6e6230f34772d84bb96503e17db597bf0885c83021c8430fa813902a3f50`.
- **Web Edit pattern panel**: pick a piece and an outline point (or click a
  point in the 2D Pattern view), type X/Y millimetres and press **Apply point**
  (`edit::set_outline_point`); grade the whole pattern from a base size to a
  target size XS–XXL with the core's M-based size table
  (`grading::grade_pattern`); **Undo** / **Redo** with stack depths. Every edit
  is validated by the core, clears the stale result and the next **Run
  simulation** drapes the edited pattern. `resize_pleat` and `set_dart_intake`
  are accepted by `tm_edit` but have no UI controls yet.
- **Browser check**: 41/41 checks, adding edited-pattern run, undo/redo depth,
  grading and point-picking assertions; new screenshots
  `desktop-edit-1440.png`, `desktop-edit-run-1440.png`,
  `desktop-graded-pattern-1440.png`.
- **Docs**: [web/README.md](../web/README.md) updated (local and live wasm
  size, editing scope), `docs/releases/web-2.1.0-web.2.md`, roadmap updated.

### Measured in the check

- T-shirt on avatar, base area 0.76696 m²; moving Front body outline point
  `bottom` from (0, 0) to (-40, -30) mm gives 0.77979 m², 490 particles /
  799 triangles, 11 ms for 20 steps; grading M → L gives 0.86686 m²,
  529 particles / 873 triangles, 11 ms for 20 steps.

## [2.1.0-web.1] - 2026-12-26

First browser build: **Muslin Web**, live at <https://opencodepers.github.io/muslin/>
(tag `web-v2.1.0`). Desktop crate versions are unchanged.

### Added

- **`crates/muslin-web`**: `cdylib` for `wasm32-unknown-unknown` around
  `muslin-core` with a plain C ABI (`tm_*`, no wasm-bindgen): the six built-in
  pattern templates, the real PBD cloth solver (`sim::simulate`), OBJ, glTF,
  GLB, SVG preview, simulation JSON and pattern JSON. `cargo test -p
  muslin-web` passes; local release wasm is 1,086,334 bytes.
- **`web/`**: single-screen Primer workspace with fixed rail, custom
  scrollbars, dark/light/auto themes, one status line (solver version, pattern,
  steps and wall time, particle/triangle counts, renderer backend, limits),
  3D Drape view in WebGL 2 (two-sided fabric shading, wireframe overlay, orbit,
  zoom; WebGL 1 fallback with `?gl=1`), 2D Pattern view on Canvas 2D, solver
  controls (template, 20 fabric presets, steps, spacing, substeps, iterations,
  wind, self-collision), Results panel with the core's `SimulationSummary`,
  and OBJ/glTF/GLB/SVG/simulation JSON/pattern JSON/PNG export. Changing the
  template rebuilds the pattern with the core and enables avatar placement for
  the avatar templates.
- **CI and deployment**: `web` job in `ci.yml` (wasm build, Playwright/Chromium
  browser check, screenshots and report artifact) and `pages.yml` deploying
  `web/dist` to GitHub Pages.
- **Docs**: [web/README.md](../web/README.md) (what works, what is missing,
  build/serve/check), `docs/releases/web-2.1.0-web.1.md`, roadmap browser
  section checked off with evidence and new gaps, `AGENTS.md`.

## [2.1.0] - 2026-12-23

"Manual UV, edge loops and seam allowance". Adds manual UV seam picking and island packing, field-aligned edge-loop retopology, and pattern notches with per-piece/per-edge seam allowance. Pattern and result schema stay `1`; MCP has **80 tools** (16 new).

### Added
- **Manual UV seam and packing editor:** pick/unmark per-edge UV seams in the 3D viewport and 2D atlas, stored in the pattern document (`uv_edit`); island list with move, rotate, scale, repack, overlap badge, and undo/redo. CLI `muslin uv-edit --action mark-seam|unmark-seam|islands|move-island|rotate-island|scale-island|repack|overlap|undo|redo`; MCP `uv_mark_seam`, `uv_unmark_seam`, `uv_move_island`, `uv_rotate_island`, `uv_scale_island`, `uv_repack`, `uv_undo`, `uv_redo`, `uv_list_islands`, `uv_overlap`.
- **Field-aligned edge-loop retopology:** `field-aligned` mode follows the surface curvature field and reports quad ratio, loop count, boundary edges, surface distance, and field alignment; `field_relax_iterations` (default 2); target-edge mode kept as `target-edge`. CLI `muslin retopologize --mode field-aligned|target-edge` and `muslin generate --retopo-mode`; MCP `retopologize_mesh` `mode`/`relax_iterations`; editor retopo mode combo and Field relax control.
- **Pattern notches and seam allowance:** notch marks on outline segments (single, double, V; position, depth, label) and per-piece/per-edge seam allowance in mm, drawn in the 2D pattern, exported to pattern SVG/DXF, and carried into the sewn simulation. CLI `add-notch`, `set-notch`, `remove-notch`, `list-notches`, `set-seam-allowance`, `list-seam-allowances`; MCP `add_notch`, `set_notch`, `remove_notch`, `list_notches`, `set_seam_allowance`, `list_seam_allowances`.
- **Editor:** *Manual UV seams & packing* panel and *Notches & seam allowance* panel, retopo field controls, new demos `generate-uv-edit` and `pattern-markings`, preview picking for UV seams and 3D seams.
- **Docs and screenshots:** six 1440x900 Primer light/dark screenshots (`v21-uv-*`, `v21-retopo-field-*`, `v21-pattern-markings-*`), `docs/releases/v2.1.0.md`, `docs/benchmarks/v2.1.0*.{json,md}` on VM `w8f40yayit`.

### Fixed
- UV flatten rejects folded LSCM solutions in favour of pattern projection and clamps UV spikes; `pick_uv_edge` uses triangle-corner UVs so split-vertex atlases render and pick correctly.
- `generate` workflow no longer reports a "Field alignment" metric for target-edge retopology, where it does not apply.

### Testing
- Workspace tests: 261 passed, 0 failed (including new `tests/v21.rs`, `tests/v21_cli.rs`, and MCP protocol tests for 80 tools).

## [2.0.0] - 2026-12-22

Adds the **offline AI workflow**: a prompt, structured spec, or clean front/back sketch becomes validated pattern pieces, a sewn garment on the avatar, a fitted simulation, target-edge quad retopology, seam-aware UV unwrapping with a real island-overlap check, a baked fabric-paint texture, and textured OBJ/FBX/glTF/GLB exports. Everything is local and deterministic — no cloud API, API key, or runtime model download. The generator is a procedural generator driven by parsed garment intents plus a contour tracer, not a neural model. MCP has **64 tools** (six new); pattern schema and result schema stay `1`.

### Added

- **Offline generation pipeline (`crates/muslin-core/src/generate.rs`, CLI, MCP, editor):** `GenerateOptions`, `GeneratedDesign`, `WorkflowStep`, `WorkflowMetric`, `generate_from_prompt`, `generate_from_spec`, `generate_from_sketch`, and `generate_from_draft`. Runs the existing parsed-intent procedural builder (`design.rs`), `run_pipeline` fit loop, target-edge retopo, seam-aware UV with overlap check, and fabric texture bake. Steps have ids `input`, `pattern`, `sew`, `simulate`, `retopo`, `uv`, `texture`, `export`; the first seven report `done`, `export` reports `ready`. It is not an LLM or neural image model; see `docs/AI.md`.
- **Sketch front/back sheets (`sketch.rs`):** clean SVG or PNG sheets with two closed contours are traced left-to-right as `front` and `back` pieces with side seams and sewing; a single contour keeps the mirrored-back behavior. `SketchTrace` adds `front_back_sheet` and `piece_count` (serde defaults). New sample `examples/sketch-front-back.svg`.
- **Target-edge quad retopology (`retopo.rs`):** `retopologize_with_edge_length(result, target_edge_mm, uv_method)`, `retopo_obj_string_with_edge_length`, and `write_retopo_obj_with_edge_length`; `RetopoMesh` adds `target_edge_mm` and `mean_edge_mm`. Seam-preserving uniform remesh feeds linear Catmull-Clark quads; output is quad-only and deterministic on tested scenes, with UVs and normals. The target edge is a goal, not a guarantee. Existing non-target behavior is unchanged.
- **Seam-aware UV overlap check (`uv.rs`):** `UvOverlapReport { overlap_free, overlapping_pairs, overlapping_islands, checked_islands }` and `uv_overlap_report(result, layout)` perform a real triangle separating-axis check between islands. Panel and T-shirt layouts are overlap-free for seam-aware and shelf; a deliberately shifted island is detected.
- **Baked fabric-paint textures (`texture.rs`, `export.rs`, `gltf.rs`):** `FabricPattern { Plain, Stripes, Checks, DenimTwill }`, `FabricPaint` (default plain, base `[86,112,148]`, accent `[232,226,212]`, stripe width 0.30, spacing 0.60, size 1024), `BakedTexture`, `bake_fabric_texture`, `bake_fabric_texture_with_layout`, `write_texture_png`, `fabric_paint_mtl`, `textured_retopo_obj_string`, and `write_textured_retopo_obj`. Paint is rasterised from the actual UV triangles with a deterministic built-in PNG encoder. Textured OBJ + sidecar `.mtl` (`map_Kd`) + `<stem>_texture.png` via `export_obj_with_texture` / `write_obj_with_texture`; ASCII FBX texture block referencing `muslin_fabric_texture.png` via `export_fbx_with_texture`; glTF/GLB with the PNG embedded as a bufferView image and material `baseColorTexture` via `export_gltf_string_with_texture`, `export_glb_bytes_with_texture`, `write_gltf_with_texture`, `write_glb_with_texture`. Legacy non-textured exports are unchanged.
- **CLI (`crates/muslin-cli`):** `muslin generate [PROMPT]` or `--spec FILE`, and `muslin generate-sketch <INPUT.svg|png>`. Flags: `--out-dir` (default `muslin-generate`), `--force`, `--json`, `--steps`, `--spacing`, `--substeps`, `--solver-iterations`, `--fit-iterations` (default 2), `--frames`, `--retopo-edge` (default 25 mm), `--uv-mode seam-aware|shelf`, `--texture-pattern plain|stripes|checks|denim_twill`, `--texture-color RRGGBB` (default `566e94`), `--texture-accent RRGGBB` (default `e8e2d4`), `--texture-size` (default 1024); sketch also `--target-mm` and `--no-back`. Writes 14 files: `pattern.muslin`, `preview.svg`, `texture.png`, `model.obj/.mtl/_texture.png`, `retopo.obj/.mtl/_texture.png`, `model.glb`, `model.gltf`, `model.fbx`, `muslin_fabric_texture.png`, and `report.json`.
- **MCP (64 tools, six new):** `generate_garment`, `generate_from_sketch`, `retopologize_mesh`, `unwrap_uv`, `bake_fabric_texture`, and `export_textured_mesh`. Generation stores the pattern, simulation result, retopo, UV layout, and texture so existing export/render tools and textured export work on it; `get_state` reports availability. MCP defaults: target edge 25 mm, texture size 512 px.
- **AI Studio editor and 3D retopo overlay (`muslin-app`, `muslin-render`):** new `--mode ai` workspace with prompt/sketch input, retopo target edge, fit retries, UV method, texture pattern/size/colours, Generate garment (background worker in live windows, synchronous headless), pipeline rows, and Export (11 real files). Eight steps each show a real preview: input, pattern, sew, simulate (3D), retopo (real cyan wgpu quad-edge overlay), UV (actual atlas + overlap badge), texture (actual baked image), and export. Normal Studio viewport adds a retopo overlay toggle. Demo states `generate`, `generate-input`, `generate-pattern`, `generate-sew`, `generate-sim`, `generate-retopo`, `generate-uv`, `generate-texture`, `generate-export`. Primer tokens light/dark, existing Octicon SVGs only, no typed glyphs or emoji, no stubs.
- **Screenshots:** four 1440 x 900 captures with release `muslin-editor` 2.0.0 on llvmpipe, inspected: `assets/showcase/v20-ai-light.png`, `v20-ai-dark.png`, `v20-retopo-light.png`, `v20-retopo-dark.png`.
- **Tests:** `crates/muslin-core/tests/v20_generate.rs` (7), `v20_mesh.rs` (5), CLI `crates/muslin-cli/tests/v20_cli.rs` (4), new MCP v2 protocol tests (3, 22 protocol tests total), new app test. Full workspace suite: **246 passed, 0 failed**.

### Changed

- Main CI stays on `macos-15-intel` because GitHub-hosted arm64 runners were starved; the `v1.9.0` tag was **not** moved, its CI file kept `macos-15`, and a one-line note was added to the v1.9.0 release notes and `docs/releases/v1.9.0.md`.
- Workspace version is 2.0.0. README, CHANGELOG, ROADMAP, MATRIX, AI, CLI, MCP, EXPORT, PERFORMANCE, DECISIONS, SPEC, examples README, package scripts, and `docs/releases/v2.0.0.md` are updated. Schema stays `1`.

### Measured on `k11fifbu5e` (release `target/release/muslin 2.0.0`, 2 logical CPUs, AMD Ryzen 7 3800X, linux x86_64)

Workflow wall time is process wall around the release CLI (includes process start); prompt = `"long sleeve wrap dress, relaxed fit, knee length, denim"`.

| Workflow | Runs | Wall median ms | Wall range ms | Reported total median ms | Quads | Mean quad edge mm (target 25) | UV islands | Overlap-free | Texture PNG bytes |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | --- | ---: |
| `generate` lean (`40` steps, `40` mm spacing, 0 fit retries, denim twill 512) | 10 | 787.5 | 782.5-812.3 | 782.3 | 4,575 | 18.66 | 4 | true | 787,072 |
| `generate` default (110 steps, 30 mm spacing, 2 fit retries, denim twill 1024) | 3 | 5,399.2 | 5,389.4-5,409.6 | 5,393.9 | 3,942 | 19.54 | 4 | true | 3,147,060 |
| `generate-sketch` lean (`examples/sketch-front-back.svg`, checks 512) | 10 | 110.8 | 110.0-139.4 | 106.0 | 1,290 | 24.17 | 2 | true | 787,072 |
| `generate-sketch` default (`examples/sketch-front-back.svg`, stripes 1024) | 3 | 688.2 | 687.4-688.5 | 682.4 | 1,386 | 22.12 | 2 | true | 3,147,060 |

Prompt runs produce 4 pieces (`front`, `back`, `sleeve_right`, `sleeve_left`); sketch runs produce 2 pieces (`front`, `back`, trace `front_back_sheet: true`, `piece_count: 2`, 280 x 560 mm). Fixed benchmark scenes (5 runs, wall ms median): `tshirt_avatar_60` 178.1, `layered_outfit_avatar_40` 141.0, `ensemble_trims_avatar_60` 600.1, `stack_three_layer_flat_60` 61.3, `pressure_layers_1` 72.8, `pressure_layers_2` 147.2, `pressure_layers_3` 220.2, `motion_still_45` 53.1, `motion_walk_45` 52.7, `motion_turn_45` 53.8; peak RSS 9.3-10.6 MiB. Four v1.7 reference hashes unchanged. v2.0.0 has no solver change and claims no speedup; differences from v1.9.0 on the same VM are run-to-run variation. Reports: `docs/benchmarks/v2.0.0-workflows.json`/`.md` and `docs/benchmarks/v2.0.0.json`/`.md`.

### Known limits

- AI workflow is an offline deterministic procedural generator and clean-line contour tracer, not a neural model, LLM, or image generator; prompt prose is limited to the supported grammar and parametric blocks lack tailored construction details.
- Sketch tracing reads clean line art only (up to two closed contours as front/back, or one contour mirrored); no darts, pockets, grainlines, photos, or noisy sketches.
- Fit scoring is heuristic; the retry loop changes only ease and length.
- Target-edge retopology is linear seam-preserving uniform remesh plus Catmull-Clark quads, not field-aligned edge loops; target edge is a goal and mean edge can land below it.
- UVs are automatic with an overlap check on tested layouts; there is no manual seam or UV editor. Textures are procedural atlas paint (plain, stripes, checks, denim twill) covering UV islands; no photographic or neural textures.
- ASCII FBX only (Blender rejects Muslin ASCII FBX; use OBJ/GLB); legacy non-textured OBJ exports keep the older 64 x 64 procedural fabric maps. Hardware GPU rendering and live-window interaction were not retested in v2.0.0.

## [1.9.0] - 2026-12-22

Adds **six-size grading** (XS, S, M, L, XL, XXL with a real bust/waist/hip/shoulder/back-length table, per-size rules, a graded nest, and per-size export), **full dart and pleat editing** (place, move, rotate, resize, delete darts; add, space, fold, move, resize, delete pleats; live 2D and 3D update), **BVH and ASCII FBX motion-capture import** with retime, rig retarget, and two-clip blend, and **SVG/DXF pattern export** that round-trips darts and pleats. It also closes the v1.8.0 rows that now work (grading, full dart/pleat manipulation, motion-capture import, pattern export). MCP has **58 tools** (eight new); pattern schema and result schema stay `1`.

### Added

- **Grading (`crates/muslin-core/src/grading.rs`, CLI, MCP, editor):** `GradeSize {Xs,S,M,L,Xl,Xxl}`, `GradeMeasurements`, `SizeMeasurementRow`, `measurement_table()`, `measurements_for(size)`, `GradingRule`, `grading_rules(base)`, `grading_rule(base,target)`, `grade_in_place`, `grade_pattern(pattern, base, target)`, `grade_nest(pattern, base, sizes, spacing_mm)`. Measurement table in cm (bust/waist/hip/shoulder/back length): XS 82/64/88/38/39, S 88/70/94/39.5/40, M 94/76/100/41/41, L 102/84/108/43/42, XL 110/92/116/45/43, XXL 118/100/124/47/44. Rules scale X by bust ratio and Y by back-length ratio about each piece's outline bounding-box centre; outlines, internal lines, darts, pins, tacks, pleats, trims, and buttonholes scale with their piece. `grade_nest` lays every size side by side with `@{size}` ids and `[SIZE]` names and remaps all references. Editor Grading panel shows the table, base size, nest gap, Show graded nest, Grade to size, and Export all sizes (12 SVG/DXF files); CLI `grade table|rules|apply|nest`; MCP `grade_table`, `grade_rules`, `grade_pattern`.
- **Dart and pleat editing (`pattern.rs`, `edit.rs`, `mesh.rs`, `validation.rs`, CLI, MCP, editor):** `Pleat.spacing_mm` (pitch for repeated pleats; 0 uses width) and `Pleat.fold_direction` (+1/-1 knife side; box folds both sides), validated and scaled by auto-fit; mesher repeats pleats at the pitch and mirrors knife pleats for -1 with default output unchanged. New edits `move_dart`, `resize_dart`, `remove_dart`, `move_pleat`, `resize_pleat`, `set_pleat_spacing`, `set_pleat_fold`. Editor adds Place dart, Intake/Length, Move X/Y, Rotate, Delete, and per-pleat Width/Depth/Spacing/Move X/fold kind/side; Add pleat modal has spacing and fold side; edits trigger live simulation, update 2D and 3D, undo, save/load, and export. CLI `move-dart`, `resize-dart`, `remove-dart`, `move-pleat`, `resize-pleat`, `set-pleat-spacing`, `set-pleat-fold`, `add-pleat --spacing --fold-direction`; MCP `edit_piece` actions `move_dart`, `resize_dart`, `remove_dart`, `move_pleat`, `resize_pleat`, `set_pleat_spacing`, `set_pleat_fold` and `pleat_spacing`/`pleat_fold_direction` on `add_pleat`.
- **Motion capture import, retime, retarget, and blend (`motion.rs`, samples, CLI, MCP, editor):** `MotionClip`, `MotionJointTrack`, `MotionRetime`, `import_bvh_motion`, `import_fbx_motion` (ASCII FBX animation curves; binary rejected), `import_motion_file`, `retime_motion_clip` (speed, start, optional duration, sample FPS), `blend_motion_clips` (name-matched joints, quaternion slerp), `motion_joint_mapping`, `retarget_motion_to_rig`, `blend_rig_clips`, `write_motion_clip`, `load_motion_clip`. Samples `examples/motion/walk.bvh` and `examples/motion/wave.fbx` (13 joints/models, 31 frames, 30 fps). Editor Motion capture panel (path, Import motion, summary, retime, Apply to rig, clip preview, Blend A/B with weight, name) uses the existing timeline transport to play/scrub the selected rig clip. CLI `import-motion`, `retime-motion`, `blend-motion`, `retarget-motion`; MCP `import_motion`, `retime_motion`, `blend_motion`, `apply_motion_to_rig`.
- **Pattern export SVG/DXF with round-trip (`pattern_export.rs`, `pattern_import.rs`, CLI, MCP):** `export_pattern_svg`, `export_pattern_dxf`, `write_pattern_file` draw outlines, seams, internal lines, full darts, and pleats as vector geometry and embed the complete pattern as metadata; `import_pattern_str` restores pieces, seams, internal lines, darts, pleats, and sewing exactly for exported files and keeps ordinary external SVG/DXF import working. CLI `export-pattern`; MCP `export_pattern`.
- **UI and screenshots:** Grading, Dart and pleat, and Motion capture panels; new `--ui-demo grading|dart-pleat|motion-import` states; six 1440 x 900 screenshots `assets/showcase/v19-grading-{light,dark}.png`, `v19-dart-pleat-{light,dark}.png`, `v19-motion-import-{light,dark}.png`; Primer tokens light/dark, Octicon SVGs only, no typed glyphs or emoji.
- **Tests:** core `tests/v19_grading.rs` (7), `v19_dart_pleat.rs` (5), `v19_motion.rs` (6), `v19_pattern_export.rs` (6); CLI `v19_grading_motion_and_edits_work_end_to_end`; MCP `v19_grading_edit_motion_tools_work`; app tests for grading, dart/pleat, motion, and transport (3 new). Full workspace suite: **226 passed, 0 failed**.

### Changed

- Schema stays `1`: new pattern fields use serde defaults so older `.muslin` files load. MCP has 58 tools (was 50); workspace version is 1.9.0; README, CHANGELOG, ROADMAP, MATRIX, CLI, MCP, DECISIONS, SPEC, EXPORT, PERFORMANCE, examples README, and `docs/releases/v1.9.0.md` updated.
- **Measured on `k11fifbu5e` (release CLI, 2 logical CPUs, AMD Ryzen 7 3800X, linux x86_64, process wall median of 10 runs):** grade apply M -> XXL **4.440 ms** (range 4.102-5.491), six-size nest **5.544 ms** (5.456-7.642), export-pattern SVG **4.859 ms** (3.143-7.485), DXF **5.872 ms** (2.814-9.471), import-motion BVH **2.652 ms** (2.468-9.355), FBX **3.229 ms** (3.120-3.706), retime-motion 1.5x 60 fps **2.902 ms** (2.869-3.198), blend-motion BVH+FBX 0.5 **4.057 ms** (4.028-4.636), retarget-motion onto the T-shirt rig result **14.596 ms** (11.970-26.486).
- **v1.9.0 fixed benchmark scenes (same VM, release, 5-run medians):** `tshirt_avatar_60` 182.3 ms, `layered_outfit_avatar_40` 142.8 ms, `ensemble_trims_avatar_60` 606.2 ms, `stack_three_layer_flat_60` 61.8 ms, `pressure_layers_1/2/3` 73.5 / 148.6 / 223.1 ms, `motion_still/walk/turn_45` 53.0 / 52.9 / 53.1 ms. The four v1.7 reference hashes are unchanged (`3ab2837072a18f9a`, `70f381628236a3d7`, `2ece042284727d65`, `e97757c3dc0e5c79`). v1.9.0 has no solver change and claims no speedup; v1.8.0 numbers were recorded earlier on the same VM. Report: `docs/benchmarks/v1.9.0.json`.

## [1.8.0] - 2026-12-22

Adds **real SVG and DXF pattern import** (outlines, closed holes, grain lines, and matching-edge seam lines that sew with the v1.7 arbitrary seam system and survive a drape), **layered garments with per-layer fabric and pressure** (0 to 2x inflation, inter-layer collision through a full drape), **walk and turn body motion** in the simulation (CLI, MCP, and editor), a **compact spatial-hash self-collision broad phase** with before/after timings, a finished **Primer Pattern/Layer/playback UI**, and a **live Xvfb + xdotool window check** of the new controls. MCP has **50 tools** (new `import_pattern`); pattern schema and result schema stay `1`.

### Added

- **SVG and DXF pattern import (`pattern_import.rs`, `pattern.rs`, `edit.rs`, CLI, MCP, editor):** `import_pattern_file`/`import_pattern_str`, `PatternImportOptions { scale, layer, sew_matching_edges }`, and `PatternImportReport`. SVG reads paths, polygons/polylines, lines, circles, and rects with mm user units from the viewBox width; DXF reads ASCII lines, circles, and closed lwpolylines with `$INSUNITS` conversion. Pieces are validated blocks with outlines, grain lines, and closed holes stored as `InternalLineKind::Hole` internal cut lines (closed/simple, drawn in the app, ignored as mesh cut-outs). Matching piece edges within 0.5 mm become seam lines and ordinary v1.7 arbitrary sewing relations; imported pieces survive a drape. Sample round-trip files `examples/patterns/muslin_sample_tee.svg` and `.dxf` (2 pieces, 1 hole, 2 grain lines, 2 sewing relations). Editor top-bar upload Octicon opens the Pattern import dialog (source path, Scale, Layer, "Find matching piece edges and sew them", Import/Cancel); CLI `muslin import-pattern`; MCP `import_pattern`.
- **Layered garments with per-layer fabric and pressure (`sim.rs`, CLI, MCP, editor):** `SimConfig.layer_settings: Vec<LayerSetting { layer, fabric: Option<FabricKind>, pressure_scale }>` with `pressure_scale` in 0..=2; per-layer fabric overrides the default (piece fabrics take precedence) and pressure applies `pressure_pa * pressure_scale`. Cross-layer collision keeps layers separated through a full drape. Editor Layer stack panel at the top of the inspector with per-layer pill, fabric combo, and pressure `DragValue`; CLI `simulate --layer-fabric LAYER=FABRIC` and `--layer-pressure LAYER=SCALE` (repeatable); MCP `run_simulation.layer_settings`.
- **Walk and turn body motion (`avatar.rs`, `sim.rs`, CLI, MCP, editor):** `BodyMotion { None, Walk, Turn }` and `body_motion_cycles`; step-wise procedural rig transforms (walk limb swings, turn yaw sweep ±0.85 rad) require `avatar = true` and no imported avatar. The cloth follows through the full cycle and stays sewn; summary reports motion kind, step range, cycles, and peak centroid displacement. Editor Layer stack adds Body motion and Cycles controls; timeline adds Loop playback toggle and playback speed cycle 0.5x/1x/2x. CLI `simulate --body-motion walk|turn --motion-cycles N`; MCP `run_simulation.body_motion`/`body_motion_cycles`.
- **Compact spatial-hash self-collision broad phase (`sim.rs`):** packed `u64` cell keys in an open-addressed table map to contiguous particle buckets in `SelfCollisionScratch`; ascending particle order preserves the original pair visitation order and output. Fixed-scene before/after on `pressure_layers_3`, same VM `k11fifbu5e`: 223.5 ms wall median (legacy, 3 runs) -> 218.0 ms (5 runs), -5.5 ms (-2.5%). Reference scene hashes unchanged.
- **UI and screenshots:** new `--ui-demo pattern|layer-stack|motion` states (headless and live). Primer tokens light/dark, Octicon SVGs only, no typed glyphs or emoji, controls above the fold at 1440 x 900. New headless screenshots: `assets/showcase/v18-pattern-light.png`, `v18-pattern-dark.png`, `v18-layer-stack-light.png`, `v18-layer-stack-dark.png`, `v18-motion-light.png`, `v18-motion-dark.png`.
- **Live window check:** real release `muslin-editor` window under Xvfb with llvmpipe Vulkan and xdotool on `k11fifbu5e`: clicked the top-bar upload Octicon, focused the source field, typed the DXF path with ctrl+a, clicked Import (pattern switched to uppercase DXF FRONT/BACK), changed L1 fabric Wool -> Silk via combo, dragged L0 pressure 1.00x -> 2.00x, selected Walk cycle, and clicked speed 2.0x, loop, and play. Captures: `assets/showcase/v18-live-pattern.png`, `v18-live-pattern-dialog.png`, `v18-live-layer.png`.
- **Tests:** core `tests/v18.rs` (four tests: SVG/DXF import round trip and drape, scale/options, layered pressure separation, walk/turn stay sewn); CLI/MCP version and tool-count expectations updated (MCP 50 tools).

### Changed

- Schema stays `1`: new fields use serde defaults so older `.muslin` and result JSON files load. Layer settings and body motion live in `SimConfig`/app settings, not in `.muslin`.
- MCP has 50 tools (was 49; new `import_pattern`); workspace version is 1.8.0; README, CHANGELOG, ROADMAP, MATRIX (57 yes, 0 partial, 0 no), CLI, MCP, DECISIONS, SPEC, EXPORT, FABRIC, PERFORMANCE, and `docs/releases/v1.8.0.md` updated.
- **Measured import time (release build, host `k11fifbu5e`, 2 logical CPUs, AMD Ryzen 7 3800X, linux x86_64, median of 10 runs):** `muslin_sample_tee.svg` 0.069 ms (range 0.062-0.088 ms), `muslin_sample_tee.dxf` 0.048 ms (range 0.045-0.081 ms); process wall median 1.70 ms SVG / 1.48 ms DXF.
- **Measured layer cost (same VM, release, 5-run medians):** `pressure_layers_1` 72.7 ms wall (772 particles), `pressure_layers_2` 146.9 ms (1544 particles, 2.02x single), `pressure_layers_3` 218.0 ms (2316 particles, 3.00x single).
- **Measured motion (same VM, release):** fixed 45-step scenes, 5-run medians: `motion_still_45` 52.4 ms, `motion_walk_45` 52.4 ms, `motion_turn_45` 52.9 ms (585 particles). CLI 45 steps spacing 40 substeps 1 iterations 8: frames at steps 0/15/30/45, motion steps 1..=45 one cycle; final max stitch gap still 0.53 mm, walk 0.65 mm, turn 3.80 mm; peak centroid displacement walk 1.48 mm, turn 6.67 mm.
- **Full v1.8.0 benchmark (same VM, release, 5 runs):** `tshirt_avatar_60` 177.8 ms, `layered_outfit_avatar_40` 140.7 ms, `ensemble_trims_avatar_60` 596.8 ms, `stack_three_layer_flat_60` 61.2 ms, `pressure_layers_1/2/3` 72.7 / 146.9 / 218.0 ms, `motion_still/walk/turn_45` 52.4 / 52.4 / 52.9 ms. Report: `docs/benchmarks/v1.8.0.json`. v1.7.0 numbers were measured on other VMs (`rqsekr2v1k`, `bmbp3lu6s4`) and are not compared as speedups.

## [1.7.0] - 2026-12-22

Adds **rigid trim bodies** (buttons, zipper sliders, and pulls collide with cloth and stay on the surface), a **per-tooth zipper animation** driven by slider position, **arbitrary seam sewing**, a **rig editor** (joint add/remove/move/rename/parent, CCD IK handles, clip retargeting, GLB export validation), a real **Xvfb + xdotool live window check** of the Trim, Blocks, and Rig panels, and finished Primer UI for the Rig panel and trim readouts. MCP has 49 tools (six new); pattern schema and result schema stay `1`.

### Added

- **Rigid trim bodies (`trims.rs`, `mesh.rs`, `sim.rs`, result JSON):** `TrimBodyKind`, `TrimBodySpec`, `TrimToothSpec`; `TrimMesh.bodies`/`teeth`; button bodies, zipper slider and pull bodies, and full-length zipper teeth with per-tooth open/side state. Runtime `TrimBodyRuntime` integrates each body with gravity, a tether spring to its cloth bindings, triangle collision and friction, and push-out on nearby cloth particles. Result JSON adds `trims[].bodies/teeth/slider_travel/...`, public `ResultTrimBody`/`ResultZipperTooth`, and summary counts `trim_body_count`, `trim_body_collision_count`, `zipper_tooth_count`, `zipper_open_tooth_count`.
- **Per-tooth zipper slider and pull (`trims.rs`, `sim.rs`, editor):** zipper teeth are generated along the full length and open tooth by tooth as the slider moves; fully-open marks all teeth open. Editor Trim panel shows zipper open fraction, teeth open/total, slider and pull positions, rigid trim body counts and contacts solved.
- **Arbitrary seam sewing (`edit.rs`, CLI, MCP, editor):** `sew_seams`, `unsew_seams`; any seam line can sew to any other seam line on any piece (including two seams on one piece), independent of sleeve/armhole/side/shoulder roles; relations survive a drape and can be unsewn and listed with both seams, stage, timing, and seam existence. CLI `sew-seams`, `unsew-seams`, `list-sewing`; MCP `sew_seams`, `unsew_seams`, `list_sewing`; editor Blocks panel Seam A / Seam B combos, Sew seams, list with unsew.
- **Rig editor and IK/retarget (`rig.rs`, CLI, MCP, editor):** `RigIkHandle`, `RigData.ik_handles` (serde default), joint `add_joint`, `remove_joint`, `move_joint`, `rename_joint`, `set_joint_parent`, `ik_chain`, `add_ik_handle`, `solve_ik_handle` (CCD), `apply_ik_handle`, `retarget_clip`. Joint removal remaps skin weights, clip tracks, and handles and keeps skin joint indices `0..n` in order. Editor Rig panel (joint combo/name/parent/XYZ/Update/Add/Remove, IK add/solve, retarget, Export GLB / Rig JSON); CLI `rig list|add-joint|remove-joint|move-joint|rename-joint|set-parent|add-ik|solve-ik|retarget` and `export-rig`; MCP `edit_rig`, `retarget_rig`, `export_rig`.
- **Live window check (`muslin-editor`, Xvfb, xdotool):** the real editor window ran under Xvfb with llvmpipe Vulkan and was driven with xdotool: typing in trim/joint fields, DragValue drags, combo popups, zipper slider drag, Add trim, Sew seams, Add/Solve IK, Update joint, and Retarget. Captures: `assets/showcase/v17-live-trim-slider.png`, `v17-live-blocks-sewn.png`, `v17-live-rig-retarget.png`.
- **UI:** Rig panel and trim readouts use Primer tokens light/dark and existing Octicon SVGs only (no typed glyphs or emoji), fit at 900 px with nothing below the fold. New headless screenshots in both themes: `assets/showcase/v17-trim-light.png`, `v17-trim-dark.png`, `v17-blocks-light.png`, `v17-blocks-dark.png`, `v17-rig-light.png`, `v17-rig-dark.png`.
- **Tests:** core `tests/v17.rs` (six tests: rigid trim bodies and no pass-through, per-tooth zipper/slider travel, arbitrary seams survive drape/unsew/list, same-piece seam, rig editing keeps export valid, IK/retarget/export).

### Changed

- Schema stays `1`: all new fields use serde defaults so older `.muslin`, rig, and result JSON files load.
- MCP has 49 tools (was 43; six new); workspace version is 1.7.0; README, CHANGELOG, ROADMAP, MATRIX, CLI, MCP, DECISIONS, SPEC, EXPORT, FABRIC, PERFORMANCE, and `docs/releases/v1.7.0.md` updated.
- **Measured cost (release build, host `rqsekr2v1k`, 2 logical CPUs, AMD Ryzen 7 3800X, linux x86_64, 3 runs):** `ensemble_trims_avatar_60` 612.0 ms wall / 610.0 ms CPU / 8.5 MiB peak RSS, against 450.7 ms / 450.0 ms / 8.8 MiB in v1.6.0 on the same VM and scene: +161.3 ms wall (+35.8%) for rigid trim bodies and per-tooth zippers. Other scenes: `tshirt_avatar_60` 181.4 ms / 8.3 MiB, `layered_outfit_avatar_40` 152.6 ms / 8.5 MiB, `stack_three_layer_flat_60` 62.0 ms / 8.5 MiB. Report: `docs/benchmarks/v1.7.0.json`.
- Khronos glTF-Validator 2.0.0-dev.3.10 on exported rigged GLB: 0 errors, 0 warnings (4 infos, 9 hints; `animationCount: 4`, `hasSkins: true`).

## [1.6.0] - 2026-12-22

Adds **trim simulation and closures** (trim colliders, buttonholes with fastening, opening zippers), **sewn blocks** (`sew_block`/`unsew_block`, ensemble sleeve sewn into the armhole), **rigging and animation export** (generated skeleton, skin weights, baked walk/turn clips in glTF/GLB), a **benchmark harness** with wall/CPU/peak-RSS JSON and docs table, and full Primer UI for the new controls. MCP has 43 tools (eight new); pattern schema and result schema stay `1`.

### Added

- **Trim physics and closures (`pattern.rs`, `validation.rs`, `edit.rs`, `trims.rs`, `mesh.rs`, `sim.rs`, CLI, MCP, editor):** `Buttonhole { id, name, piece, at, angle_deg, length_mm }`, `Pattern.buttonholes`, `PatternSummary.buttonhole_count`; `Trim.buttonhole`, `Trim.fastened`, `Trim.open_fraction`. `TrimMesh.colliders` holds sphere colliders for buttons and capsule colliders for zippers; `project_trim_collisions` pushes non-owning-piece cloth particles out of collider volumes. Zipper stations open when `open_fraction > 1 - open_fraction` and change rest geometry to an open gap, changing the simulated shape. Topology gains trim colliders, buttonholes, button closures (projected to the hole, excluded from self-collision), and zipper pairs. Result JSON adds `trims[].buttonhole/fastened/open_fraction/collides`, `buttonholes[]`, and summary fields `buttonhole_count`, `fastened_button_count`, `zipper_constraint_count`, `zipper_open_count`, `trim_collision_count`, `trim_collider_count`.
- **Trim and closure UI/CLI/MCP:** Editor Trim panel adds a Buttonholes subsection (X/Y/angle/length, Add buttonhole, hole list with Fasten/Unfasten/remove) and a zipper open slider. CLI `add-buttonhole`, `list-buttonholes`, `remove-buttonhole`, `fasten-button`, `unfasten-button`, `set-zipper`. MCP `add_buttonhole`, `list_buttonholes`, `remove_buttonhole`, `fasten_button`, `unfasten_button`, `set_zipper`.
- **Blocks that sew (`blocks.rs`, `templates.rs`, `edit.rs`, CLI, MCP, editor):** `sew_block(pattern, piece_id, target)` and `unsew_block(pattern, piece_id)` connect a block's seams to target seams (sleeve cap front/back to armholes, underarms to each other; generic blocks pair matching side/shoulder seams), add stitch relations, keep darts/seam lines editable, and leave the pattern unchanged on failure. The `ensemble` template now includes a sleeve block with three sleeve relations and five buttonholes; the front button trim is fastened through `placket-hole-1`. CLI `sew-block`, `unsew-block`; MCP `sew_block`, `unsew_block`; editor Blocks panel adds Sew block and Unsew block.
- **Rigging and animation export (`rig.rs`, `sim.rs`, `gltf.rs`, CLI, MCP, editor):** generated 13-joint humanoid skeleton fitted to the garment bounds; two nearest-joint inverse-square vertex skin weights; `walk` and `turn` clips baked from solver frame times. `SimConfig.rig_animation` forces frame capture; `SimulationResult.rig` stores joints, weights, and clips. glTF/GLB export writes `JOINTS_0`/`WEIGHTS_0`, joint nodes, a skin with inverse bind matrices, and animations `cloth_baked`, `walk`, `turn`; rig is attached when `include_animation` is true and the mesh is not decimated. CLI `simulate --rig-animation` and `export-rig`; MCP `run_simulation.rig_animation` plus `rig` in the response; editor export modal rig checkbox.
- **Benchmark harness (`bench.rs`, CLI):** `muslin bench --runs N --json PATH --markdown PATH [--json-stdout]` runs four fixed scenes (`tshirt_avatar_60`, `layered_outfit_avatar_40`, `ensemble_trims_avatar_60`, `stack_three_layer_flat_60`) and records wall time, CPU time (Linux `/proc/self/stat` utime+stime), peak RSS (`/proc/self/status` VmHWM), hostname, CPU count, CPU model, per-run arrays, medians, and determinism hashes. First measured report: `docs/benchmarks/v1.6.0.json` and [PERFORMANCE.md](PERFORMANCE.md#v160-measurements-2026-12-22).
- **UI:** Trim panel uses a Primer segmented control for Button/Zipper/Piping, fits the 320 px inspector at 900 px height (zipper slider, buttonhole controls, and hole actions visible), and Blocks panel adds Sew block/Unsew block. Screenshots `assets/showcase/v16-trim-light.png`, `v16-trim-dark.png`, `v16-blocks-light.png`, `v16-blocks-dark.png`.
- **Tests:** core `tests/v16.rs` (five tests covering closures/results, buttonhole editing, zipper opening, sleeve sewing with editable darts, rig glTF/GLB skin and animations); CLI `v16_buttonholes_fastened_buttons_zipper_sewn_block_and_rig_work_end_to_end`; MCP `v16_buttonholes_fastened_buttons_zipper_sew_and_rig_tools_work`.

### Changed

- Schema stays `1`: all new fields use serde defaults so older `.muslin` and result JSON files load.
- MCP has 43 tools (was 35); workspace version is 1.6.0; README, CHANGELOG, ROADMAP, MATRIX, CLI, MCP, DECISIONS, SPEC, EXPORT, FABRIC, PERFORMANCE, and `docs/releases/v1.6.0.md` updated.
- glTF/GLB rig output validated with Khronos glTF-Validator 2.0.0-dev.3.10: 0 errors, 0 warnings (5 infos, 13 hints on an ensemble run at 12 steps).

## [1.5.0] - 2026-12-22

Adds **3D trim and hardware** (buttons, zippers, piping), **garment blocks** (bodice, sleeve, skirt in XS-XL), **knife and box pleats with repeat count**, and a new **`ensemble`** template with Trim and Blocks editor panels. Trims follow the cloth and appear in the viewport, renders, and OBJ/FBX/glTF exports. MCP has 35 tools (six new). Pattern schema and result schema stay `1`.

### Added

- **Trims (`crates/muslin-core/src/{pattern.rs,trims.rs,mesh.rs,sim.rs,meshio.rs,export.rs,gltf.rs}`, `muslin-render`, CLI, MCP, editor):** `Pattern.trims`, `Trim`, `TrimKind {Button, Zipper, Piping}`, `TrimAttachment {Seam{seam}, InternalLine{line}}`; `spacing_mm`, `size_mm`, `offset_mm`, `start_mm`, `material` from the fabric library. Geometry builders: button disc + shank + crossed thread bars; zipper tape + alternating teeth + slider + pull; rounded 8-sided piping tube + caps. Vertices bind to the nearest cloth triangle (barycentric weights + local frame offset) so trims follow the drape. Editor Trim panel with type picker, piece/edge selection, spacing, size, offset, start, material, add, list, per-trim offset drag, and remove. CLI `add-trim`, `list-trims`, `move-trim`, `remove-trim`; MCP `add_trim`, `list_trims`, `move_trim`, `remove_trim`; validation of ids, ranges, and edge references.
- **Garment blocks (`crates/muslin-core/src/blocks.rs`, CLI, MCP, editor):** `BlockKind {Bodice, Sleeve, Skirt}`, `BlockSize {XS, S, M, L, XL}`, fixed measurement charts, `BlockInfo`, `list_blocks`, `get_block`, `insert_block`. Bodice front/back with neckline, armholes, shoulder/side seams, waist darts, and grainlines; sleeve with cap curves and underarm seams; skirt front/back with side seams, waist darts, and hem. Inserted pieces are normal editable pieces. Editor Blocks panel (kind, size cards, measurement preview, Insert block); CLI `blocks list`, `blocks show`, `add-block`; MCP `list_blocks`, `insert_block`.
- **Pleats and tacks construction:** `Pleat.kind {Knife, Box}` and `Pleat.count` (1..=64); count repeats parallel pleats at the width pitch; box folds spread and lift both sides with crease pairs; knife folds to one side. Editor modal and pleat list show kind and count; CLI `add-pleat --kind --count`; MCP `edit_piece add_pleat` `pleat_kind`/`pleat_count`; batch `add_pleat kind=... count=...`.
- **Ensemble template:** `TemplateKind::Ensemble` / CLI/MCP `ensemble` / editor `--ui-demo trim` and `--ui-demo blocks`: size-M bodice shirt and pleated skirt with sewn side/shoulder seams, box and knife pleats, waist tacks, centre-front zipper, placket buttons, and neckline piping.
- **Exports and renders:** OBJ/FBX/glTF/GLB include trim groups/nodes and trim materials plus `trim_thread`; renderer draws trim bodies and threads/teeth. Result schema carries `trims` with vertices, triangles, thread triangles, and bindings; `SimulationSummary.trim_count`; `PatternSummary.trim_count`.
- **Showcase and tests:** `assets/showcase/v15-trim-light.png`, `v15-blocks-dark.png`, `v15-ensemble-front.png`, `v15-ensemble-back.png`, `v15-hardware-closeup.png`; core `tests/v15.rs`, CLI test `v15_trims_blocks_ensemble_and_pleats_work_end_to_end`, MCP test `v15_trim_and_block_tools_work`.

### Changed

- Schema stays `1`: new fields use serde defaults so older `.muslin` and result files load; `Trim.attachment` serialises flattened with tag `attachment`.
- MCP has 35 tools (was 29); workspace version is 1.5.0; README, MATRIX, ROADMAP, CHANGELOG, SPEC, CLI, MCP, FABRIC, EXPORT, PERFORMANCE, DECISIONS, examples README, and release notes updated.

## [1.4.0] - 2026-12-21

Adds **OBJ and glTF/GLB avatar import with cloth collision**, **animated glTF/GLB drape with timeline scrubbing**, **multi-layer cloth collision** with a three-layer `stack` template, a **built-in 20-preset fabric library with search**, and a **faster solver** with a measured before/after table. MCP has 29 tools (new `search_fabrics`). Pattern schema and result schema stay `1`.

### Added

- **Avatar import (`crates/muslin-core/src/body.rs`, `sim.rs`, `muslin-render`, editor, CLI, MCP):** `ImportedAvatar`, `AvatarCollider` (BVH triangle projection with pseudo-normal inside/outside test), `load_avatar_file`, `load_avatar_file_with_clip`; `.obj`, `.gltf`, `.glb` with data-URI buffers; normalization to metres; optional skinning and animation clips (`AvatarAnimation`). The imported body replaces the mannequin in renders and collides with cloth. Imported triangles must be outward-wound. Editor Avatar panel import path/button/summary/remove; headless `--avatar-file`, `--avatar-animation`; CLI `simulate --avatar-obj/--avatar-gltf/--avatar-animation`; batch `avatar_obj/avatar_gltf/avatar_animation`; MCP `run_simulation` same args plus `avatar_mesh`/`body_frames` response fields.
- **Animated drape:** per-step skinned body posing and collider update, frame capture `body_positions_m` in `SimulationFrame`, timeline scrubbing of posed frames in the editor and renderer. Example `examples/avatar-rigged.glb` with `sway` clip.
- **Multi-layer cloth:** per-piece thickness in cross-layer contact, symmetric mass-weighted cross-layer response, `layer_gap_mm`, layer ordering preserved for a 3-layer stack, `TemplateKind::Stack` / CLI template `stack` / MCP template `stack` / editor `--ui-demo layers`.
- **Fabric library:** 20 `FabricKind` presets with density, thickness, stretch, bend, shear, colour, category, description, tags, aliases; `FabricPresetInfo`, `search_fabrics`. CLI `muslin fabric list [--search] [--json]`, `muslin fabric show NAME [--json]`; MCP `search_fabrics`; editor Physics panel search field and clickable result cards; 12 new renderer fabric materials.
- **Examples:** `examples/avatar-body.obj`, `examples/avatar-rigged.glb`, `examples/avatar-static.gltf`.
- **Tests:** core OBJ avatar collision, stacked layer order, animated GLB example drape/frames; CLI v1.4 fabric and end-to-end avatar/stack; MCP v1.4 fabric search/avatar animation tool test.

### Changed

- Solver self-collision reuses scratch buffers (`SelfCollisionScratch`), uses FNV `GridHasher`, squared-distance and max-target early rejects; collider rejection avoids `sqrt`. Measured 1.05x-1.12x on four named-machine workloads (see [PERFORMANCE.md](PERFORMANCE.md#v140-measurements-2026-12-21)); no behaviour change claimed.
- MCP server has 29 tools (was 28); workspace version is 1.4.0; README, MATRIX, ROADMAP, CHANGELOG, SPEC, CLI, MCP, FABRIC, EXPORT, PERFORMANCE, DECISIONS, examples README, and release notes updated.

## [1.3.0] - 2026-12-21

Closes the two partial core-loop rows from v1.2.0: **full two-leg darts** and **all-quad retopology**. Also adds explicit sewing start/release timing for seams, pins, and tacks (shown on the timeline), and OBJ `.mtl` material sidecars with colour, roughness, and texture paths. Matrix moves to **33 yes, 0 partial, 0 no**; MCP adds `set_sewing_timing` (28 tools). Pattern schema and result schema stay `1`; older patterns and results still load.

### Added

- **Full darts (`crates/muslin-core/src/pattern.rs`, `edit.rs`, `mesh.rs`, `sim.rs`):** `DartSpec { apex, leg_a, leg_b }` stored on an internal line of kind `dart`, with `mouth_center()`, `intake_mm()`, `length_mm()`, and validation. The mesher closes the wedge between the legs in the rest shape and adds lift plus crease pairs; the solver uses those crease constraints. Core operations `add_dart`, `update_dart`, `set_dart_intake`, `rotate_dart`, and `transfer_dart` are exported from `muslin-core`. Legacy `dart` internal lines with no `dart` spec keep the old fold-line path.
- **Dart tools in CLI, MCP, and the editor:** CLI `add-dart` (with optional `--intake`), `set-dart --intake`, `rotate-dart --degrees`, `transfer-dart --apex X,Y --at X,Y`; MCP `edit_piece` actions `add_dart`, `set_dart`, `rotate_dart`, `transfer_dart`; editor Dart tool creates a full dart when dragged, canvas handles drag the apex and both legs, and the piece inspector edits intake and rotates ±5°.
- **All-quad retopology (`crates/muslin-core/src/retopo.rs`):** default output is a true quad mesh with three quads per source triangle (linear Catmull-Clark step), UVs interpolated from the selected UV layout, smooth area-weighted quad normals, `quad_only: true`, and `triangles` always empty. `RetopoOptions.target_quads` / CLI `--retopo-quads` / MCP `retopo_quads` / export modal quad budget runs seam-preserving QEM decimation first; the budget is a target and can stay above the requested count when seam-pinned boundaries block further reduction (the report gives the real count).
- **Explicit sewing, pin, and tack release timing (`pattern.rs`, `mesh.rs`, `sim.rs`, `edit.rs`):** optional `start_step` and `release_step` on each `SewingRelation` (1-based steps, `release_step > start_step`), and optional `release_step` on each `PinGroup` and `Tack`. Explicit sewing timing overrides the stage schedule for that relation and can release a stitch after its release step; a pin releases at its step (freeing its particles) and a tack is skipped from its release step. The editor timeline draws green ticks for sewing starts and amber ticks for seam, pin, and tack releases, with a cue count in the frame readout. CLI `add-sewing --start-step/--release-step`, `set-sewing-timing`, `set-pin-release`, `set-tack-release`; MCP `add_sewing` timing args, `set_sewing_timing`, and `edit_piece` actions `set_pin_release`/`set_tack_release` plus `add_tack` `release_step`; batch `add_sewing` timing options; editor Add sewing fields plus selected-relation timing editor and Clear.
- **OBJ `.mtl` sidecars and texture maps (`crates/muslin-core/src/export.rs`):** `export_mtl_string` writes one material per fabric (`newmtl fabric_<name>`, `Kd`, `Ks`, `Ns`, `d`, `Pr`). OBJ exports write `<stem>.mtl` beside the OBJ, add `mtllib <stem>.mtl`, and generate two 64 x 64 PNG maps per fabric (`<stem>_fabric_<name>_diffuse.png` and `<stem>_fabric_<name>_roughness.png`) referenced by `map_Kd` and `map_Pr`. The PNG encoder is dependency-free Rust. README and EXPORT document opening the pair in Blender and Autodesk Maya.

### Changed

- Retopo OBJ is now all-quad by default; the header reports `# quad only: true`, `# leftover triangles: 0`, and the optional `# target quads: N`. The default output has `3 * source_triangles` quads. Existing QEM decimation and uniform remesh tools are unchanged.
- MCP server has 28 tools (was 27) and returns quad-only retopo details (`quad_only`, `quad_coverage`, `quads`, `triangles: 0`, `source_triangles`, `target_quads`).
- Workspace and crate versions are `1.3.0`; docs, matrix, roadmap, and release notes updated.

### Fixed

- OBJ tests compare outputs from different file stems while ignoring the `mtllib` line, and check the sidecar `.mtl` and generated PNG maps exist with fabric materials.


## [1.2.0] - 2026-12-20

GitHub Primer UI release: the editor now uses GitHub Primer as its single UI standard, with real `@primer/primitives` light and dark tokens, real `@primer/octicons` SVG icons, a working System/Light/Dark theme setting, and real windowed captures in both modes under Xvfb with llvmpipe. This is a UI release: solver, pattern/result schemas, CLI, batch, and MCP behaviour are unchanged (27 MCP tools); the core-loop matrix stays at 31 yes, 2 partial, 0 no.

### Added

- **Primer theme module (`crates/muslin-app/src/primer.rs`):** real values from `@primer/primitives` 11.10.1 for light and dark palettes (`fgColor-*`, `bgColor-*`, `borderColor-*`, `control-bgColor-*`, `control-checked-bgColor-*`, `button-primary-*`, `button-danger-*`, `focus-outlineColor`, `selection-bgColor`, `overlay-backdrop-bgColor`, `shadow-resting-*`), the Primer type scale, verbatim `FONT_STACK_SANS`/`FONT_STACK_MONO` strings, 4 px spacing scale (`SPACE_XXS`..`SPACE_XL`), radii (`RADIUS_SMALL` 3, `RADIUS_DEFAULT` 6, `RADIUS_LARGE` 12), control sizes (`CONTROL_SMALL` 28, `CONTROL_MEDIUM` 32, `CONTROL_LARGE` 40), and `BORDER_DEFAULT` 1. Semantic accessors (`bg()`, `surface()`, `text()`, `muted()`, `brand()`, `success()`, `warning()`, `danger()`, `info()`, `line()`, `line_strong()`) read the active palette at runtime.
- **Primer visuals and components:** egui visuals derived from Primer tokens (light and dark), and custom widgets `icon_button` (32 x 32, 16 px octicon, 6 px radius, tooltip), `action_button`/primary/danger buttons, `checkbox` (16 px box with real octicon check), `slider` (accent range and ringed thumb), `segmented` control, status `pill`, `section_label`, and `draw_mark`.
- **Theme selection:** `ThemeMode::{System, Light, Dark}`; System follows the OS theme and falls back to light. Settings → Theme segmented control applies immediately and saves to `~/.muslin/ui-theme` (`System`, `light`, `dark`); preference loads at startup. CLI `muslin-editor --theme system|light|dark` overrides for one run (window or `--screenshot`) without saving. New headless states `--ui-demo settings` and `--ui-demo physics`.
- **Octicons:** replaced the Lucide set with 38 unmodified `@primer/octicons` 19.44.0 SVG files in `crates/muslin-app/assets/octicons/`. `crates/muslin-app/src/icons.rs` parses the real SVG path data (all commands, even-odd fill), rasterises once per `(context, icon)` to a 64 x 64 supersampled alpha texture cached per UI thread, and tints it with the active foreground role. Old UI aliases map to real octicon names (for example `save` → `file-check-16`, `magnet` → `table-16`, `spline` → `graph-16`, `layers` → `stack-16`, `rotate-3d` → `sync-16`, `library` → `book-16`). Layer −/+ controls and all icon buttons use octicons; no typed glyph or emoji is used for a UI icon.
- **Screenshots and showcase:** `assets/showcase/v12-primer-light.png` and `v12-primer-dark.png` (1440 x 900) are real windowed captures of `muslin-editor` running under Xvfb with llvmpipe in both modes; `v12-primer-2d-light.png`, `v12-primer-settings-dark.png`, `v12-primer-library.png`, `v12-primer-export-light.png` (1600 x 1000) come from the headless screenshot path.
- **Tests:** primer unit tests for theme resolution (System/Light/Dark with OS dark/light/unknown), saved-preference parsing, and light/dark body-text contrast ratios (at least 4.5:1) alongside the existing app tests.

### Changed

- **Editor restyle:** every panel, menu, button, input, list, table, tab, toggle, slider, dialog, and modal uses Primer tokens and components: top bar and file actions, 2D pattern canvas grid/rulers/chips/seam labels, 3D viewport toolbar/pills/overlay hint, left tool rail, design assistant, pieces/layers/selected piece, sewing list, fit readout, timeline, status bar, export modal, pattern library, Save As, validation banner, dirty prompt, confirm dialogs, and settings. Modals are opaque Primer cards with dimmed backdrop, 12 px radius, header close octicon, and `.fade_in(false)`. Layout sizes: top bar 48, tool rail 48, inspector 320, timeline 48, status bar 32; UI text minimum 12 px; control radii 6 px.
- **Seam hints:** label background width is measured with the real monospace layout instead of an estimated character width, vertical stagger uses 5 levels, and labels are clamped inside the canvas, so long seam labels no longer clip at the canvas edge in 2D mode.
- Workspace and crate versions are `1.2.0`; `Cargo.lock` and CLI/MCP version expectations updated. Pattern schema stays `1`; result schema stays `1`.
- `--help` lists `--theme system|light|dark` and the new `--ui-demo settings`/`physics` states.

### Removed

- Meridian `crates/muslin-app/src/theme.rs` and the old Lucide `crates/muslin-app/assets/icons/` set; replaced by `primer.rs` and `assets/octicons/`.

### Known limitations

- Windowed rendering in both themes is verified by real Xvfb captures, but live pointer dragging, keyboard shortcuts, modal clicks, and clicking the Settings theme control were not manually tested in this VM; verification used headless screenshots with real app state, Rust tests, and real window capture.
- egui cannot query OS font stacks, so bundled Inter and JetBrains Mono stand in for Primer's Mona Sans/system sans and monospace stacks. The 3D viewport scene, SVG software preview, and `render-3d` output keep their existing studio/preview look; surrounding chrome and overlays follow the theme.
- No functional changes: the matrix remains 31 yes, 2 partial, 0 no (darts and retopology partial), MCP remains 27 tools, and the CLI commands are unchanged except the editor's `--theme` flag.
- Windowed frame rate and hardware GPU performance remain unmeasured; all timings are from llvmpipe on the named VM.

## [1.1.0] - 2026-12-20

Sewing order and automatic fit resize release: sewing relations now carry stages that activate in sequence during simulation, and any pattern can be auto-fitted to the avatar through the editor, CLI, batch, and MCP. Matrix result: 31 yes, 2 partial, 0 no; the gap list now has darts and retopology only.

### Added

- **Sewing order (`muslin-core`):** `SewingRelation.stage: u32` (serde default 0, validated 0..=999), `PatternSummary.sewing_stage_count`, `set_sewing_stage(pattern, sewing_id, stage)` (exported at crate root), `ClothTopology.stitch_stage`, `SewingMeshReport.stage`, `SimConfig.sewing_ramp_steps: Option<usize>` (validated 1..=steps), and `SimulationSummary.sewing_max_stage` / `sewing_ramp_steps`. Stage 0 is sewn from step 1; stage k activates at step `1 + ceil(ramp * k / (max_stage + 1))` where `ramp` is `sewing_ramp_steps` or the full step count. Staged activation applies to both PBD and XPBD loops. Patterns whose stages are all 0 simulate bit-identically to v1.0.0.
- **Automatic fit resize (`muslin-core::pipeline`):** `AutoFitOptions { max_iterations, sim }`, `AutoFitResult { pattern, result, fit_report }`, and `auto_fit_pattern(&Pattern, &AutoFitOptions)` run the critique/retry loop on any pattern (baseline plus up to 4 candidates, default 2), force the avatar on, keep the highest fit score (ties keep the earlier run), and return the best pattern, its simulation result, and the full fit report. `transform_pattern_ease` now also transforms pin points, tacks (points and line targets), internal lines, and pleats; width ease scales uniformly about X = 0 and length scales about Y = 0 (or the pattern's minimum Y near zero).
- **CLI:** `set-sewing-stage <INPUT> --id ID --stage N [--output PATH]`; `auto-fit <INPUT> [--max-iterations 2] [--steps N] [--spacing MM] [--substeps N] [--iterations N] [--fabric NAME] [--body-size s|m|l] [--body-pose a-pose|t-pose|arms-down|sitting] [--output PATH] [--result PATH] [--report PATH] [--json]`; `add-sewing --stage N [--output PATH]`; `simulate --sewing-ramp-steps N`. Batch adds `set_sewing_stage id=ID stage=N`, `add_sewing ... stage=N`, and `simulate ... sewing_ramp_steps=N`.
- **MCP:** new tools `set_sewing_stage` and `auto_fit_pattern` (27 tools total); `add_sewing` gains `stage?`; `run_simulation` gains `sewing_ramp_steps?`; `run_simulation` summary includes `sewing_max_stage` and `sewing_ramp_steps`. `auto_fit_pattern` commits the best pattern as active and stores its result with `stale: false`.
- **Editor:** sewing stages (Stage field in the Add sewing modal, `stage N` on every sewing row, Stage −/+ controls for the selected relation, stage passed through the edit/undo path); **Auto-fit pattern** button in the inspector with a worker that runs baseline plus up to 2 candidates, applies the best pattern, updates the result and fit readout, and reports the kept iteration and score; new `--ui-demo auto-fit` headless state that runs the real worker path (`max_iterations = 1`, steps capped at 80).
- **Tests:** `muslin-core::sim::tests::staged_sewing_delays_later_stages`, `muslin-core::edit::tests::set_sewing_stage_validates_and_updates`, `muslin-core::pipeline::tests::auto_fit_loop_reports_iterations_and_keeps_best`; CLI `v11_sewing_order_and_auto_fit_work`; MCP `v11_sewing_stage_and_auto_fit_tools_work`. Full workspace suite passes; fmt and clippy clean.
- **Docs:** updated [MATRIX.md](MATRIX.md) (31 yes, 2 partial, 0 no; gap list narrowed to darts and retopology), [ROADMAP.md](ROADMAP.md), [SPEC.md](SPEC.md) section 18, [CLI.md](CLI.md), [MCP.md](MCP.md), [CORE_LOOP.md](CORE_LOOP.md), [PERFORMANCE.md](PERFORMANCE.md), [DECISIONS.md](DECISIONS.md) D-62 to D-64, README, and [releases/v1.1.0.md](releases/v1.1.0.md).
- **Showcase:** `assets/showcase/v11-sewing-order.png` and `assets/showcase/v11-auto-fit.png`, generated with the release binaries on llvmpipe.
- **Core loop script:** `scripts/core-loop.sh` now sets sewing stages, simulates with `--sewing-ramp-steps`, runs `auto-fit`, and captures editor sewing-order and auto-fit states (9 steps, 8 screenshots).

### Changed

- Workspace and crate versions are `1.1.0`; `Cargo.lock` updated. Pattern schema remains `1`; result schema remains `1`; v0.1-v1.0 patterns and results still load (sewing relations without `stage` default to stage 0).
- Fit moved from `partial` to `yes` and sewing order from `no` to `yes` in [MATRIX.md](MATRIX.md) (29 yes, 3 partial, 1 no -> 31 yes, 2 partial, 0 no).
- `transform_pattern_ease` now moves pins, tacks, internal lines, and pleats with the pattern.

### Known limitations

- Sewing stages activate at computed step fractions; there is no exact per-relation frame control and a sewn stage is never released. Auto-fit uses uniform width ease about X = 0 and length scaling about the Y origin; it does not move single points, transfer darts, or show fit pressure maps.
- Windowed interaction (Stage −/+ buttons, Auto-fit button, live dragging) remains unverified in the cloud VM; verification used headless screenshots and Rust tests.
- Darts are straight internal lines (partial); retopology is quad pairing plus decimation/remesh, not a true quad remesher (partial). See [MATRIX.md](MATRIX.md) for the full gap list and caveats.

## [1.0.0] - 2026-12-18

Core-loop release: the written task matrix and gap list, validation with offending piece/segment highlighting, dirty-state prompt, mm rulers and snapping, pattern library with save-as, layer controls, fit readout, CLI/batch/MCP parity for the full edit loop, and an end-to-end core-loop test and script.

### Added

- **Task matrix and gap list:** [MATRIX.md](MATRIX.md) with 33 rows (29 yes, 3 partial, 1 no), UI/CLI/MCP paths, evidence, Marvelous Designer comparison notes, and a plain gap list with workarounds.
- **Validation (`muslin-core::validation`):** `ValidationIssue { message, piece_id, segment_id }` and `validation_issues(&Pattern)` collect every issue instead of stopping at the first. `Pattern::validate` delegates to the first issue. `Pattern::from_json_lenient` / `load_lenient` load a pattern with geometry issues so the editor can show them.
- **Pattern library (`muslin-core::library`):** flat user library (default `~/.muslin/patterns`, override with `MUSLIN_LIBRARY`), `list_library`, `save_to_library`, `load_from_library`, `remove_from_library`, slugified file names, `LibraryEntry` metadata.
- **Sewing removal (`muslin-core::edit::remove_sewing`).**
- **CLI:** `validate [--json]`; `remove-sewing`; `library list|save|open|remove [--dir] [--json] [--force]`. Batch gains `validate`, `library`, and every pattern edit command (`add_piece`, `rename_piece`, `remove_piece`, `set_point`, `add_point`, `remove_point`, `set_segment`, `add_seam`, `remove_seam`, `add_internal_line`, `remove_internal_line`, `add_sewing`, `remove_sewing`, `set_layer`, `add_tack`, `remove_tack`, `add_pleat`, `remove_pleat`). Batch `simulate` gains `height_cm`, `chest_cm`, `waist_cm`, `hip_cm`, `pose_blend`, `piece_fabrics`, `pressure_mode`, `solver`; batch `render3d` gains `no_avatar`/`no_floor` aliases.
- **MCP:** new tools `remove_sewing`, `validate_pattern`, `pattern_library` (actions `list`, `save`, `open`, `remove`), 25 tools total. `run_simulation` returns `avatar_measurements`, `pose_blend`, and `piece_fabrics` alongside `summary`.
- **Editor:** dirty tracking with an unsaved-changes prompt (Save / Discard changes / Cancel) on New, Open, and window close; validation banner with clickable issues, red piece outline, red segment highlight (ring and alert icon for zero-length segments); millimetre rulers on the top and left of the 2D canvas; snap toggle (5 mm grid, `N` key) for point drags, cubic handles, internal line drags, and tack/pleat handles; pattern library modal and Save As modal with "Save to library"; piece delete button and Delete key; piece rename; layer −/+ controls; segment Line/Cubic toggle; cubic c1/c2 handle dragging; internal line list with delete; remove sewing button; fit readout (fit score, fit ok, body penetration, silhouette coverage); FBX in the export modal; version pill from the crate version; new `--ui-demo` states `validation`, `library`, `save-as`, `dirty`.
- **Icons:** Lucide `library`, `magnet`, `triangle-alert`, `sparkles`.
- **Tests and script:** `crates/muslin-cli/tests/cli.rs::v10_core_loop_without_json_edits_works` (CLI, batch, and MCP stdio core loop), `crates/muslin-mcp/tests/protocol.rs::v10_validate_library_and_remove_sewing_tools_work`, core tests for validation and library, and `scripts/core-loop.sh` with recorded output in [CORE_LOOP.md](CORE_LOOP.md).
- **Docs:** [MATRIX.md](MATRIX.md), [CORE_LOOP.md](CORE_LOOP.md), updated README, SPEC section 17, CLI, MCP, ROADMAP, PERFORMANCE, DECISIONS D-58 to D-61, and [releases/v1.0.0.md](releases/v1.0.0.md).
- **Showcase:** `assets/showcase/v10-core-loop-2d.png`, `v10-validation.png`, `v10-library.png`.

### Changed

- Workspace and crate versions are `1.0.0`. Pattern schema remains `1`; result schema remains `1`; v0.1-v0.7 patterns and results still load.
- Opening a pattern with validation issues in the editor shows the issues instead of starting a failing simulation.
- `muslin-editor --help` lists the new `--ui-demo` states and `MUSLIN_LIBRARY`.

### Known limitations

- Windowed interaction (live dragging, keyboard shortcuts, modal clicks) remains unverified in the cloud VM; verification used headless screenshots and Rust tests.
- Darts are straight internal lines (partial); fit is measured but not auto-resized in the editor (partial); retopology is quad pairing plus decimation/remesh, not a true quad remesher (partial); sewing order is not implemented (no).
- ASCII FBX only; no image textures; no manual UV editor; no trim/hardware; no animation editor. See [MATRIX.md](MATRIX.md) for the full gap list.

## [0.7.0] - 2026-12-17

Retopology, UVs, and export release: seam-aware UV unwrap with distortion minimisation and a padded atlas, seam/boundary-preserving QEM decimation and optional uniform remesh with before/after quality reports, ASCII FBX 7.4 export/import, OBJ and mesh JSON import, per-fabric PBR materials with `KHR_materials_sheen` in glTF/GLB, a verified Blender 4.2.9 third-party load check, and CLI/batch/MCP parity.

### Added

- **Seam-aware UV unwrap (`muslin-core::uv`):** `UvMethod::{SeamAware, Shelf}` (default `SeamAware`). UV islands are connected components after cutting seam edges, piece boundaries, and mesh boundaries. Each island is flattened with an LSCM-style least-squares conformal map (Jacobi-preconditioned conjugate gradient, two pinned boundary vertices, pattern-space initialisation); the conformal result is used only when mean stretch and mean area error are no worse than the pattern projection, otherwise the island falls back to the pattern projection, with a final planar projection as the guaranteed fallback. Islands are rescaled to equal 3D area and packed deterministically into one square atlas with 90-degree rotation and 3% padding. `UvDistortionStats` reports mean/max stretch and area error and `texel_scale`. The legacy shelf atlas remains available via `--uv-mode shelf` / `UvMethod::Shelf`.
- **Export diagnostics:** `export_diagnostics` returns `uv_shelf` (before), `uv` (after), and `mesh` (processing report). CLI `--mesh-report PATH` writes it as JSON; MCP `export_mesh` returns it in `detail`.
- **Decimation and uniform remesh (`muslin-core::decimate`):** `MeshProcessOptions { decimate_triangles, remesh: None|Uniform, target_edge_mm }`. QEM edge collapse with plane quadrics, link-condition and normal-flip checks, linear UV interpolation, seam vertices fixed (seam edges preserved exactly), boundary vertices collapsible only along boundary edges. Uniform remesh splits edges longer than 1.35L and collapses edges shorter than 0.70L. `MeshProcessReport` records source/output triangle and vertex counts, before/after mesh stats (boundary/seam edges, mean edge length, surface area, mean UV stretch/area error), mean and p95 normal deviation, area ratio, and `seam_preserved`/`boundary_preserved` flags. The triangle target is a goal, not guaranteed under seam/boundary constraints.
- **FBX export and import (`muslin-core::fbx`):** ASCII FBX 7.4 writer and reader for the documented Muslin subset: `FBXHeaderExtension`, `GlobalSettings` (`UnitScaleFactor = 100`), one `Geometry` + `Model` per piece, normals (`ByPolygonVertex`, `Direct`), UVs (`ByPolygonVertex`, `IndexToDirect`), `LayerElementMaterial` (`AllSame`), Lambert `Material` blocks with `DiffuseColor`/`SpecularColor`, and `Connections`. Not supported: binary FBX, animation/takes, skinning, blend shapes, cameras, lights, textures, constraints, n-gons with holes, older FBX versions.
- **OBJ and mesh JSON import (`muslin-core::meshio`):** `MeshDocument` (`muslin-mesh` v1, metres, Y up) with positions, normals, UVs, triangles, groups, and PBR material factors. `import_obj_string` reads `v`, `vt`, `vn`, `f` (triangles and convex polygons), `g`/`o`, and `usemtl`; `.mtl` files are not parsed. `import_mesh_file` accepts `.obj`, ASCII `.fbx`, and mesh `.json`. CLI `import-mesh`, batch `import`, MCP `import_mesh` (tool count 21 -> 22).
- **glTF/GLB materials and per-piece primitives:** `GltfOptions` adds `include_materials` (default true), `uv_method`, and `process`. One primitive per piece with its own material: `fabric_<kind>` PBR factors (`baseColorFactor`, `metallicFactor = 0`, `roughnessFactor`, `doubleSided: true`) and `KHR_materials_sheen` (`sheenColorFactor`, `sheenRoughnessFactor`); `extensionsUsed` lists `KHR_materials_sheen`. Factors only, no embedded textures. `--no-materials` / `include_materials: false` writes one neutral material. glTF/GLB animation is omitted when processing changes topology.
- **OBJ export improvements:** OBJ now writes `vt`, `usemtl` fabric names, `v/vt/vn` faces, and a `# uv method:` header; retopo OBJ uses seam-aware UVs by default.
- **CLI/batch/MCP parity:** CLI `simulate` and `export` add `--fbx`, `--uv-mode seam-aware|shelf`, `--decimate N`, `--remesh none|uniform`, `--remesh-edge-mm L`, `--mesh-report PATH`; `export` adds `--no-materials`; new command `import-mesh`. Batch adds `fbx=`, `uv_mode=`, `decimate=`, `remesh=`, `remesh_edge_mm=`, `mesh_report=`, `materials=`, `format=fbx`, and `import`. MCP `export_mesh` adds `format: "fbx"`, `include_materials`, `uv_mode`, `decimate`, `remesh`, `remesh_edge_mm`, and returns `uv_shelf`/`uv`/`mesh` diagnostics; new tool `import_mesh` (22 tools total).
- **Third-party load check:** Blender 4.2.9 LTS (build `a10f621e649a`, headless) loaded the T-shirt GLB and OBJ with 648 vertices, 1,092 triangles, `UVMap`, materials `fabric_denim` and `fabric_knit_jersey`, and (for GLB) 7 shape keys and the `cloth_baked_muslin_cloth` action; sheen inputs were populated. Blender rejected the ASCII FBX with `ASCII FBX files are not supported`. Full report in [EXPORT.md](EXPORT.md).
- **Docs and showcase:** new [EXPORT.md](EXPORT.md) with format matrix, UV/decimation algorithms, measured stats, Blender check, and limits; SPEC section 16; updated README, CLI, MCP, ROADMAP, PERFORMANCE, DECISIONS (D-53..D-57), and [releases/v0.7.0.md](releases/v0.7.0.md). New showcase images in `assets/showcase/`: `v07-uv-checker.png`, `v07-wireframe-before-after.png`, `v07-blender-import.png`.
- **Tests:** core tests for UV seam-aware vs shelf stats, decimation/remesh reports, FBX/OBJ/JSON round-trips, and glTF materials; CLI test for v0.7 export/import options; MCP test for FBX/decimation/materials/UV modes/import round-trip.

### Changed

- Workspace and crate versions are 0.7.0; `Cargo.lock` updated; CLI/MCP versions are 0.7.0.
- Default UV layout for OBJ, retopo OBJ, FBX, glTF, and GLB is seam-aware; shelf remains selectable.
- glTF/GLB now write one primitive per piece and per-fabric materials by default; `GltfOptions` is no longer `Copy`.
- Pattern and result schemas remain version 1; older files still load.

### Known limitations

- glTF/GLB materials are factors only; no textures or image baking. OBJ has material names only (no `.mtl`); FBX has Lambert diffuse/specular factors only.
- ASCII FBX is not accepted by Blender 4.2.9; binary FBX, FBX animation/skinning/textures, and general FBX files are not supported.
- Seam-aware UVs lower mean distortion on the test scenes, but max stretch can be higher than shelf on one island; shelf remains available.
- Decimation respects seams exactly and keeps boundaries as boundaries, but boundary edge count can decrease and the requested triangle target is not guaranteed under seam/boundary constraints. Normal deviation is high at coarse targets.
- glTF/GLB animation is omitted for decimated/remeshed exports.
- Windowed editor interaction and hardware GPU performance remain unverified in this cloud VM; macOS binaries are unsigned and unnotarised.

## [0.6.0] - 2026-12-17

3D studio release: procedural fabric material previews, inspection overlays, camera presets with orthographic and fit-to-garment controls, studio lighting/background/floor presets, turntable frame rendering, measured performance, and CLI/MCP/editor parity.

### Added

- **Fabric material previews:** per-fabric PBR-ish presets in the 3D viewport and headless renderer for all eight fabrics, with generated WGSL patterns from pattern-space millimetres: plain weave (cotton poplin), denim twill, silk, knit rib, wool, leather grain, organza weave, and neoprene matte. Roughness, sheen, and specular differ per fabric. No image assets, normal-map files, or copied textures are used; the patterns are procedural and generated in the shader. CLI `--fabric`, editor `--fabric`, MCP `fabric`.
- **Inspection overlays:** selected piece highlight (shader tint plus outline), seam lines, pins, tacks, collision points, wireframe toggle, and a measurements readout. `SimulationResult` gains optional `seam_lines`, `pinned_particles`, and `tacks` (schema stays 1, defaulted/skipped when empty, indices validated); `ClothFrame` carries the same geometry. The 2D canvas draws pin markers and a measurements readout; the 3D viewport draws the readout with egui; headless renders use a built-in 5x7 bitmap font. CLI `--overlay LIST|all|none` and `--selected-piece N`, editor `--overlay`/`--selected-piece`, MCP `overlays`/`selected_piece`, and `--ui-demo studio-overlays`.
- **Camera controls:** `CameraPreset::{Front, Back, Side, ThreeQuarter}`, orthographic/perspective toggle, fit-to-garment from cloth bounds, and focus/reset. App toolbar and Studio inspector controls; CLI `--camera-preset`, `--ortho`, `--fit`; MCP `camera_preset`, `orthographic`, `fit_to_garment`.
- **Studio look and turntable:** `LightingPreset::{Studio, Dusk, Neutral}`, `BackgroundStyle::{Studio, Neutral, Clean}`, `FloorStyle::{Grid, Plain, None}`, and clean render output (clean background, plain/none floor, no overlays). Turntable rendering writes N frames around the garment as `PREFIX_000.png` ... (1..=240 frames) in CLI, editor, and MCP (`--turntable`, `--turntable-dir`, `--turntable-prefix`; `turntable_frames`, `turntable_dir`, `turntable_prefix`). App Studio inspector section and expanded 3D toolbar.
- **Editor headless flags:** `--camera-preset`, `--ortho`/`--perspective`, `--fit`, `--lighting`, `--background`, `--floor-style`, `--overlay`, `--selected-piece`, `--turntable`, `--turntable-dir`, `--turntable-prefix`, and `--ui-demo studio|studio-overlays`.
- **Batch parity:** `render3d` batch command accepts `camera_preset`, `ortho`, `fit`, `lighting`, `background`, `floor_style`, `fabric`, `overlay`, `selected_piece`, `turntable`, `turntable_dir`, and `turntable_prefix`.
- **Tests:** core test for overlay geometry and index validation; renderer tests for material presets, camera presets/ortho/fit, overlays, lighting/background/floor, and turntable; app test for studio settings mapping and camera controls; CLI test for studio render options and turntable; MCP test for `render_viewport` studio options and turntable flow.
- **Showcase and docs:** real release-binary images in `assets/showcase/` (`studio-material-*.png`, `studio-clean-render.png`, `studio-overlays.png`, `studio-turntable-000..003.png`, `studio-panel.png`); [docs/releases/v0.6.0.md](releases/v0.6.0.md); updated README, CLI, MCP, SPEC, ROADMAP, PERFORMANCE, DECISIONS (D-47..D-52), and examples README.

### Changed

- Workspace and crate versions are 0.6.0; `Cargo.lock` updated; version pill and CLI/MCP versions are 0.6.0.
- `RenderSettings` is now `Clone` instead of `Copy` (it carries per-piece fabric overrides, studio presets, and overlay state). `Camera` gains `orthographic`; `ClothFrame` gains overlay geometry.
- The 3D toolbar has six buttons (reset, fit, ortho, wireframe, avatar, floor); the inspector gains a Studio section with camera presets, orthographic toggle, lighting/background/floor selects, overlay checkboxes, and turntable controls.
- CLI `--fabric` accepts hyphenated names (`cotton-poplin`, `knit-jersey`) and the underscore aliases (`cotton_poplin`, `knit_jersey`); editor/MCP accept both forms.
- Pattern and result schemas remain version 1; older files still load.

### Known limitations

- Windowed pointer/modal interaction and live camera dragging were not manually tested on a display in the cloud VM; verification used headless screenshots with real UI state and Rust tests of the settings/camera mapping.
- Material patterns are procedural shader approximations, not scan-accurate textures or measured BRDFs; no HDRI/image-based lighting, no external texture assets, and glTF/GLB export still has no materials or textures.
- Camera presets are fixed bookmarks; user-saved camera bookmarks are not implemented. Fit uses the last simulation result's cloth bounds.
- Turntable output is a PNG frame sequence, not a video/GIF encoder.
- Overlays are render-only inspection aids and are not exported to OBJ/glTF; collision points are sampled from the final result.
- Performance numbers are wall times on one cloud VM with llvmpipe; no windowed FPS or hardware GPU claim is made.
- macOS binaries are unsigned and unnotarised.

## [0.5.0] - 2026-12-17

Solver hardening and editor depth release: live seam-length hints, custom measurements and pose blend, per-piece fabrics, drag-edited tacks and pleats, multi-format UI export, implicit pressure, an optional XPBD solver evaluated against PBD, and a deterministic regression scene pack.

### Added

- **Seam-length mismatch hints:** `muslin-core::sewing::seam_length_report(pattern, tolerance_percent)` returns each mapped pair's lengths and signed mismatch; the 2D editor draws live length/mismatch labels on the canvas (hidden when the canvas is narrower than 700 px), colours mismatched seams, lists pair lengths in the inspector, and warns on the sewing row when over 2%. `--ui-demo sewing|mismatch` renders the state headlessly; `mismatch` applies a real outline point edit via the edit API so the report shows a mismatch.
- **Custom avatar measurements:** `AvatarMeasurements { height_cm, chest_cm, waist_cm, hip_cm }` with `for_size` defaults and validation; geometry derives height/chest/waist/hip scales and waist/hip collision ellipsoids inside the wrap radius. CLI `--height-cm --chest-cm --waist-cm --hip-cm`, MCP `avatar_measurements`, simulator scene config, and editor fields with a "Use size preset" reset.
- **Pose blending:** `PoseBlend { from, to, t }` linearly blends arms, offset, and sitting state between any two of A-pose, T-pose, arms-down, sitting. CLI `--pose-blend FROM:TO:T`, MCP `pose_blend`, scene config, editor From/To/blend slider and readout.
- **Per-piece fabric overrides:** `piece_fabrics: BTreeMap<String, FabricKind>` applies density/mass, stretch/shear/bend stiffness, friction, and drag per piece; unknown piece ids fail validation. CLI repeatable `--piece-fabric PIECE=FABRIC`, MCP `piece_fabrics`, scene config, editor rows.
- **Multi-format editor export:** Export modal selects OBJ, retopo OBJ, glTF, GLB, frame sequences, or animation cache with a destination path, using the same core writers as CLI/MCP. Headless `--export-format obj|retopo|gltf|glb|obj-frames|animation-cache --export-out PATH`.
- **Drag editing in 2D:** tack handles (anchor, point target, line endpoints) and pleat handles (start/end) draw on the canvas and drag with the pointer, updating the pattern through the normal edit/history path. Headless `--ui-demo tack-drag|pleat-drag`.
- **Implicit pressure:** `PressureMode::{Direct, Implicit}`; implicit caps pressure-driven normal velocity change per substep with a CFL-style limit and stays stable on organza at 6000 Pa. Direct remains the default. CLI `--pressure-mode`, MCP `pressure_mode`, editor select, scene config.
- **Optional XPBD solver:** `SolverKind::{Pbd, Xpbd}` with per-constraint compliance and Lagrange multipliers reset each substep. Evaluated on the 8-scene pack twice; both deterministic and stable, XPBD about 10% slower overall and higher mean stretch on 6 of 8 scenes, so PBD stays default. CLI `--solver`, MCP `solver`, editor select, scene config.
- **Regression scene pack and runner:** `examples/regression/` with 8 `.scene.json` files (T-shirt cotton, layered wool T-pose, pleated skirt denim, high-wind silk, high-pressure organza implicit, stretchy knit custom pose, fast/tight silk, layered per-piece fabric). `muslin-core::regression` loads scenes (preset first then config overrides), runs each several times, computes an FNV-1a 64 hash over nanometre-quantised final positions and counts, checks stability bounds (finite, max abs coordinate <= 25 m, max speed <= 100 m/s, mean stretch < 0.5), and reports per-run timings. CLI `muslin regression --dir DIR --runs N [--json] [--out FILE]`; MCP `run_regression` (21 tools total).
- **Editor headless flags:** `--height-cm --chest-cm --waist-cm --hip-cm`, `--pose-blend`, repeatable `--piece-fabric`, `--pressure-mode`, `--solver`, `--export-format --export-out`, `--ui-demo sewing|mismatch|measurements|export-dialog|tack-drag|pleat-drag`. Screenshot rendering runs a warm-up egui pass so anchored modals and scroll-to-section requests settle in the captured frame.
- **Solver hardening fixes:** wind drag is now a backward-Euler velocity update `v_new = (v + wind_drag * wind_velocity) / (1 + wind_drag)`, fixing high-wind runaway on silk; self-collision grid coordinates are clamped and neighbour indices saturate, fixing overflow at extreme coordinates; body collision ellipsoid radii are restored to smaller ratios inside the wrap radius, fixing the T-shirt initial-inside-body explosion.
- **Examples and tests:** `examples/pleated-skirt.muslin` generated from the shipped spec; `examples/regression/` pack with README. Core tests for implicit pressure, per-piece fabric, XPBD finiteness, fast/tight wind silt tunnelling/body check, seam report, regression determinism; CLI/MCP integration tests for measurements, pose blend, per-piece fabric, pressure mode, solver, and regression; app tests for export format parsing, tack/pleat handle drag edits, settings-to-config mapping, and all six exports.
- **Showcase and docs:** real headless release-binary screenshots `assets/showcase/seam-mismatch-hints.png`, `avatar-measurements-panel.png`, `export-dialog.png`, `tack-drag.png`, `pleat-drag.png`; [docs/releases/v0.5.0.md](releases/v0.5.0.md); updated README, CLI, MCP, SPEC, ROADMAP, PERFORMANCE, DECISIONS (D-41..D-46), examples README.

### Changed

- Workspace and crate versions are 0.5.0; `Cargo.lock` updated; version pill and CLI/MCP versions are 0.5.0.
- `SimConfig` adds `avatar_measurements`, `pose_blend`, `piece_fabrics`, `pressure_mode`, `solver` (all defaulted); `SimulationSummary` reports `pressure_mode` and `solver`. Pattern and result schemas remain version 1 and older files still load.
- CLI simulate gains custom measurements, pose blend, per-piece fabric, pressure mode, and solver flags; editor inspector gains seam pair lengths, custom measurement/pose blend controls, per-piece fabric rows, pressure mode/solver selects, and the multi-format Export modal.
- Packaging scripts include `examples/pleated-skirt.muslin` and the regression scene pack; binary archives now ship the `examples/` folder contents.
- Headless screenshot capture runs two egui passes (texture updates merged from both) so modals and scroll-to-section state are present in the saved frame.
- PBD remains the default; no existing simulation defaults change.

### Known limitations

- Windowed pointer drag, modal clicks, and keyboard focus were not manually tested on a display in the cloud VM; verification used headless screenshots with real UI state and Rust tests of drag/edit logic.
- Implicit pressure is a CFL-capped velocity update, not a closed-volume gas model; direct pressure is unchanged and still destabilises high pressure on light fabric.
- XPBD is an evaluation option with one compliance mapping and is not recommended for general use.
- Regression stability bounds are local sanity thresholds, and hashes are deterministic on one machine/build, not across CPU architectures bit-for-bit.
- The fast/tight scene is a stress test, not continuous collision detection.
- Seam mismatch labels are hidden below 700 px canvas width to avoid overlap; full 2D mode shows them.
- Seam selection/editing still relies on seam line naming; wind in the app is azimuth-only; gust frequency is not in the UI; fabric presets remain tuned starting points; glTF has no materials/textures; macOS binaries are unsigned and unnotarised.


## [0.4.0] - 2026-12-17

Offline AI design workflow release: prompt, structured spec, or SVG/PNG sketch to validated pattern, sewing plan, avatar fit simulation with critique and retries, retopo/UV, and glTF/GLB/OBJ export in one flow. It is a deterministic, rule-based design assistant with no network, API keys, or neural model.

### Added

- `muslin-core::design`: deterministic prompt grammar with synonyms and assumptions for garment type (T-shirt, shirt, dress A-line/fitted, skirt straight/A-line/pleated, trousers, hoodie, jacket, coat), length, fit, sleeves, neckline, collar, pleats, fabric, and colour; field-by-field understanding; rejection of prompts without a garment; structured `GarmentSpec` sanitisation; parametric blocks for every family; `DesignDraft` review model.
- `muslin-core::sketch`: SVG path/shape parsing and PNG decoding (built-in inflate, threshold + Sobel fallback, boundary contour following), simplification, Catmull-Rom cubic Bezier fitting, closed outline, mirrored back piece with matching seam chains; `SketchOptions`, `SketchTrace`.
- `muslin-core::sewing`: label/side/length seam proposal with armhole-cap, side, shoulder, underarm, outseam and leg-tube matching, tolerance, `mismatches`, `unpaired`, open-edge reporting, reverse handling, and `apply_sewing_plan`.
- `muslin-core::fit`: fit critique with cloth strain (mean/max), body penetration count/share/depth, body gap mean/min, same-piece collision-pair proxy, silhouette coverage, stitch gap, ground contact, 0-100 fit score, `fit_ok`, and notes.
- `muslin-core::patch`: `repair_and_validate` validation and repair gate used by every draft and iteration.
- `muslin-core::pipeline`: `run_pipeline` baseline-plus-retries fit loop (default max 2, max 4), ease/length adjustments with reasons, best-iteration retention, full `FitReport`, optional frames; `DesignFlowOptions` defaults (110 steps, 30 mm, 2 substeps, 8 iterations, avatar).
- CLI commands `muslin design`, `muslin sketch`, `muslin sewing-proposal`, and `muslin design-to-mesh`; preview by default and explicit `--accept` / `--apply`; `--spec` structured input; `design-to-mesh --accept` writes `pattern.muslin`, `result.json`, `report.json`, `preview.svg`, `mesh.obj`, `mesh-retopo.obj`, `mesh.gltf`, `mesh.glb`, plus `animation.json` with `--frames`.
- MCP tools `design_from_prompt`, `design_from_spec`, `design_from_sketch`, `review_design`, `accept_design`, `propose_sewing`, `simulate_design` (20 tools total); draft state stays separate from the active pattern until accepted; edits after accept are iterated with `spec = null`.
- Editor Design assistant inspector panel: prompt and sketch path fields, Generate draft, draft badge, understanding fields, piece/seam/pleat summary, proposed seam pairs and mismatches, Accept and simulate, Edit first, Discard; version pill v0.4.0. Headless screenshot flags `--design-prompt` and `--design-sketch`.
- Examples `examples/sketch-dress.svg`, `examples/sketch-dress.png`, `examples/pleated-skirt.spec.json`; tested prompt and sketch flows.
- Real showcase images `assets/showcase/design-prompt-draft.png`, `design-prompt-render.png`, `design-sketch-draft.png`, `design-sketch-render.png`.
- Tests: prompt parsing for all garments and attributes, prompt rejection, validation/repair for every garment and bad specs, sketch tracing for SVG and PNG, sewing proposal/mismatches, full prompt and sketch pipeline determinism; CLI integration for design preview/accept/reject, sketch, sewing proposal, spec, full prompt/sketch/spec flows and overwrite protection; MCP flow for draft review/accept/simulate/exports, structured spec, sketch, and error cases.
- Docs: `docs/AI.md` (what it does and cannot do, data handling, offline path, grammar, spec enum values, sketch drawing guide, fit rules, tested examples); `docs/releases/v0.4.0.md`; updated README, ROADMAP (AI moved to v0.4.0, remaining sections renumbered), CLI, MCP, SPEC, PERFORMANCE, DECISIONS (D-34..D-40).

### Changed

- Workspace and crate versions are 0.4.0; `Cargo.lock` updated.
- `muslin-core::design::GarmentSpec::describe` avoids duplicate "pleated" wording for pleated garments (`8-pleat midi skirt ...`).
- `SimConfig` avatar wrap places `leg_left` / `leg_right` pieces around the leg capsules and anchors `skirt*` pieces at the waist.
- `build_candidate` in the pipeline preserves the draft's custom pattern name across iterations.
- `FitSimConfig` records body size/pose as stable ids (`m`, `a_pose`) instead of Debug names.
- App version pill and CLI/MCP server version are 0.4.0; binary archives also include the sketch and spec examples.
- Roadmap reorder: old v0.4.0 solver hardening/editor depth -> v0.5.0, old v0.5.0 3D studio -> v0.6.0, old v0.6.0 retopo/UV/export -> v0.7.0; explained in DECISIONS D-34.

### Known limitations

- The design assistant is a rule-based grammar and parametric block generator, not a neural model or LLM; unusual prose is rejected or falls back to defaults with ignored words listed.
- Generated garments are simple parametric blocks, not tailored production patterns (no darts, grading, lining, closures, or pockets).
- Sketch tracing is geometric only: one closed shape, plain background for PNG, no sleeves/seams/darts/multiple pieces interpreted; back piece is a mirror.
- Sewing matching relies on seam naming conventions and is greedy, not globally optimal.
- Fit critique/retry is a transparent heuristic over solver metrics; it only changes ease and length, and the score thresholds are not a tailoring standard. The tested pleated skirt ends at 74.3/100 because mean strain is 2.14% against a 2% target, while the sketch dress keeps its baseline at 80.75/100.
- Retopology is triangle pairing plus shelf UVs; glTF has no materials/textures; colour is recorded in the report, not painted on the mesh.
- Windowed editor interaction (including the new Design panel buttons) was not manually tested in the cloud VM; verification used headless screenshots and tests.
- macOS release binaries are unsigned and unnotarised; old solver-hardening items remain planned for v0.5.0.


## [0.3.0] - 2026-12-17

Solver-depth and export release: layered cloth physics, fabric presets, wind/pressure, tacks/pleats, avatar presets, real glTF/GLB/retopo/animation exports, editor physics controls, and a new layered showcase.

### Added

- Spatial-hash cloth self-collision with deterministic 27-cell lookup, FNV-1a hasher, 1-ring/seam/stitch/tack/joined-piece exclusions, layer-priority separation, and tangential cloth-to-cloth friction.
- Per-piece `layer` order (default 0); target separation `margin + thickness + layer_gap * min(|layer diff|, 8)`.
- Eight fabric presets (`cotton-poplin`, `denim`, `silk`, `knit-jersey`, `wool`, `leather`, `organza`, `neoprene`) with `docs/FABRIC.md` documenting every value and marking reference vs tuned-by-eye status.
- Shear constraints on bias edges from grainline orientation; crease/fold constraints from darts, guides, and pleats; internal lines and darts now drive the solver.
- Wind with 3D direction and sinusoidal gusts (`wind_speed_m_s`, `wind_direction`, `wind_gust_m_s`, `wind_gust_hz`, `wind_drag_coefficient`) and pressure (`pressure_pa`, `pressure_pieces`) with torso-axis orientation on the avatar.
- Tacks (point-to-point and point-to-line between pieces) and pleats (start/end line, width, depth) in the pattern schema, validation, editing API, solver, CLI, MCP, and editor.
- Avatar body size presets S/M/L with height and chest/waist/hip readout, and poses A-pose, T-pose, arms down, sitting; mannequin, collider, wrap, and renderer share the resolved spec.
- Simulation frames and `pattern_positions_mm` stored in results (`--frames`, MCP `frame_stride`).
- glTF 2.0 and GLB export with positions, normals, per-piece vertex colors, UVs, baked morph-target animation with STEP weights, and embedded/GLB buffers (dependency-free writer).
- Retopology pass: deterministic triangle pairing into quads plus leftover triangles, smooth normals, and a shelf-packed per-piece UV atlas; `--obj-retopo`.
- OBJ per frame (`--obj-frames DIR`) and documented JSON animation cache `muslin-animation-cache` v1 (`--animation-cache`).
- `layered` template: 8 pieces, layers 0..3 (shirt, pleated skirt, shortened jacket, collar), 12 sewing relations, 6 pleats, 4 tacks; `examples/layered.muslin`.
- CLI commands `remove-piece`, `remove-seam`, `remove-internal-line`, `set-layer`, `add-tack`, `remove-tack`, `add-pleat`, `remove-pleat`; `simulate` flags for all physics and export options; `export` supports every output format with `--no-animation`, `--no-uvs`, `--no-colors`.
- Batch supports `avatar`, all solver options, export output options, `render3d`, and `export ... format=obj|retopo|gltf|glb`.
- MCP now exposes 13 tools with new `export_mesh`; `run_simulation` accepts fabric, self-collision, layer gap, wind, pressure, body size/pose, and `frame_stride`; `edit_piece` supports `set_layer`, `remove_piece`, `add_tack`, `remove_tack`, `add_pleat`, `remove_pleat`; `create_pattern` accepts `layered`.
- Editor: layered template button, fabric/wind/gust/azimuth/pressure/layer-gap physics inspector, body size/pose presets with measurement readout, piece layer display/control, layers/tacks/pleats section with add and remove, Add tack and Add pleat modals; v0.3.0 version pill.
- Headless screenshot flags `--fabric`, `--wind-speed`, `--wind-gust`, `--wind-direction`, `--pressure`, `--pressure-pieces`, `--body-size`, `--body-pose`, `--no-self-collision`, `--layer-gap`, `--steps`.
- Showcase images regenerated with v0.3.0 plus new `layered-studio.png` and `layered-outfit.png`.
- Unit tests for fabric presets, self-collision/layers, pressure, wind/gust, tacks, pleats/darts/internal lines, avatar sizes/poses, frames, retopology, glTF/GLB, animation cache, OBJ frames, and edit operations; CLI/MCP integration tests for v0.3.0 workflows.
- Docs: `docs/FABRIC.md`, `docs/releases/v0.3.0.md`, updated SPEC, CLI, MCP, PERFORMANCE, DECISIONS (D-25..D-33), ROADMAP, README.

### Changed

- Workspace version is 0.3.0. Result schema remains `1` with defaulted new fields; pattern schema remains `1` with defaulted `layer`, `tacks`, and `pleats`.
- `render-3d` and `render_viewport` use the avatar size and pose stored in the saved result config.
- Layered template top layers now use the sleeveless T-shirt body block so they hang from the mannequin shoulders; the jacket is shortened toward the shoulder line.
- `muslin --help` mentions `muslin-editor` and its physics/screenshot options.
- v0.2.0 dev-profile performance numbers are kept for history; v0.3.0 measurements use the release profile and are not presented as a speedup.

### Known limitations

- Windowed app interaction still was not manually tested on a display in the cloud VM; UI verification used the headless screenshot path and tests.
- App exports only triangle OBJ; glTF/GLB/retopo/frames/cache are CLI/MCP only. App wind is azimuth-only, one fabric per simulation, pressure all-or-selected-piece, S/M/L and four poses only, tacks/pleats entered by coordinates.
- Fabric presets are tuned starting points; density and thickness are typical commercial reference values, not lab-measured.
- Pressure high values on very light/low-stretch fabric can destabilise the explicit step (documented).
- Retopology pairs triangles only; no decimation, smoothing, or seam-aware UV unwrap. glTF has no materials/textures and no Alembic export.
- Max stretch error is a local short-edge artifact on seams/caps; check the mean.
- macOS release binaries are not signed or notarised.

## [0.2.0] - 2026-12-17

First desktop release: native Rust + wgpu editor, avatar cloth simulation, T-shirt example, headless 3D rendering, and extended CLI/MCP tools.

### Added

- `muslin-editor` desktop app (`muslin-app` crate) built with `eframe`/`egui` 0.31.1 and wgpu 24: dark Meridian v1.1 studio UI, bundled Inter and JetBrains Mono fonts, and Lucide icons parsed from inline SVG (no glyph or emoji icons).
- 2D pattern view: draw and edit pieces, line and cubic Bezier outlines, seam lines, darts, grain lines, and internal guide lines; select and drag points, add/remove points, convert segments, zoom/pan, undo/redo, add rectangular pieces, and add sewing relations.
- 3D viewport (`muslin-render` crate): avatar mannequin, cloth mesh, PBR-ish fabric shading, studio floor and grid, orbit camera, and offscreen RGBA8 rendering with PNG readback.
- Worker-thread simulation in the app with progress frames, cancellation, and timeline playback (play/pause, frame step, scrub).
- Avatar mannequin and body collision in `muslin-core` (`avatar` module, `SimConfig::avatar`), torso wrap, arm placement, and 5 mm inflated collision body.
- Built-in `tshirt` template: four pieces (`front`, `back`, `sleeve_right`, `sleeve_left`) and ten sewing relations; the app opens with it and simulates it on the avatar automatically. Added `examples/tshirt.muslin`.
- Pattern editing API in `muslin-core::edit` and CLI commands `add-piece`, `rename-piece`, `set-point`, `add-point`, `remove-point`, `set-segment`, `add-seam`, `add-internal-line`, and `add-sewing`.
- CLI `new --template tshirt`, `simulate --avatar`, and `render-3d` (headless wgpu PNG with camera and avatar/floor toggles).
- MCP tools `edit_piece` and `render_viewport`; `create_pattern` accepts `tshirt`; `run_simulation` accepts `avatar`. The server now exposes 12 tools.
- Simulation frames for timeline playback (`simulate_with_frames`).
- Headless app screenshot path (`muslin-editor --screenshot ... --mode studio|3d|2d`) that runs the real UI through offscreen `egui_wgpu` rendering without a display server.
- Real showcase images in `assets/showcase/`: `editor-studio.png`, `editor-3d.png`, `editor-2d.png`, `tshirt-avatar.png`, `tshirt-side.png`.
- Tests for the new CLI commands, avatar simulation, `edit_piece`, `render_viewport`, and T-shirt workflow.
- Meridian v1.1 brand reconciliation in `docs/BRAND.md` and `crates/muslin-app/src/theme.rs`.
- CI installs Mesa lavapipe on Ubuntu and runs a headless 3D render and screenshot smoke test; release workflow builds and packages both `muslin` and `muslin-editor`.

### Changed

- Workspace version is 0.2.0; workspace members are `muslin-core`, `muslin-mcp`, `muslin-cli`, `muslin-render`, and `muslin-app`.
- `set_outline_point` now keeps a closed outline valid when its closing vertex is moved.
- SVG preview footer now reads `HEADLESS RENDER / v<version>` instead of `NO GUI IN v0.1.0`.
- Release archives now include `muslin`, `muslin-editor`, `README.md`, `LICENSE`, and `examples/tshirt.muslin`.
- README and docs updated for the desktop app, avatar, T-shirt, new CLI/MCP tools, and measured v0.2.0 performance.

### Known limitations

- The windowed app was verified through its headless screenshot path on software Vulkan (llvmpipe); live window interaction was not manually tested on a display in the cloud VM.
- No self-collision, layering, wind, pressure, calibrated fabric presets, body sizes/poses, tacks, or pleats.
- Internal lines, darts, and grain lines are editable and drawn but do not cut cloth or drive the solver.
- T-shirt max stretch error is 65.968% on short sleeve-cap edges (mean 0.938%); see `docs/DECISIONS.md` D-22.
- CLI lacks `remove-seam`, `remove-internal-line`, and piece deletion; batch lacks `avatar` and `render3d`.
- No retopology, UV unwrap, FBX/glTF, or AI workflow.
- macOS release binaries are not signed or notarised.

## [0.1.0] - 2026-12-17

First public release: a headless foundation. There is no GUI in this version.

### Added

- Cargo workspace with `muslin-core` (library), `muslin-mcp` (library), and `muslin-cli` (binary `muslin`), all version 0.1.0.
- Pattern data model: pieces, closed line/cubic Bezier outlines, seam lines made from contiguous outline segments, internal lines (guide, dart, grain line), sewing relations with `reverse_b`, pin groups (seam or nearest point), and strict validation.
- `.muslin` JSON schema version 1 in millimetres, pretty-printed with stable ordering and strict field checks.
- Built-in templates: `drape` (two 300 x 500 mm panels sewn along a centre seam, pinned along both top edges) and `panel` (one 300 x 400 mm panel pinned along its top edge).
- Cloth meshing: adaptive cubic flattening, boundary arc-length resampling, interior lattice points, constrained Delaunay triangulation via `spade` 2.15, stretch edge extraction, opposite-vertex bend pairs, zero-rest stitch pairs from sewing relations, area checks, and pin mapping.
- Deterministic position-based cloth solver: stretch, bend, stitch, gravity, drag, hard pins, ground plane collision, and tangential ground friction. No GPU or system libraries required.
- Simulation result JSON (schema version 1) with final positions, triangles, piece ranges, sewing reports, config, and deterministic metrics (ground contact, bounds, mean drop, stretch error, stitch gap, max speed, kinetic energy).
- Wavefront OBJ export with metres, Y up, area-weighted vertex normals, and one group per piece.
- Headless software SVG preview with orthographic projection, two-sided flat shading, floor grid, dark studio background, and labels. Clearly not a GUI screenshot or PBR renderer.
- `muslin` CLI: `new`, `open`, `simulate`, `export`, `render`, `batch`, and `mcp`, with helpful errors and nonzero exit codes on failure.
- Batch script runner with quoted tokens, comments, seven commands, and stop-on-first-error reporting.
- Built-in MCP server over newline-delimited JSON-RPC 2.0 on stdio. Supports protocol versions `2025-06-18`, `2025-03-26`, and `2024-11-05`; implements `initialize`, `ping`, `tools/list`, and `tools/call`.
- Ten MCP tools: `get_state`, `create_pattern`, `open_pattern`, `save_pattern`, `get_pattern`, `add_panel`, `add_sewing`, `run_simulation`, `export_obj`, `render_preview`. Editing after a simulation marks it stale; exports report staleness.
- Tests across the workspace: core pattern, geometry, meshing, solver, export, determinism; MCP protocol, tool flow, errors, stdio stream; CLI end-to-end pipeline, batch, deterministic result files, and a real MCP subprocess session.
- Documentation: README, [SPEC](SPEC.md), [CLI](CLI.md), [MCP](MCP.md), [ROADMAP](ROADMAP.md), [DECISIONS](DECISIONS.md), [BRAND](BRAND.md), [PERFORMANCE](PERFORMANCE.md), and [CONTRIBUTING](../CONTRIBUTING.md).
- Meridian fallback brand assets: cloth-on-rail mark, wordmark, and a 1280 x 640 social preview card in dark studio colors. No emoji or glyph icons.
- Examples: committed `.muslin` drape and panel files, a batch script, an MCP client config template, and a quickstart shell script.
- CI workflow: formatting and clippy on Ubuntu; tests and CLI smoke tests on Ubuntu, macOS, and Windows.
- Release workflow: builds native archives for Linux (`linux-x86_64`), macOS (runner architecture in the name), and Windows (`windows-x86_64`), attaches per-archive `.sha256` files, and attaches a combined `SHA256SUMS.txt`.
- Measured local performance log for the release build on the named build VM.

### Known limitations

- No GUI, 2D pattern editor, 3D viewport, avatar, or mannequin.
- No self-collision, body collision, layering, wind, pressure, shear constraint, or calibrated fabric presets.
- No seam-mapping UI, tacks, or pleats. Internal lines are data-only.
- OBJ only (no UVs or materials); SVG preview only (no PNG tool, no PBR).
- No FBX/glTF, retopology, UV unwrap, or AI workflow.
- Solver is PBD with distance constraints, not a validated engineering cloth model.
- Cross-platform determinism is tested behaviorally, not as bit-identical floating-point output across CPU architectures.

[Unreleased]: https://github.com/opencodepers/muslin/compare/v0.5.0...HEAD
[0.5.0]: https://github.com/opencodepers/muslin/releases/tag/v0.5.0
[0.4.0]: https://github.com/opencodepers/muslin/releases/tag/v0.4.0
[0.3.0]: https://github.com/opencodepers/muslin/releases/tag/v0.3.0
[0.2.0]: https://github.com/opencodepers/muslin/releases/tag/v0.2.0
[0.1.0]: https://github.com/opencodepers/muslin/releases/tag/v0.1.0
