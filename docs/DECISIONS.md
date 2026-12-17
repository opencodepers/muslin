# Decisions log

Cudic was offline for this first piece and will not answer questions for months. Every choice below was made locally, kept as small as possible, and recorded so it can be revisited. If a later decision reverses one of these, add a new entry instead of rewriting history.

## D1. Headless v0.1.0; no GUI yet (2026-12-17)

**Context:** The product arc includes a wgpu GUI, avatar, PBR viewport, retopology, and AI workflow. The brief for this piece explicitly says not to start the GUI and to make the foundation real and testable in CI.

**Decision:** v0.1.0 ships a headless Rust workspace: `muslin-core`, `muslin-mcp`, and the `muslin` CLI. No `wgpu` dependency and no window system libraries yet.

**Consequences:** The foundation is easy to build and test on all three platforms. The first GUI version will need an application crate and renderer architecture on top of the current core. The README and docs say plainly that no GUI exists.

## D2. Workspace shape and crate boundaries

**Decision:** Three crates. `muslin-core` is a pure library with no CLI or MCP dependency. `muslin-mcp` depends only on `muslin-core`. `muslin-cli` depends on both and is the only binary. Tests live in each crate, with protocol tests in `muslin-mcp/tests` and end-to-end binary tests in `muslin-cli/tests`.

**Consequences:** Future GUI code can depend on `muslin-core` (and later shared crates) without dragging in the CLI or MCP server. The MCP server stays testable without spawning the binary, and the binary stays a thin wrapper.

## D3. Rust edition, version, and safety

**Decision:** Rust 2021 edition, workspace version 0.1.0, `unsafe_code = "forbid"` in every crate, release profile with thin LTO and one codegen unit, `strip = "symbols"` on release builds. Minimum tested toolchain is `rustc 1.100.1`.

**Consequences:** No unsafe code can creep into the core. Release binaries are small and fast. An MSRV lower than 1.100.1 is not claimed; CI uses stable Rust.

## D4. Pattern file format: pretty JSON with schema version

**Context:** A new application needs a transparent, diffable file format before a GUI exists. Binary or zip formats would slow review and debugging.

**Decision:** `.muslin` files are UTF-8 pretty-printed JSON with `schema_version: 1` and `units: "mm"`. Deserialization rejects unknown fields. Coordinates are 2D millimetres. Internal lines, sewing relations, and pins are part of the same file. JSON in the result file uses `serde_json`'s `float_roundtrip` feature so saved numbers keep their exact bits.

**Consequences:** Files are readable in git and easy for MCP agents to generate. Any schema change that adds required fields or changes defaults must bump `schema_version` and document migration. `float_roundtrip` is what makes "simulate then export from result" byte-identical to direct export.

## D5. Coordinate conventions

**Decision:** Pattern space: X right, Y up, millimetres. 3D space: X right, Y up, Z toward the viewer, metres; pattern `(x, y)` maps to `(x/1000, start_height, -y/1000)`. Ground plane at `ground_y_m = 0`. Counter-clockwise 2D outlines map to +Y-facing triangles.

**Consequences:** OBJ and future glTF/FBX exports share one right-handed Y-up convention. A future avatar is also Y-up, facing +Z or -Z as decided in its spec. `-y/1000` means pattern Y increases toward the back of the 3D scene, which keeps CCW faces pointing up.

## D6. Dependency choices

**Decision:** Keep dependencies to: `serde` + `serde_json` (files, MCP JSON), `spade` 2.15 (constrained Delaunay triangulation), `thiserror` (core errors), `clap` 4 (CLI parsing), `anyhow` (CLI error context). No async runtime, no HTTP stack, no logging framework, no GPU stack in v0.1.0.

**Consequences:** Builds are fast and portable. The MCP server is written directly on stdio JSON-RPC instead of pulling in an SDK. The CLI stays synchronous. Later crates can add dependencies when they are actually needed.

## D7. Templates as a first-run scaffold

**Context:** The CLI needs to create a pattern file without a GUI, and tests need a known-good pattern. Shipping a full garment block is out of scope.

**Decision:** Ship two parametric templates: `drape` (two 300 x 500 mm panels sewn at the centre with `reverse_b = true`, both top edges pinned) and `panel` (one 300 x 400 mm panel pinned at the top). The drape is the default for `new`.

**Consequences:** `muslin new` produces a pattern that meaningfully exercises sewing and draping. Templates are generated in code rather than stored as duplicated JSON. The drape's two panels are flat and coplanar at start; the seam causes them to fold on drop.

## D8. Seam direction and proportional sewing

**Decision:** A seam line is a contiguous chain of outline segments in outline order. Sewing pairs arc positions proportionally along the two seams. If `reverse_b` is true, B is sampled from its end. `intervals = max(2, round(min(len_a, len_b) / spacing_mm))` pairs are created, nearest boundary particles are matched, and duplicates are dropped.

**Consequences:** The drape's front right edge and back left edge need `reverse_b = true` to match bottom to bottom. Ease (unequal lengths) is handled by proportional matching without an explicit ease model. This is a v0.1 approximation; tack/pleat/ease control comes later.

## D9. Meshing strategy

**Decision:** Resample the outline at `spacing_mm`, add an interior lattice at spacing with a 0.4 spacing margin, triangulate with CDT (`spade`), keep centroid-inside triangles, and verify area and point usage. Constraints: unique edges for stretch, opposite vertices across interior edges for bend, seam samples for stitches. Reject more than 4,000,000 candidate lattice points per piece.

**Consequences:** Output is deterministic and works for concave outlines and holes (not yet exposed). The lattice margin avoids zero-area or sliver triangles near boundary edges. Non-uniform triangle angles mean stiffness is not isotropic; acceptable for v0.1. The guard prevents runaway memory on absurd coordinates.

## D10. Solver model: PBD, not XPBD or FEM

**Context:** v0.1 needs a real cloth kernel that is deterministic, testable, and fast in CI, with stretch, bend, gravity, and ground collision. No one available to tune a research solver.

**Decision:** Position-based dynamics with Gauss-Seidel distance constraints. Fixed constraint order: all stretch, all bend, all stitch, then ground clamp, per iteration, per substep. Velocity is reconstructed from position change; drag is applied during prediction; ground friction multiplies tangential velocity by `1 - friction` when touching the ground. Bend uses opposite-vertex distance constraints across shared triangle edges. Stretch and bend stiffness are simple per-projection factors. Stitch has rest length 0 and stiffness 1.

**Consequences:** Runs 180 steps of the 546-particle drape in about 125 ms on the measurement VM. The model has no shear energy term, no dihedral bending, no self-collision, and no body collision. Stretch error under load is visible (0.833% max in the demo) and is reported in every summary rather than hidden. Upgrade path: XPBD or substepped PBD, dihedral bend, self-collision, all in `muslin-core` behind tests.

## D11. Pins and ground collision

**Decision:** Pins are hard constraints: pinned particles have infinite mass and stay at their initial positions. `PinTarget::Seam` pins all boundary particles on that seam; `PinTarget::Point` pins the nearest particle to a given pattern point. Ground collision is a unilateral position clamp at `ground_y_m`; there is no ground mesh. Ground friction is a velocity multiplier applied only when the particle is within 1e-5 m of the ground.

**Consequences:** Pins are simple and stable for hanging drapes. No pin animation yet. Ground friction is not Coulomb friction; it is deterministic and documented. No collision with avatar or cloth layers in v0.1.0.

## D12. Determinism scope

**Decision:** Same input, same build target => byte-identical outputs. No RNG, no time inputs, no hash-map iteration in solver/mesher/export order, sorted constraint and triangle lists. Do not claim bit-identical results across architectures or toolchains because float `sqrt` and rounding may differ.

**Consequences:** Tests assert determinism at the result-file level on one platform. Cross-platform CI tests behavior and validation, not byte equality. Wall-clock timings live only in the CLI summary, not in `SimulationResult`.

## D13. Export formats for v0.1: OBJ and SVG

**Decision:** OBJ with positions, area-weighted smooth vertex normals, per-piece `g` groups, and no UVs or materials. SVG preview is an orthographic, flat-shaded, depth-sorted painter's-algorithm image generated in software from real solver output. It is labelled `SOFTWARE PREVIEW / NO GUI IN v0.1.0`.

**Consequences:** OBJ opens in any DCC or game engine. SVG needs no GPU and can be rendered in README or CI. The SVG is not a screenshot and is not PBR; FBX, glTF, UVs, and GPU rendering come with retopology in v0.6.

## D14. CLI contract

**Decision:** A single binary with subcommands `new`, `open`, `simulate`, `export`, `render`, `batch`, `mcp`. `new` refuses to overwrite unless `--force`. Errors go to stderr with exit 1; clap usage errors exit 2. `simulate` writes outputs in fixed order (result, OBJ, SVG, summary). Export and render can read a saved result and must reproduce direct outputs byte for byte. Batch takes a simple line/`key=value` language with quotes and comments.

**Consequences:** Fully scriptable and CI-testable. No config files or environment variables. A batch language was preferred over shell scripts for portability across Linux, macOS, and Windows.

## D15. MCP implementation and tool surface

**Context:** The brief requires a built-in MCP server over stdio with tools to read/edit patterns, simulate, render, export, and query state, plus docs, config example, and tests. The latest MCP spec version at build time is `2025-06-18`.

**Decision:** Implement MCP directly as newline-delimited JSON-RPC 2.0 over stdio (no SDK). Support protocol versions `2025-06-18`, `2025-03-26`, `2024-11-05`; negotiate the client's version if supported, otherwise answer with the latest. Ship 10 tools: `get_state`, `create_pattern`, `open_pattern`, `save_pattern`, `get_pattern`, `add_panel`, `add_sewing`, `run_simulation`, `export_obj`, `render_preview`. Input schemas use `additionalProperties: false`. Tool failures are `isError` results with readable text; protocol failures use JSON-RPC error codes. `--load` preloads a pattern. Editing after a simulation marks it stale rather than discarding it.

**Consequences:** No SDK version churn, easy to test line by line, and identical core behavior to the CLI. The tool surface is deliberately small; point-level pattern editing, pins, deletes, timeline, and GUI control should be added as written tools with tests when the GUI and model land. Writing the protocol by hand means keeping up with future MCP revisions is manual work.

## D16. Meridian design system unavailable

**Context:** The brief points to `/mnt/archil/buffy/work/meridian/DESIGN.md` on the build machine. That path is not available in this cloud VM. Cudic is offline.

**Decision:** Use the brief's fallback: a clean dark studio UI with a restrained warm accent (meridian gold `#D6A35C` on deep ink-blue neutrals), Inter and JetBrains Mono, Lucide icons for future UI, no emoji or glyph icons. Record the full fallback tokens and logo rationale in `docs/BRAND.md`.

**Consequences:** The brand assets and docs use this palette consistently. When the canonical `DESIGN.md` becomes available, reconcile tokens once and update `docs/BRAND.md` and assets. No font files are redistributed; SVG and HTML reference Inter with system fallbacks.

## D17. Brand assets produced as real files

**Decision:** Provide `muslin-mark.svg`, `muslin-wordmark.svg`, `social-preview.svg`, a rendered 1280x640 `social-preview.jpg` for GitHub, and `docs/assets/drape-preview.webp` rendered from the actual SVG preview output of the example drape. The JPG and WebP are optimized renders of the SVG/source output; source SVGs stay in the repo.

**Consequences:** README and the repo have real images without screenshots of a non-existent GUI. The SVG preview caption in the README states exactly what the image is. GitHub social preview upload is a manual repository setting and is listed as open work.

## D18. CI and release pipeline

**Decision:** `.github/workflows/ci.yml` runs formatting, clippy with `-D warnings`, and the full workspace test suite on Ubuntu, macOS, and Windows with stable Rust. `.github/workflows/release.yml` runs on published releases and manual dispatch with a `tag` input; it builds `muslin` in release mode on each OS, packages the binary with README and LICENSE (`tar.gz` for Unix, `zip` for Windows), writes a `.sha256` per archive and a combined `muslin-<tag>-SHA256SUMS.txt`, and uploads them to the GitHub Release with `--clobber`. Draft releases are not used.

**Consequences:** Publishing a release is the trigger; manual dispatch re-runs packaging for an existing tag. Archives cover Linux x86_64, macOS (runner architecture, `uname -m` in the name), and Windows x86_64. Linux and macOS packages are Unix permissions-preserving tarballs. Only the Unix packaging script was dry-run locally; the full workflow is verified on GitHub Actions.

## D19. Performance reporting policy

**Decision:** Report only numbers measured on a named machine with the command and workload stated. Keep the raw five-run data in `docs/PERFORMANCE.md`. Do not put timings into deterministic result files or tests. Do not claim cache/kernel tuning or benchmark superiority. Update numbers only with a fresh measurement on a named machine.

**Consequences:** README performance claims are bounded and reproducible. Numbers from this cloud VM are not desktop numbers and are labelled as such.

## D20. No fake screenshots and no overclaiming

**Decision:** Until the GUI exists, README says clearly that there is no GUI, no wgpu code in v0.1.0, and that the preview image is a headless software render of real solver output. The "what does not work" list is part of the README, not a footnote. Version badges and links assume the release tag exists; tag and release are created together with this work.

**Consequences:** The project may look less finished than a mockup-heavy README, but every shown artifact is real and reproducible from the repo. Marketing claims stay behind implemented, tested features.
