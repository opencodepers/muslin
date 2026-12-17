# Muslin roadmap

Last updated: 2026-12-17, with v0.1.0.

Muslin is an MIT-licensed, native (Rust + wgpu) alternative to Marvelous Designer and CLO 3D. The first target is a solid 60% clone of Marvelous Designer's core loop: pattern -> sew -> drape -> inspect -> export. After that the aim is broad parity.

This file is the single source of truth for planned work. Tick a box only when the code, tests, and docs are in `main`. Version numbers are targets, not promises. Out-of-scope items are listed at the end so the boundary stays clear.

## v0.1.0: headless foundation (shipped)

Release: `v0.1.0`, 2026-12-17. See [CHANGELOG.md](CHANGELOG.md).

- [x] Cargo workspace with `muslin-core`, `muslin-mcp`, `muslin-cli`; MIT license; CI on Linux, macOS, Windows
- [x] Pattern data model: pieces, closed Bezier outlines (line/cubic), named seam lines as contiguous outline chains, internal guide/dart/grain lines, sew relations with `reverse_b`, pin groups
- [x] Strict validation and pretty JSON `.muslin` file format (`schema_version: 1`, millimetres)
- [x] Built-in templates: two-panel sewn drape, single pinned panel
- [x] Bezier flattening, outline resampling, interior lattice, constrained Delaunay triangulation (`spade`)
- [x] Stretch, bend (opposite-vertex), and zero-rest stitch constraints from sew relations
- [x] Deterministic PBD solver: gravity, drag, hard pins, ground collision, tangential ground friction
- [x] Wavefront OBJ export with groups and smooth normals; headless shaded SVG preview
- [x] CLI: `new`, `open`, `simulate`, `export`, `render`, `batch`, `mcp`; tested headless
- [x] Built-in MCP server over stdio with 10 tools, protocol tests, client config example
- [x] Docs: README, SPEC, CLI, MCP, ROADMAP, CHANGELOG, DECISIONS, BRAND, PERFORMANCE, CONTRIBUTING
- [x] CI: format, clippy, tests on three operating systems; release workflow with Linux/macOS/Windows archives and SHA-256 checksums
- [x] Performance numbers measured on a named machine; determinism checked over repeated runs
- [x] No fake screenshots: the README states clearly that v0.1.0 has no GUI

Exit criteria met: a fresh clone builds, tests pass, `muslin new` -> `simulate` -> `export`/`render` works headlessly, `muslin mcp` answers protocol requests and drives the same core, and `v0.1.0` has a published GitHub Release with real archives.

## v0.2: wgpu shell and 2D pattern editor

Goal: the first visible application, with Muslin's dark studio look (see [BRAND.md](BRAND.md)) and no fake features.

- [ ] New `muslin-app` binary crate with a `wgpu` surface, event loop, and a small GPU abstraction layer; core stays GPU-free
- [ ] Linux (X11/Wayland), macOS (Metal), Windows (DX12/Vulkan) window creation and graceful fallback/diagnostics
- [ ] Studio shell: top bar, left tool rail with Lucide icons, right inspector, bottom status bar; dark palette, restrained accent
- [ ] 2D pattern viewport: pan/zoom, grid in mm, rulers, cursor position, selection highlight
- [ ] Draw and edit pattern outlines: line tool, cubic Bezier pen, add/delete/move points, tangent handles
- [ ] Seam-line editor: create/edit/delete named seams from outline segment ranges
- [ ] Internal lines UI: guides, darts, grain lines (still data-only until the cut/sew milestone)
- [ ] Pattern piece creation: rectangle, polygon, duplicate, offset, mirror, delete; undo/redo
- [ ] Save/load `.muslin` from the app; dirty-state indicator; recent files
- [ ] Native menu/window commands and keyboard shortcuts; CLI remains a separate headless binary
- [ ] Screenshots in the README only from the real running app
- [ ] Tests: core model mutations and undo stack in `muslin-core`; headless UI state tests in `muslin-app`; CI still builds all platforms

Exit criteria: a user can draw and edit a multi-piece pattern with seam lines, save it, reopen it, and run the existing headless simulation from the CLI. No 3D yet.

## v0.3: sewing, avatar, and body collision

Goal: a full 2D authoring loop and the first steps toward garment wear.

- [ ] Sewing UI: pick seam A and seam B, toggle `reverse_b`, preview stitch pairs, reorder sew relations
- [ ] Tacks and pleats in the pattern model, file schema, mesher, and solver (schema version bump to 2 with migration)
- [ ] Darts and internal lines can split pieces or drive gathers
- [ ] Avatar mannequin generator from a small set of body measurements: height, bust, waist, hips, inseam, shoulders
- [ ] Avatar base meshes and sizing presets; gender-neutral base
- [ ] Pose presets (A-pose, T-pose, sitting) and basic joint rotation
- [ ] Avatar collision: capsule/primitive proxy first, then mesh/SDF collision tuned for PBD cloth
- [ ] Pattern placement on avatar; 3D pinned positioning
- [ ] `muslin-core` API for body measurements and collisions; JSON body descriptor in `.muslin` or a sidecar file
- [ ] Tests: collision penetration bounds, deterministic avatar presets, file round trips

Exit criteria: two sewn panels drape over a standing mannequin without passing through the body, with reproducible results.

## v0.4: cloth physics upgrade

Goal: cloth that folds, layers, and behaves more like fabric.

- [ ] Self-collision (spatial hash or BVH broad phase, triangle-triangle or vertex-face narrow phase) with thickness
- [ ] Layering: multiple cloth pieces collide with each other and with avatar
- [ ] Dihedral-angle bending or a stiffness-based bend model beyond opposite-vertex distance constraints
- [ ] Better stretch handling: anisotropic warp/weft stiffness, shear resistance, optional substep refinement
- [ ] Friction between cloth layers and cloth/avatar; calibrated static/kinetic approximation
- [ ] Fabric presets (silk, cotton muslin, denim, leather, knit, wool) with documented parameters and caveats
- [ ] Forces: wind field, pressure, pinned animations, gravity variants, damping controls
- [ ] Solver performance work with benchmarks on named hardware; no speed claims without measurements
- [ ] Deterministic parallel or SIMD paths only where they keep tests bit-reproducible on a target; otherwise documented
- [ ] Tests: collision stability, layering, fabric parameter regressions, golden results

Exit criteria: a sewn two-piece garment can be dropped over the avatar, collide with itself and the body, and use at least four documented fabric presets.

## v0.5: wgpu 3D viewport and playback

Goal: a usable visualization and review workflow.

- [ ] 3D viewport with orbit/pan/zoom camera, framing, orthographic toggle
- [ ] Cloth mesh rendering with normals, two-sided shading, and a studio PBR pipeline (metallic-roughness, simple image-based lighting)
- [ ] Fabric material previews tied to solver presets
- [ ] Lighting rig presets and environment background
- [ ] Timeline: step, scrub, play/pause, speed, reset, cache frames in memory/disk
- [ ] View modes: shaded, wireframe, seam lines, pinned points, avatar wireframe
- [ ] Screenshots/export frame from the viewport; real app previews in README
- [ ] Interaction while running: drag points with a tool, re-pin, pause and resume
- [ ] Tests: wgpu pipeline unit tests where possible, headless render smoke test, CPU/GPU compatibility checks in CI

Exit criteria: a garment can be simulated while visible in the viewport, scrubbed on a timeline, and captured with PBR materials.

## v0.6: retopology, UVs, and export/import

Goal: game- and production-ready outputs.

- [ ] Retopology tools: quad-friendly remesh of simulated cloth, reduction targets, seam preservation, symmetry option
- [ ] UV unwrap for retopologized cloth; packing and texel density controls
- [ ] Export: OBJ with UVs, FBX (binary), glTF 2.0 (`.glb`) with materials and skeleton where relevant
- [ ] Export animation: baked vertex cache or skinned animation for a simulation range
- [ ] Import: OBJ and glTF for avatars/props; pattern import from common 2D formats (SVG/DXF) where practical
- [ ] CLI and MCP export options for the new formats
- [ ] Tests: format validators, round-trip import/export, UV coverage checks

Exit criteria: a draped garment can be retopologized, UV-unwrapped, exported as glTF and FBX, and opened in at least one third-party DCC tool.

## v0.7+: AI workflow and parity push

Goal: sketch or text to a sewn, simulated garment, and close the gap to Marvelous Designer's core loop.

- [ ] Text-to-pattern model pipeline that emits `.muslin` pieces, seams, and sew relations with validation
- [ ] Sketch-to-pattern pipeline (image to 2D outlines and seams) with editable results
- [ ] AI-assisted fit and fix suggestions grounded in simulation metrics
- [ ] MCP tools for every editor operation: edit outline points, delete pieces, manage seam lines, pins, timeline, exports, and screenshots
- [ ] CLI batch parity for new features
- [ ] Preset garment library (T-shirt, skirt, trousers, dress block) built as tested `.muslin` templates
- [ ] Plugin or scripting hook for external automation
- [ ] Accessibility, localization, crash reporting opt-in, and signed installers
- [ ] Ongoing performance and accuracy work with published measurements

Exit criteria: a prompt or sketch can produce a valid pattern in the app, sew and drape it on an avatar, retopologize it, and export it; the core loop covers the large majority of Marvelous Designer's daily workflow.

## Cross-cutting work (every release)

- [ ] Keep `muslin-core` deterministic where outputs are compared; document any exception
- [ ] Keep the CLI and MCP tools at feature parity as features land
- [ ] Keep docs and ROADMAP updated in the same PR as behavior changes
- [ ] Keep CI green on Linux, macOS, and Windows
- [ ] Keep releases automated with archives and SHA-256 checksums
- [ ] Never claim unmeasured performance; name the machine for any number in docs

## Explicitly out of scope for now

These may be revisited later, but they are not commitments:

- Online accounts, cloud storage, collaboration, or a marketplace
- Mobile or web runtimes as primary targets
- Windows-only or macOS-only features behind paywalls
- Proprietary file formats or reverse-engineered importers
- Bundling third-party trademarked assets or claiming affiliation with Marvelous Designer / CLO 3D
- Fabric scanning, physical testing rigs, or certified garment fit standards

## How to help

Pick an unticked item that matters to you, open an issue to agree on scope, and send a focused pull request with tests and docs. Read [CONTRIBUTING.md](../CONTRIBUTING.md) first.
