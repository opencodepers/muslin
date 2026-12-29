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
| Avatar collision | Built-in sizes/poses and documented OBJ/glTF/GLB import | Animation playback and imported mesh drawing may be desktop-only |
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
