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
| Avatar collision | Built-in sizes/poses and documented OBJ/glTF/GLB import | Browser now has glTF clip playback, built-in Walk/Turn body motion and imported body mesh drawing (item 2); rig editing/export and advanced motion authoring remain desktop-only |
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
| Fit/avatar | 3D studio/import | Browser subset (sizes/poses, OBJ/glTF/GLB import, 3D body mesh drawing from the core mesh) | Headless fit/mesh where documented | Fit/import tools |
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
