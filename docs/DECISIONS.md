# Decisions

Cudic was offline for months during the making of v0.1.0 and could not answer questions. Decisions were made locally, kept small, and written down here so they can be reviewed or reversed later. Each entry gives the context, the decision, and what follows from it.

## D-01: Product scope for v0.1.0 is headless only

**Context.** Muslin's full arc includes a 2D pattern window, sewing UI, avatar mannequin, 3D viewport, cloth physics, retopology, AI generation, CLI, and MCP. The first piece asks for foundation code, a CLI, an MCP server, docs, CI, and a release, and explicitly says not to start the GUI.

**Decision.** v0.1.0 ships a Rust workspace with `muslin-core`, `muslin-mcp`, and `muslin-cli`. No `wgpu` dependency, windowing crate, or GUI exists yet. The README and docs say so plainly and do not include fake UI screenshots.

**Consequences.** The core, CLI, and MCP server can be built and tested without a GPU. v0.2 starts the wgpu shell and 2D editor. The SVG preview is clearly labelled as a headless preview.

## D-02: Workspace and binary names

**Context.** The repository is `opencodepers/muslin`. Cargo packages need unique names, and the installed command should be short.

**Decision.** Workspace with three crates: library `muslin-core`, library `muslin-mcp`, binary crate `muslin-cli` that builds the binary `muslin`. Shared version `0.1.0` and metadata live in the workspace `Cargo.toml`. Rust edition 2021; the build was tested with `rustc 1.100.1`. `Cargo.lock` is committed and CI and release builds use `--locked`.

**Consequences.** Future crates (for example `muslin-app` and `muslin-ai`) can join the workspace at the same version. No MSRV is promised yet; tests and docs state only the tested compiler.

## D-03: License and copyright

**Context.** The brief requires MIT and Cudic as the project owner.

**Decision.** MIT License, copyright 2026 Cudic (opencodepers). Contributions are accepted under the same license; see `CONTRIBUTING.md`. Dependencies are compatible with MIT: `spade` (MIT OR Apache-2.0), `serde`/`serde_json` (MIT OR Apache-2.0), `thiserror` (MIT OR Apache-2.0), `clap` (MIT OR Apache-2.0), `anyhow` (MIT OR Apache-2.0).

## D-04: Pattern file is JSON in millimetres

**Context.** We need a human-readable, reviewable, testable project file that can evolve. The product covers both pattern drafting and simulation; pattern drafting uses millimetres, simulation uses metres.

**Decision.** `.muslin` is pretty-printed UTF-8 JSON with `schema_version: 1` and `units: "mm"`. Coordinates are `[x, y]` in millimetres. Paths are explicit: a start point, ordered line/cubic segments with stable ids, and a `closed` flag; a closed path must end at its start point. Every struct rejects unknown fields. 3D space is metres, Y up, with pattern `(x, y)` mapped to `(x/1000, start_height, -y/1000)`.

**Consequences.** Files are verbose compared with a binary format but diff well and are easy for MCP tools and tests. Schema changes require a version bump and migration. Internal DCC units and Z-up conversion stay at the export boundary.

## D-05: Seam lines are ordered chains; reversal is explicit per sewing relation

**Context.** Two counter-clockwise pieces that touch along an edge traverse that edge in opposite directions. Pairing seam points start-to-start would twist the seam.

**Decision.** A seam line is a contiguous chain of outline segment ids in outline order. A sewing relation pairs seam A and seam B; `reverse_b: true` reverses seam B before pairing. Validation checks chain continuity, references, and uniqueness.

**Consequences.** The drape template's centre seam uses `reverse_b: true`. Future UI seam mapping can expose a flip toggle directly on this flag. Ease distribution and per-segment partial seams are not modelled yet.

## D-06: Templates are "drape" and "panel", not clothing blocks yet

**Context.** The product eventually needs real garment blocks (bodice, sleeve, skirt, trousers). For v0.1.0 we need small patterns that prove pattern data, sewing, pinning, meshing, and ground collision together.

**Decision.** Ship two templates. `panel` is one 300 x 400 mm rectangle pinned along its top edge. `drape` is two 300 x 500 mm rectangles sewn along their shared vertical edge and pinned along both top edges, forming a 600 x 500 mm hanging sheet whose centre seam stays visible.

An earlier draft of `drape` pinned only the sewn centre seam and let the halves hang freely. In the solver (which has no self-collision) both halves fell into the same space, piled on each other, and produced a preview that was hard to read. Pinning both top edges keeps the sewn sheet open and shows sewing, gravity, bending, and ground pooling without self-collision. This is a demo study, not a garment block.

**Consequences.** README text says "drape study", not "T-shirt". Real blocks arrive with the pattern UI and avatar.

## D-07: Meshing uses resampled boundaries, an interior lattice, and constrained Delaunay

**Context.** Cloth needs a triangle mesh whose boundary follows Bezier outlines and whose vertices include seam nodes for stitching. Writing and verifying a robust triangulator in-house would take longer than the rest of v0.1.0.

**Decision.** Flatten each outline segment, resample it evenly along arc length at the target spacing, add interior lattice points at spacing multiples that are inside and away from the boundary, and triangulate with the `spade` 2.15 constrained Delaunay implementation. Boundary edges are constraints; triangles are kept by centroid containment, oriented counter-clockwise, canonicalised, sorted, and checked against the polygon area. Stretch constraints are triangle edges; bend constraints connect opposite vertices across interior edges.

**Consequences.** Curved outlines and seams work for general simple polygons. `spade` is now the only geometry dependency. Delaunay triangles are not quad-aligned and are not suitable for final garment retopology; v0.6 replaces/augments this for output meshes.

## D-08: PBD distance constraints instead of XPBD, FEM, or a commercial solver

**Context.** The required v0.1.0 kernel needs stretch, bend, gravity, and ground collision that runs deterministically in CI and produces useful drapes.

**Decision.** Position-based dynamics with Gauss-Seidel distance constraints: stretch on triangle edges, bend between opposite vertices across shared edges, zero-rest stitch constraints, hard pins, gravity, linear drag, ground plane clamp, and a tangential velocity multiplier for friction. Defaults: 180 steps at 120 Hz, 2 substeps, 8 iterations, 25 mm spacing, 150 g/m² areal density, bend stiffness 0.15, friction 0.35, drag 0.8/s, start height 0.22 m.

**Consequences.** The solver is simple, fast in release builds, and deterministic. It is not calibrated against fabric tests. It has no self-collision, no body collision, no shear constraint separate from triangle edges, and no wind or pressure. Stretch error at default settings on the drape is 0.833% max and 0.100% mean. Fabric presets and a better solver are scheduled for v0.4, with regression scenes and measured comparisons.

## D-09: Enable `serde_json` `float_roundtrip`

**Context.** Saving a simulation result and reading it back initially changed one coordinate by one ULP (`0.15010206494940959` became `0.1501020649494096`). That broke exact equality between direct OBJ export and export from a saved result.

**Decision.** Turn on `serde_json`'s `float_roundtrip` feature in the workspace. Keep tests that check exact JSON round trips and byte-identical result files.

**Consequences.** JSON parsing is somewhat slower, which is irrelevant for these file sizes. Saved results, direct exports, and tests use the same exact floating-point values.

## D-10: CLI saves a result file, then exports and renders from it

**Context.** The CLI needs to create and open files, run simulations, export meshes, render previews, and run scripted batches. It should be easy to test and reuse from MCP.

**Decision.** `simulate` writes any combination of full result JSON, summary JSON, OBJ, and SVG. `export` and `render` read a saved result. `batch` has seven commands (`new`, `open`, `save`, `simulate`, `export`, `render`, `status`). `open` only validates and summarises; there is no GUI to launch. `mcp` is a subcommand.

**Consequences.** Simulation and export are decoupled and repeatable. The cost is one extra result file path in the workflow; `simulate --obj` and `--preview` cover single-command use. Batch syntax is documented in `docs/CLI.md`.

## D-11: MCP server is implemented directly, not with an SDK

**Context.** v0.1.0 needs a small local stdio server with tools and tests. Pulling in an MCP SDK or async runtime would add dependencies and surface area for a simple newline-delimited JSON-RPC protocol.

**Decision.** Implement MCP directly in `muslin-mcp` with synchronous `BufRead`/`Write`: `initialize`, `notifications/*` (ignored), `ping`, `tools/list`, and `tools/call`; no resources or prompts. Support protocol versions `2025-06-18`, `2025-03-26`, and `2024-11-05`, echo a supported requested version, otherwise return `2025-06-18`. Expose 10 tools: `get_state`, `create_pattern`, `open_pattern`, `save_pattern`, `get_pattern`, `add_panel`, `add_sewing`, `run_simulation`, `export_obj`, `render_preview`. Tool failures are returned as `isError: true` tool results; protocol mistakes use JSON-RPC error codes.

**Consequences.** Zero extra dependencies beyond core plus serde. The server is testable in memory and as a subprocess. If MCP adds streaming, resources, structured output requirements, or a newer protocol that needs substantial session features, revisit using the official SDK. `export_obj` and `render_preview` still work on a stale result but report staleness; the docs explain this.

## D-12: The preview is a deterministic software SVG renderer

**Context.** MCP needs a "render" tool and the README needs a real visual. v0.1.0 has no GPU renderer or GUI.

**Decision.** Implement an orthographic software preview in `muslin-core::export`: two-sided Lambert plus a small specular term, flat shaded triangles, painter's sorting, a dark studio background, floor grid, and labels. It writes SVG and is tested. README images come from real CLI output, with the drape preview committed as a 600 px wide WebP conversion of that SVG. No mock screenshots, and no claim that this is the future PBR viewport.

**Consequences.** Previews work in CI, on servers, and in Markdown. They are not photorealistic and use flat triangles. PNG/WebP copies in docs are conversions of the SVG with Inter; the CLI itself writes SVG only.

## D-13: Brand fallback because the Meridian design file was not reachable

**Context.** The brief names the Meridian design system at `/mnt/archil/buffy/work/meridian/DESIGN.md`. That path did not exist on the build machine. The brief says to use a clean dark studio UI with a restrained accent, Lucide icons, no emoji or glyph icons, and no generic slop.

**Decision.** Define the fallback in `docs/BRAND.md`: near-black studio palette, warm muslin and thread-gold accent, steel secondary, Inter and JetBrains Mono typography, 4 px grid, restrained radii, Lucide-only icon rule for future UI. Create a self-contained cloth-on-rail mark, wordmark, and social card. No emoji or glyph icons appear in docs or assets. The brand assets use SVG text with Inter fallbacks; no font files are redistributed.

**Consequences.** Cudic should diff these tokens against the real Meridian file before GUI work starts and update `docs/BRAND.md` and the SVG assets if they differ. The GitHub repository social preview setting must be set manually from `assets/brand/social-preview.svg` rendered at 1280 x 640 (or the compact `assets/brand/social-preview.jpg`); the available API tools do not set it.

## D-14: CI on three operating systems, release built from tags

**Context.** The brief requires CI that builds and tests, the repo to look finished, and GitHub Releases that attach real native archives with SHA-256 checksums, using a matrix.

**Decision.** `.github/workflows/ci.yml` runs formatting and clippy on Ubuntu and tests plus a CLI smoke test on Ubuntu, macOS, and Windows. `.github/workflows/release.yml` triggers on a published release (and manual dispatch with an existing tag), builds the release binary on Ubuntu, macOS, and Windows, packages `.tar.gz` for Linux, `.tar.gz` named with the runner architecture for macOS, and `.zip` for Windows, attaches per-archive `.sha256` files, then a final job builds and attaches `muslin-<tag>-SHA256SUMS.txt`. Packaging is in `scripts/package-unix.sh` and `scripts/package-windows.ps1`. Linux and macOS archives contain the binary, README, and LICENSE; Windows does the same.

**Consequences.** Native runners build native executables. macOS assets are named `muslin-<tag>-macos-<arch>.tar.gz` based on `uname -m` (currently `arm64` or `x86_64`); future releases may add a universal binary or code signing. Release assets are built from the tag commit; manual dispatch exists to reattach assets after a workflow fix without moving the tag.

## D-15: Performance claims are tied to one named machine

**Context.** The brief forbids unmeasured performance claims. Simulation speed depends heavily on hardware, compiler version, and build profile.

**Decision.** Report only what was measured, with machine details, date, command, build profile, and raw runs. The v0.1.0 numbers are in `docs/PERFORMANCE.md`: release build, five sequential runs of the example drape on the Freebuff cloud VM `w9cpnext4o` (2 vCPUs of an AMD Ryzen 7 3800X, 3.8 GiB RAM, Ubuntu 24.04.5, Rust 1.100.1): median solver time 125.3 ms, range 124.7–130.0 ms; median whole-command time 127.1 ms. No cross-machine comparison or acceleration claim is made.

**Consequences.** Future optimizations must add a new dated measurement on a named machine, including raw numbers and the command. The benchmark is a small demo, not a general performance claim.

## D-16: Desktop app stack is eframe/egui 0.31 on wgpu 24, with a separate renderer crate

**Context.** v0.2.0 needs a real native desktop app with a 2D pattern canvas, a 3D wgpu viewport, a worker-thread simulation, and timeline playback, while keeping `muslin-core` headless and the CLI/MCP usable without a display. The cloud build machine has no GPU and no display server.

**Decision.** Add two crates at workspace version 0.2.0: `muslin-render` (library) and `muslin-app` (binary `muslin-editor`). `muslin-render` owns the wgpu 24 device, offscreen `Rgba8Unorm` target, camera, avatar meshes, cloth mesh, PBR-ish shader, floor grid, readback, and PNG writing. `muslin-app` uses `eframe`/`egui` 0.31.1 with the `wgpu` feature (no default features, plus `x11` and `default_fonts`), renders the 3D viewport with `ViewportRenderer` into an RGBA texture, and uploads it to egui. The app runs the core solver in a `std::thread` worker with an `mpsc` channel and a cancel flag so the UI stays responsive. The app also has a `--screenshot` path that runs the real UI code through `egui_wgpu` offscreen rendering and writes a PNG without a display server.

**Consequences.** `muslin-core` still has no GPU or window dependency. The same renderer is used by the app viewport, CLI `render-3d`, and MCP `render_viewport`, so headless PNGs match the app's 3D view. `eframe` adds a large dependency tree and build time; the app binary is much larger than the CLI. `Backends::PRIMARY` is used because the OpenGL backend panicked on this VM. The windowed interaction path was not manually exercised on a display in the cloud VM; the headless screenshot path is the verified UI path.

## D-17: Meridian v1.1 reconciliation

**Context.** v0.1.0 used fallback brand tokens because the Meridian `DESIGN.md` was not reachable. The v0.2.0 brief supplies Meridian v1.1 and asks to reconcile `docs/BRAND.md` and the UI tokens against it.

**Decision.** Adopt Meridian v1.1 dark studio tokens in `crates/muslin-app/src/theme.rs`: `BG #0B0B0C`, `SURFACE #141415`, `SURFACE_2 #1C1C1E`, `SURFACE_3 #232326`, `LINE #26262A`, `LINE_STRONG #3A3A40`, `TEXT #F4F4F5`, `MUTED #A1A1A9`, `FAINT #76767E`, `BRAND #F4F4F5`, `ON_BRAND #0B0B0C`, and functional `SUCCESS #1E9E6A`, `WARNING #C98A1B`, `DANGER #D64545`, `INFO #4F7CFF`. Use the Meridian circle-with-horizontal-gap mark drawn in code, Inter and JetBrains Mono bundled in the app (SIL OFL), and Lucide icons only, parsed from inline SVG files in `crates/muslin-app/assets/icons/` and stroked with egui. Rewrite `docs/BRAND.md` around these tokens and rules. Keep the v0.1.0 cloth-on-rail files in `assets/brand/` as legacy assets and stop using them in the README hero.

**Consequences.** The app UI and docs match Meridian v1.1. The legacy `assets/brand/` files no longer match the app mark; replacing them is housekeeping, not a v0.2.0 blocker. Font files are redistributed inside the app crate under the SIL Open Font License; Lucide SVG paths are ISC-licensed.

## D-18: Avatar mannequin, wrap, and collision

**Context.** The 3D viewport needs a simple avatar and the T-shirt must drape on it with the existing PBD solver, which previously had only ground collision.

**Decision.** Add `muslin-core::avatar` with a neutral capsule/ellipsoid mannequin (head, neck, torso, arms, legs, feet). `SimConfig` gains `avatar: bool` (default false). When enabled, the solver wraps garment pieces around the torso ellipse (`torso_rx = 0.19 m`, `torso_rz = 0.13 m`, `y_top = 1.46 m`), moves the arms inward to shoulder `(±0.205, 1.39, 0)`, elbow `(±0.27, 1.11, 0)`, wrist `(±0.285, 0.86, 0)` with radii 0.045/0.038 m, and collides particles against `avatar::inflated_mannequin(0.005)` (5 mm inflation) so the body does not poke through cloth. Simulation captures timeline frames through `simulate_with_frames`.

**Consequences.** The avatar is one fixed neutral body; there are no sizes, poses, or measurement presets yet. Collision is particle-vs-primitive projection, not a full body mesh or self-collision. `avatar` defaults to false so v0.1.0 drape results and tests are unchanged.

## D-19: T-shirt template and default app example

**Context.** v0.2.0 requires at least one working example: a T-shirt built from pattern pieces, sewn, and draped on the avatar in the app.

**Decision.** Add `TemplateKind::Tshirt` with four pieces: `front` and `back` (480 x 652 mm, with neckline, shoulder, armhole, side, and hem segments) and `sleeve_right` / `sleeve_left` (480 x 190 mm). Ten sewing relations join side seams, shoulder seams, armholes, and sleeve underarm seams. Sleeve caps are wrapped as a loop matching the armhole: front cap covers `fx 0..0.5` from underarm to top, back cap covers `0.5..1` from top to underarm, blending linearly to the arm ring. Left armhole relations use `reverse_b = false`; right armhole relations use `reverse_b = true`. The app opens with this template and auto-runs the simulation in a worker thread on startup; `examples/tshirt.muslin` is generated from the same template.

**Consequences.** The T-shirt is a demo garment block, not a graded production pattern. The sleeve cap has short edges that produce a local stretch-error maximum (see D-22). The app's `uses_avatar` check enables avatar mode for patterns with sleeve pieces; the CLI/MCP require the explicit `--avatar` / `avatar: true` flag.

## D-20: Headless wgpu rendering and screenshots on software Vulkan

**Context.** The cloud VM has no GPU and no display server, but CI and scripts must produce real viewport renders and screenshots. Only software Vulkan (lavapipe) is available.

**Decision.** `muslin-render` creates a headless wgpu device with `Backends::PRIMARY`, renders to an offscreen `Rgba8Unorm` texture, reads pixels back, and writes PNG with the `png` crate. `muslin render-3d` and MCP `render_viewport` use it. The app's `--screenshot` path uses `egui_wgpu` offscreen rendering with the same renderer and writes the full UI. On this machine, lavapipe is provided by a local sysroot (`VK_ICD_FILENAMES` / `VK_DRIVER_FILES` pointing at `lvp_icd.json`); CI installs `mesa-vulkan-drivers` and `libvulkan1` on Ubuntu.

**Consequences.** Real PNG renders and app screenshots work in CI and on servers without a display. Rendering on llvmpipe is CPU-bound and slower than a GPU, but measured at a few hundred milliseconds for 1200 x 1500. If no Vulkan adapter is available, `render-3d` and `render_viewport` return a clear error; CLI/MCP tests accept that error only when it names the missing adapter, and otherwise assert the PNG. The app window itself still needs a display server and Vulkan-capable drivers.

## D-21: CLI and MCP extensions for v0.2.0

**Context.** The brief requires CLI/MCP coverage for creating/editing pieces, adding sewing relations, running the simulation, rendering the 3D viewport headlessly, and exporting OBJ, with docs and tests.

**Decision.** CLI adds `new --template tshirt`, `simulate --avatar`, `render-3d`, and file-editing commands `add-piece`, `rename-piece`, `set-point`, `add-point`, `remove-point`, `set-segment`, `add-seam`, `add-internal-line`, `add-sewing` (each supports `--output` to avoid overwriting). Negative numeric values use the `--flag=-value` form because clap treats a leading `-` as a flag. MCP adds `edit_piece` (actions: `rename`, `set_point`, `add_point`, `remove_point`, `set_segment_kind`, `add_seam`, `remove_seam`, `add_internal_line`, `remove_internal_line`), `render_viewport`, `create_pattern` template `tshirt`, and `run_simulation` argument `avatar`. The batch runner keeps its seven commands; `new` accepts `template=tshirt`, but batch has no `render3d` or `avatar` option yet. Fix `set_outline_point` so moving the closing vertex of a closed outline also updates `outline.start`, keeping the outline valid.

**Consequences.** CLI and MCP cover the new operations with integration tests. CLI lacks `remove-seam`, `remove-internal-line`, and piece deletion (MCP has the remove actions); batch lacks avatar and 3D render commands. These are documented gaps, not hidden.

## D-22: Stretch metric caveat for the T-shirt

**Context.** The T-shirt simulation reports a high maximum stretch error even though the garment drapes correctly.

**Decision.** Report the measured values without hiding them: at 240 steps, 25 mm spacing, 12 iterations, the T-shirt has 1410 particles, 2518 triangles, 115.0 g fabric, stitch gap max 0.650 mm / mean 0.031 mm, mean stretch error 0.938%, and max stretch error 65.968%. The maximum comes from short local sleeve-cap edges where the cap loop meets the armhole; it is a local artifact of the coarse mesh and seam mapping, not a global garment stretch. Tests assert mean stretch below 3%, max below 80%, stitch gap below 3 mm, and sleeves reaching the arms.

**Consequences.** Docs and UI show both mean and max stretch. Reducing the sleeve-cap maximum is future solver/meshing work (finer cap sampling or better seam correspondence), not something hidden by changing the metric.

## D-23: Release archives include both binaries

**Context.** v0.2.0 ships two binaries, `muslin` and `muslin-editor`, and users should get both from the release page.

**Decision.** Release workflow builds `-p muslin-cli -p muslin-app` in release mode on Linux, macOS, and Windows, verifies both `--version` outputs, and packages `muslin`, `muslin-editor`, `README.md`, `LICENSE`, and `examples/tshirt.muslin` into the same Linux/macOS `.tar.gz` and Windows `.zip` archives with per-archive `.sha256` and a combined `SHA256SUMS.txt`. Linux archives do not bundle system graphics libraries; users install Vulkan and X11/Wayland libraries from their distribution (CI uses `mesa-vulkan-drivers` and `libvulkan1` for headless rendering).

**Consequences.** Archives are larger because of the GUI binary. macOS builds are not signed or notarised yet. Windows builds use the default wgpu backends; no Windows-specific installer is produced.

## D-24: What was verified and what was not

**Context.** The cloud VM has no display server (Xvfb failed because `xkbcomp` was missing and `/tmp/.X11-unix` was not usable), so the windowed app could not be clicked through.

**Decision.** Verify the app through its real headless UI render path (`muslin-editor --screenshot`), which runs the same `MuslinApp::ui` code and `ViewportRenderer` through `egui_wgpu` offscreen on lavapipe. Generate all showcase screenshots and renders from that path and from `muslin render-3d`. State plainly in the README, docs, and release notes that live window interaction was not tested on a display in this environment. CI runs a headless render and screenshot smoke test on Ubuntu with lavapipe; macOS and Windows builds are produced by the release workflow.

**Consequences.** The UI layout, icons, fonts, 2D canvas, 3D viewport, and simulation worker are exercised, but mouse/keyboard interaction in a real window (orbit drag, timeline scrub, modal dialogs, file picker) still needs manual QA on a desktop. This is listed as an open item.

## D-25: Fabric presets are tuned starting points, not measured material data

**Context.** v0.3.0 asks for eight fabric presets with "measured-style" values: cotton poplin, denim, silk, knit jersey, wool, leather, organza, neoprene. No textile lab, swatch test rig, or fabric supplier data was available in the cloud VM, and the solver is PBD, not a calibrated constitutive model. Claiming measured properties would be dishonest.

**Decision.** Ship eight presets in `muslin-core::fabric` with plausible commercial reference density and thickness values and stiffness, friction, and drag tuned by eye against the repository scenes. Document every value in `docs/FABRIC.md` and mark each group as typical commercial reference (unmeasured) or tuned by eye. Unit tests assert ordering (silk lighter and more flexible than leather, organza lighter than silk, jersey lower stretch stiffness than silk, leather higher friction than silk) and that presets change simulation behavior.

**Consequences.** The presets behave distinctly and give sensible starting points, but they are not certified fabric data. Replacing them with measured swatches requires lab data and a calibration effort in a later release. No speed or accuracy claim is made beyond observed qualitative differences.

## D-26: Spatial-hash self-collision with layer-priority projection and tangential cloth friction

**Context.** Cloth must stop passing through itself and outer pieces must sit above inner pieces. A full continuous collision detection or tetrahedral body is too heavy for the PBD solver and this release window. Layers also need a clear order on the avatar.

**Decision.** Use a deterministic spatial hash with a 27-cell neighbourhood lookup, FNV-1a hasher, and cell size `margin + thickness + layer_gap * min(max_layer - min_layer, 8)`. Exclude 1-ring neighbours, 1-ring pairs around stitch pairs, stitch pairs, tack pairs, and pieces joined by sewing. Separate pairs to `margin + thickness + layer_gap * min(|layer_i - layer_j|, 8)`; equal layers split by inverse mass, and different layers move the higher layer 15% and lower layer 85% (outer stays on top). Record contact normals and apply tangential velocity damping by the fabric friction factor after the velocity update, because pure normal projection lets an outer layer slide down an inner layer under gravity. Avatar wrap offsets each layer outward by the same spacing unit.

**Consequences.** Self-collision is usable on large meshes and deterministic on this machine, and the layered outfit holds together. It is a particle-separation method, not continuous triangle-triangle collision: fast, thin cloth can still tunnel without enough substeps, and same-layer folds use symmetric separation. Cloth friction is a damping approximation, not a calibrated Coulomb model.

## D-27: Wind and pressure are explicit body forces with documented stability limits

**Context.** Wind (constant and gust with direction) and pressure (inflate/deflate) need to work headlessly and stay deterministic without new dependencies.

**Decision.** Use quadratic aerodynamic drag `0.5 * 1.225 * Cd * A * |v_rel| * v_rel / mass` with `Cd = 1.2` default, and a sinusoidal gust `gust * (0.5 - 0.5 cos(2π f t))` when `wind_gust_hz > 0`. Pressure applies `pressure_pa * particle_area / mass` along area-weighted vertex normals, oriented away from the torso axis in avatar layouts and +Y in flat layouts; negative pressure reverses the direction. Vertices are recomputed each substep while pressure is active, and pressure can target selected piece ids.

**Consequences.** At the showcased 25 Pa on cotton poplin the jacket inflates and stays stable. Large pressure on very light, low-stretch presets (for example 120 Pa on silk) can blow up with explicit integration and a small substep count; this is documented in SPEC/README rather than hidden. A pressure-volume constraint or implicit pressure solve is future work.

## D-28: Animation export uses web-friendly glTF/GLB morph targets and a documented JSON cache, not Alembic

**Context.** The requirement asks for glTF 2.0 and GLB with baked animation frames, OBJ per frame, and an animated point cache (Alembic `.abc` or a simple documented JSON/binary cache), choosing what is reliable headless and recording why.

**Decision.** Implement glTF 2.0 and GLB with a dependency-free writer using existing `serde_json` plus base64 for `.gltf` embedded buffers. The mesh is a triangle primitive with positions, normals, shelf UVs, per-piece `COLOR_0`, and one morph target per captured frame; animation is a STEP-interpolated weight sequence. Do not add Alembic: `.abc` requires HDF5/Ogawa libraries and packaging complexity on three OSes, and a simple JSON cache is deterministic, inspectable, and trivial to consume headlessly. Ship the `muslin-animation-cache` v1 JSON format (metres, Y up, triangles, pieces, fps, frames) and OBJ frame sequences. `export_mesh` and CLI `export` expose all formats. Animation is baked as morph targets because it needs no skeleton or skinning rig in the viewer and requires no additional dependencies.

**Consequences.** glTF/GLB output is portable and testable without a third-party validator here; files are larger than a skinned mesh because each frame stores a full delta target (the 7-frame layered showcase GLB is about 250 KB for 1644 vertices). There are no materials or textures in the glTF and no Alembic export. Frame capture requires `--frames N` (or `frame_stride` in MCP); static exports still work without frames.

## D-29: Retopology is deterministic triangle pairing plus a shelf UV atlas, with documented limits

**Context.** Simulated cloth is a triangle mesh from constrained Delaunay. The release asks for clean quads where possible and a UV layout from a simple, real algorithm, with limits documented.

**Decision.** `retopo.rs` pairs adjacent triangles across interior edges inside each piece using sorted edge keys and a deterministic greedy pass, producing consistently wound quads; unpaired triangles remain triangles. Vertex positions are untouched (no decimation, remeshing, or smoothing). Normals are recomputed area-weighted for the result. UVs are a per-piece axis-aligned shelf packing of the result's `pattern_positions_mm` into a square atlas, normalised to [0, 1]. Output is OBJ with `vt`, `vn`, quad faces, leftover triangle faces, and a header comment reporting coverage.

**Consequences.** On Muslin's structured grids most triangles pair into quads, giving clean DCC-friendly faces and a usable UV layout with one island per pattern piece. It is not a seam-aware unwrap, does not minimise distortion, cannot remove duplicate seam vertices across pieces, and does not reduce triangle count. UVs overlap nothing by construction but have large empty space from bounding-box packing.

## D-30: Layered template uses a body block for tops and normalised layers in the showcase

**Context.** The first layered draft used rectangular body wraps. In testing, outer rectangles slid down the torso or crossed through inner ones, and the showcase looked broken. Real garments hang from shoulders.

**Decision.** Build `shirt_front/back` and `jacket_front/back` from the existing sleeveless T-shirt body block (shoulders, armholes, neckline); shorten the jacket toward the shoulder line by 0.78 so the shirt shows as an inner layer. Keep the skirt and collar as rectangles wrapped around the torso ellipse; pleats on the skirt become radial flutes during the avatar wrap. Add cloth-to-cloth friction and layer radial offsets so the jacket rests on the shirt. The template has 12 sewing relations, 4 tacks, 6 pleats, and layers 0/1/2/3. The showcase uses cotton poplin, 4 m/s wind with a 2 m/s gust, 25 Pa pressure on the jacket pieces, 90 steps, 35 mm spacing, 2 substeps, and 8 iterations, rendered at 1200 x 1500.

**Consequences.** The outfit hangs on the mannequin, layers sit cleanly, the skirt reaches the knee, and the jacket inflates in wind. The collar reads as a band around the neck and the garment is still blocky compared with a tailored garment; the layered template is a physics demo, not a production sewing block. Tacks pin the skirt and collar to the shirt.

## D-31: Avatar S/M/L presets and four poses are demo scale presets, not graded tailoring blocks

**Context.** v0.3.0 needs body size presets with height and measurement readout, plus A-pose, T-pose, arms down, and sitting poses that cloth drapes on.

**Decision.** `AvatarSpec::resolve(size, pose)` uses scale factors 0.94/1.00/1.06 with readouts S 167 cm (88/72/94 cm chest/waist/hip), M 178 cm (98/82/100), L 189 cm (108/92/108). Poses change shoulder/elbow/wrist joint positions for T-pose and arms-down; sitting lowers the torso and arms by 0.30 m and moves knees/thighs forward with feet at 0.40 m. The same resolved spec drives the mannequin primitives, inflated collider, torso wrap, and sleeve wrap. The app shows the readout in the avatar section; CLI/MCP accept `body-size` and `body-pose`.

**Consequences.** Garments visibly drape differently across sizes and poses, and sitting works with the existing primitive collider. The measurements are plausible labels, not anthropometric standards; there are no custom measurements, pose blending, or garment resizing to fit a size.

## D-32: App exposes the new physics with focused controls and states its export limits honestly

**Context.** The editor must expose fabrics, wind, pressure, layers, tacks, pleats, and body poses while keeping the Meridian look and smooth playback, but the release window is limited and the cloud VM has no display server.

**Decision.** Add a compact Physics inspector (fabric dropdown with preset values, wind speed, gust speed, azimuth wind direction, pressure, pressure-on-selected-piece toggle, layer gap), a Layers/tacks/pleats section with layer number control and add/remove actions via modal forms, avatar size and pose selects with measurement readout, and a layered template button. Keep the existing Export modal limited to triangle OBJ. Expose the same settings as headless screenshot flags (`--fabric`, `--wind-speed`, `--wind-gust`, `--wind-direction`, `--pressure`, `--pressure-pieces`, `--body-size`, `--body-pose`, `--no-self-collision`, `--layer-gap`, `--steps`). Document in the README exactly what the UI cannot do (glTF/GLB/retopo/frame/cache export, vector wind, gust frequency, per-piece fabric, arbitrary pressure piece lists, custom measurements, drag editing of tacks/pleats). Verify the UI only through the headless screenshot path and regressions in Rust tests; do not claim live window testing.

**Consequences.** Users can drive the new physics in the app and render showcase settings headlessly. Export parity in the UI and richer editing controls remain open. The headless screenshot simulation is synchronous and defaults to the app config (240 steps with an avatar, 180 otherwise) unless `--steps` is passed.

## D-33: v0.3.0 release assets include platform archives, a source archive, per-file checksums, and combined checksums

**Context.** The release must ship Linux x86_64, macOS arm64, and Windows x86_64 archives plus source and `.sha256` files, with notes listing assets with sizes and hashes. The v0.2.0 release workflow already attaches per-archive `.sha256` files and a combined `muslin-<tag>-SHA256SUMS.txt`.

**Decision.** Build and upload platform archives and their `.sha256` files through the existing release workflow. Also attach a source tarball (`muslin-v0.3.0-source.tar.gz`) generated from the tagged tree and its `.sha256` file, plus the combined checksum file. Release notes in `docs/releases/v0.3.0.md` and on GitHub list every asset with size and SHA-256. After publishing, download each asset and verify its hash.

**Consequences.** The release has three platform archives, one explicit source archive (in addition to GitHub's auto-generated source links), per-file checksum files, and a combined checksum list. macOS binaries are still unsigned and not notarised.

## D-34: v0.4.0 pulls the AI workflow forward and renumbers the roadmap

**Context.** Cudic's v0.4.0 brief asks to pull the AI workflow forward from its planned slot as the headline feature, while the old v0.4.0 solver-hardening and editor-depth items were not requested for this release. The roadmap had AI under v0.7.0 and solver/editor depth under v0.4.0.

**Decision.** Make v0.4.0 the AI design workflow release. Move the AI section from v0.7.0 to v0.4.0 and tick every item that shipped. Renumber the remaining unshipped sections in order: old v0.4.0 solver hardening and editor depth becomes v0.5.0, old v0.5.0 3D studio becomes v0.6.0, and old v0.6.0 retopology, UVs, and export becomes v0.7.0. v1.0.0 and later sections keep their numbers. Record the reorder here, mark the old section as moved in ROADMAP.md, and leave every old v0.4 solver-hardening checkbox unchecked so the work is still visible.

**Consequences.** Version numbers are release slots, not promises; v0.5.0 is now the next planned slot. No solver-hardening or editor-depth work was dropped from the roadmap, only renumbered. Historical v0.3.0 docs and decisions are unchanged.

## D-35: The design assistant is an offline rule-based grammar plus parametric blocks, not a neural model

**Context.** The brief requires an AI design feature that works offline with no API keys and no network, and explicitly permits a deterministic rule-based generator as long as it is described honestly. Cudic is offline and cloud VMs cannot depend on external model services.

**Decision.** Implement a deterministic prompt parser and parametric block generator in `muslin-core::design`. The parser normalises text, matches garment nouns and synonym phrases for garment type, length, fit, sleeves, neckline, collar, pleats, fabric, and colour, records each field's value and source (`prompt`, `inferred`, `spec`), lists assumptions and unrecognised words, and rejects prompts that do not name a supported garment. Garment families are T-shirt, shirt, dress (A-line/fitted), skirt (straight/A-line/pleated), trousers, hoodie, jacket, and coat. A `GarmentSpec` can bypass the grammar through CLI `--spec` and MCP `design_from_spec`; it rejects unknown fields and sanitises values (clamps pleats, ease 0..=420 mm, length scale 0.75..=1.35; clears irrelevant fields for skirts/trousers). Call it a design assistant or generator in all UI and docs; never claim a neural network, LLM, or image model. No model files, API keys, network calls, or new dependencies are added.

**Consequences.** Results are deterministic and free to run, but the grammar only understands supported garment nouns and listed modifiers; everything else is ignored and filled with defaults. The generated blocks are simple parametric garment studies, not tailored production patterns (no darts, grading, lining, closures, or pockets). The manual path remains fully available.

## D-36: Every draft passes validation and repair before it is shown

**Context.** The brief says every output must pass core schema validation, reject or repair bad pieces, and never emit invalid patterns, and no AI feature may bypass validation.

**Decision.** Add `muslin-core::patch::repair_and_validate`. Generated drafts, sketch drafts, accepted patterns, and every iteration candidate run through core validation. When validation fails on a single piece or on sewing/pin/tack/pleat references, the repair drops the offending item and records a human-readable reason in `validation.repairs` and `repairs`; the remaining pattern is validated again before it is returned. If the result is still invalid, the command or tool returns an error and writes nothing. Sanitisation repairs spec values before generation and also records them. Patterns use the existing schema version 1 with no new required fields.

**Consequences.** The caller always receives a valid pattern plus a repair list; silent corruption is not possible through the design path. A repair can leave a simpler garment than requested (for example a dropped piece), and the report says so. Structured CLI output and MCP responses expose the validation report and repairs.

## D-37: Sketch tracing is geometric contour fitting with a mirrored back proposal and explicit limits

**Context.** The brief requires SVG/PNG sketch input: trace contours with edge detection and contour following for raster, read paths for SVG, simplify, fit cubic Beziers, close the outline, propose a mirrored or offset back piece, output a draft, and include a documented sample sketch.

**Decision.** Implement `muslin-core::sketch` with no new crates. SVG reads `path` (M/L/H/V/C/S/Q/T/Z, absolute and relative), `polygon`, `polyline`, `rect`, `circle`, and `ellipse`, ignores one full-canvas background rectangle, and chooses the largest closed loop. PNG uses a built-in PNG decoder (zlib inflate, filters, Adam7 not needed for samples but standard non-interlaced decoding supported as implemented), tonal thresholding with a Sobel-gradient fallback, boundary-edge contour following, closed-loop area selection, Ramer-Douglas-Peucker simplification, and Catmull-Rom cubic Bezier fitting; if the fitted outline self-intersects, fall back to a coarser simplification, then straight line segments. Scale the longest side to 560 mm by default (`--target-mm`, 100..=1500). Propose a mirrored back piece by default, rotated at its lowest-left vertex so seam chain lengths match, with auto-generated bottom/side_right/top/side_left seam chains and sewing between matching sides; `--no-back` disables it. Document how to draw a sketch that traces well in `docs/AI.md` and ship `examples/sketch-dress.svg` and `examples/sketch-dress.png` used by tests.

**Consequences.** Sketches trace deterministically and produce editable curved pattern pieces, but tracing is purely geometric: it does not interpret sleeves, seams, darts, pockets, or multiple pieces in one image, and PNG inputs need a plain background and a single dark silhouette. The auto back piece is a mirror, not a drafted back block. Interlaced/APNG PNG variants beyond the built-in decoder's supported subset fail with a clear error.

## D-38: Sewing proposal is a label/side/length heuristic with an explicit mismatch report

**Context.** The brief requires automatic seam proposals by matching boundary lengths, labels, and directions, with a length-mismatch report, and an explicit accept/preview step before simulating.

**Decision.** Implement `muslin-core::sewing::propose_sewing`. Each seam line is classified from its id and name into side, shoulder, armhole, sleeve cap, underarm, outseam, inseam, generic side, open edge, or other, with left/right and front/back tokens. Physical side is flipped for back pieces because their outlines are not mirrored on the pattern sheet. Pairs are matched greedily by compatible category and physical side and then by closest boundary length within a tolerance (default 15%); armhole pairs with cap and outseam pairs close leg tubes. Matched pairs are added with the correct `reverse_b`; pairs outside tolerance are listed in `mismatches`; unmatched sewable seams are listed in `unpaired`; open edges (hem, waist, neckline, top, bottom, collar) are reported separately. Drafts are review objects: CLI prints a preview and writes nothing without `--accept`/`--apply`; the app shows a draft panel with Accept and simulate, Edit first, and Discard; MCP keeps the draft separate from the active pattern until `accept_design`, and `propose_sewing` does not modify the pattern unless `apply: true`.

**Consequences.** Generated garments and the shipped samples pair cleanly, but arbitrary seam names outside the conventions are reported as unpaired rather than guessed, and matching is greedy rather than globally optimal or seam-aware for ease distribution. There is no partial-seam or multi-piece chain matching.

## D-39: Fit critique and retry is a transparent heuristic over solver metrics, not a tailoring standard

**Context.** The brief requires measuring cloth strain, body penetration or gap, collisions, and silhouette coverage, then adjusting ease, size, or length and re-running once or twice automatically, keeping the best and recording every iteration. There is no fitting-standard dataset or wearer trial available.

**Decision.** Implement `muslin-core::fit::critique` and `muslin-core::pipeline::run_pipeline`. Metrics are computed from the deterministic simulation result: mean/max relative stretch error, cloth particles inside the avatar with share and deepest penetration, mean/min distance to the body surface, a same-piece close-but-far-in-pattern particle-pair proxy for fold interpenetration, ground contact, silhouette coverage of the avatar by the garment bounding box, and stitch gap. The 0..100 fit score starts at 100 and subtracts bounded penalties for mean strain, max strain, penetration share, penetration depth, missing coverage, stitch gap, and collision pairs; `fit_ok` uses fixed thresholds (penetration allowance, mean strain <= 2%, coverage >= 80%, max stitch gap <= 8 mm). Adjustments change only ease (clamped 0..=420 mm) and length scale (clamped 0.75..=1.35) by small documented rules; the default maximum retries is 2 (CLI accepts 0..=4), each later run must beat the best score by more than 0.001, ties keep the earlier run, and the loop stops early when a selected run passes all checks. Every iteration is recorded in `fit_report.iterations` with metrics, adjustment, reason, run time, and selection; the best pattern and deterministic end-state simulation are kept. Default simulation settings for the loop are steps 110, spacing 30 mm, substeps 2, iterations 8, avatar on, with the garment's fabric preset.

**Consequences.** The loop is deterministic, inspectable, and sometimes changes the garment only slightly (for example the tested pleated skirt improves from 74.25 to 74.32 while mean strain stays just above 2%; the sketch dress keeps its baseline at 80.75). The score is a heuristic, not validated against real fit; the loop does not alter pattern shape, grading, or body size, and the collision metric is a particle-pair proxy rather than continuous collision detection. No speedup or quality guarantee is claimed beyond the recorded examples.

## D-40: v0.4.0 release assets include the new design examples and verified checksums

**Context.** v0.4.0 ships new CLI/MCP/app features and needs the same release discipline as v0.3.0: Linux x86_64, macOS arm64, Windows x86_64, source archive, per-file `.sha256`, combined checksums, notes with sizes and hashes, and post-publish verification.

**Decision.** Reuse the release workflow and packaging scripts, adding `examples/sketch-dress.svg`, `examples/sketch-dress.png`, and `examples/pleated-skirt.spec.json` to binary archives alongside the existing patterns and README/LICENSE. Generate `muslin-v0.4.0-source.tar.gz` from tag `v0.4.0` plus its `.sha256` and `muslin-v0.4.0-SHA256SUMS.txt`. Write notes in `docs/releases/v0.4.0.md` and on GitHub listing every asset with size and SHA-256, download every asset from the published release, and verify hashes and archive contents. State macOS runner queueing plainly if it happens.

**Consequences.** Release archives contain the sample sketch and spec; source archive contains all docs and tests from the tag. macOS binaries remain unsigned and unnotarised.

## D-41: Implicit pressure is a velocity-limited CFL cap, not a gas law

**Context.** v0.3.0 noted that high pressure on light, low-stretch fabric can destabilise the explicit pressure step. v0.5.0 asks for pressure-volume or implicit pressure integration so high pressure on light fabric does not destabilise, while keeping the existing pressure mode working. A full closed-volume gas model needs a per-piece enclosed volume, an opening/leak model, and careful handling for open garments such as T-shirts, which do not form a closed bag.

**Decision.** Keep `PressureMode::Direct` as the default and unchanged. Add `PressureMode::Implicit`: each substep, the pressure impulse is treated with an implicit-style update on the normal velocity and capped by a CFL-style limit `cap = max(0.35 * spacing_m / dt, 0.05)` so a large pressure cannot inject unbounded velocity into low-mass particles. On the avatar, pressure still pushes away from the torso axis; in flat layouts it still pushes along +Y. Expose the mode as CLI `--pressure-mode`, MCP `pressure_mode`, app inspector select, and scene config `pressure_mode`. Document plainly that this is velocity-limited implicit integration, not a closed-volume gas law.

**Consequences.** On the organza T-shirt stress test at 6000 Pa, 40 steps, the direct mode ended at 26,788 m/s and 1,071.7% mean stretch error, while implicit mode ended at 5.065 m/s and 7.875% mean stretch error (175.4 ms vs 127.9 ms solver time; see [PERFORMANCE.md](PERFORMANCE.md)). The direct mode remains the default so older results, tests, and low-pressure workflows keep their behaviour. A future volume-based pressure model remains open for closed inflatables.

## D-42: PBD stays the default solver after the XPBD evaluation

**Context.** The brief asks to evaluate optional XPBD or improved integration against the current PBD solver with raw timing and stability numbers, adopt it only if clearly better, and record the decision either way.

**Decision.** Add an optional `SolverKind::Xpbd` path behind `--solver xpbd` / MCP `solver: "xpbd"` / config `solver`. It keeps per-constraint Lagrange accumulators (`stretch`, `shear`, `bend`, `crease`) reset each substep and uses a small compliance term derived from the constraint stiffness (`compliance = (1 - stiffness) * 1e-4`, `alpha_tilde = compliance / dt^2`) in the standard XPBD update. Run the 8-scene regression pack twice with each solver on the named build machine. Both were deterministic and stable. XPBD took 2295.5 ms total elapsed vs 2087.1 ms for PBD (about 10% more time) and had higher mean stretch error on 6 of 8 scenes; results are mixed, not clearly better. Keep `SolverKind::Pbd` as the default and keep XPBD as an opt-in evaluation option. Raw per-scene timings and bounds are in [PERFORMANCE.md](PERFORMANCE.md).

**Consequences.** Default simulations and all existing tests use unchanged PBD behaviour. XPBD is tested for finite output and configuration parsing but is not recommended for general use; no speedup or quality claim is made.

## D-43: Solver hardening fixes wind drag, self-collision cell overflow, and body collider radii

**Context.** Building the regression scene pack exposed three real instabilities: high wind on light silk ran away to extreme speed; huge coordinates overflowed the self-collision grid index; and a previous collider change set body ellipsoids to wrap radii, causing the T-shirt to explode on the avatar. The brief also asks for fast/tight tunnelling tests and deterministic hashes across runs.

**Decision.** (1) Replace explicit wind drag with a backward-Euler velocity update `v_new = (v + wind_drag * wind_velocity) / (1 + wind_drag)`, where `wind_drag` is the per-substep drag factor; this is unconditionally stable for light fabric and high wind and keeps the direct pressure mode separate. (2) Clamp self-collision grid cell coordinates to +/-1,000,000 and use saturating neighbour indices so extreme positions cannot overflow. (3) Restore collision ellipsoid radii to smaller ratios inside the wrap radius (chest, waist, hip) so the initial garment starts outside the collider; keep the larger visual mannequin separately. (4) Add `examples/regression/` with eight scene JSON files covering T-shirt cotton, layered wool T-pose, pleated skirt denim, high-wind silk, high-pressure organza implicit, stretchy knit with custom measurements and pose blend, fast/tight silk, and layered per-piece fabric. Each scene can override `SimConfig` fields with a `fabric` preset applied first. Determinism is checked by an FNV-1a 64 hash over nanometre-quantised final positions and counts; stability checks require finite positions, max absolute coordinate <= 25 m, max speed <= 100 m/s, and mean stretch error < 0.5. Add fast/tight wind/silk tunnelling and body-penetration tests plus config parsing/validation tests.

**Consequences.** The release regression run is deterministic and stable for all eight scenes (2 runs each; hashes in [PERFORMANCE.md](PERFORMANCE.md)). High wind no longer diverges, and extreme coordinates no longer overflow the collision grid. The hash is a local determinism check, not a cross-architecture equality guarantee. The fast/tight test is a stress scene and does not claim continuous collision detection; it checks for tunnelling through the body and extreme speeds.

## D-44: Editor depth uses real UI state and drag handles, verified headlessly

**Context.** v0.5.0 adds interactive seam mismatch hints, custom avatar measurements, pose blending, per-piece fabric overrides, multi-format export, and drag editing of tacks and pleats in the 2D view. The cloud VM has no display server, so live pointer interaction cannot be tested.

**Decision.** (1) Compute `seam_length_report(pattern, 2.0)` live in the 2D canvas: each mapped pair shows both seam lengths and signed difference in mm/percent while editing; mismatches over 2% use the warning colour on both canvas labels and the sewing list; the inspector lists all pair lengths and mismatches. (2) Add custom measurement fields (height, chest, waist, hip in cm) that fill from the size preset and can reset to the preset; add a pose blend control (From, To, Blend slider/readout) that linearly blends arms, offset, and sitting state between any two poses. Add per-piece fabric override rows in the physics inspector. (3) Expand the Export modal to select OBJ, retopo OBJ, glTF, GLB, frame sequences, or animation cache with a destination path, using the same core export code as the CLI. (4) Draw tack and pleat handles in the 2D canvas and drag them with the pointer, recording pattern edits through the normal history/undo path. (5) Expose all of this headlessly: `--height-cm`, `--chest-cm`, `--waist-cm`, `--hip-cm`, `--pose-blend FROM:TO:T`, `--piece-fabric PIECE=FABRIC`, `--pressure-mode`, `--solver`, `--export-format`, `--export-out`, and `--ui-demo sewing|mismatch|measurements|export-dialog|tack-drag|pleat-drag`. UI demo states set real app state and drag handles through the same edit functions a pointer uses; the `mismatch` state applies a real outline point edit via the edit API so the live report can show a mismatch. Run unit tests for drag updates, settings-to-config mapping, and all six exports; render showcase images headlessly.

**Consequences.** The editor now has parity with CLI/MCP for the v0.5 features in scope. Windowed pointer drag, modal clicks, and keyboard focus still need manual QA on a real desktop; the headless screenshots and tests verify the real UI code and state, not a live session. Seam hints are hidden when the 2D canvas is narrower than 700 px (for example in the studio split view) to avoid overlapping labels; full 2D mode shows them.

## D-45: Cudic was offline for v0.5.0 and choices were made locally

**Context.** Cudic has been offline for months, including the v0.5.0 cycle. Product and engineering questions could not be sent for approval in real time.

**Decision.** Make the calls locally and record context, decision, and consequences in this file (D-41 to D-46) instead of blocking. Keep all work offline and dependency-free beyond existing crates: no new services, no network calls, no model downloads. Never claim unmeasured speed or cross-machine performance; report only numbers measured on the named build machine in [PERFORMANCE.md](PERFORMANCE.md). Keep the repository tidy: no temporary scripts, no stray generated output, and only the intended example/regression files committed.

**Consequences.** These decisions are reviewable and reversible; Cudic can override any of them in a later release. Open manual QA and design questions are listed below.

## D-46: v0.5.0 release assets include the regression pack, pleated skirt example, and verified checksums

**Context.** v0.5.0 ships a regression scene pack, a new pleated-skirt pattern example, and five new showcase screenshots. Release assets must follow the v0.3/v0.4 discipline: Linux x86_64, macOS arm64, Windows x86_64 archives, source archive, per-file `.sha256`, combined checksums, notes with sizes and hashes, and post-publish verification.

**Decision.** Reuse the release workflow and packaging scripts. Add `examples/pleated-skirt.muslin` and the eight `examples/regression/*.scene.json` files (plus a short README) to both Unix and Windows binary archives, keeping the existing patterns and sketches. Generate the source tarball from tag `v0.5.0`, attach per-file checksums and `muslin-v0.5.0-SHA256SUMS.txt`, write sizes and SHA-256 values in `docs/releases/v0.5.0.md` and the GitHub Release body, download every published asset, and verify with `sha256sum -c` and archive listings. Do not commit generated downloads or clean-up leftovers; remove temporary files and `cargo clean` at the end.

**Consequences.** Users of binary archives can run the regression pack and the pleated skirt example directly from the extracted folder. macOS binaries remain unsigned and unnotarised.

## Open items for Cudic

- Manually exercise the windowed app on a real desktop (Linux/macOS/Windows): orbit camera drag, timeline scrub/play, point dragging, modals, open/save dialogs, and keyboard shortcuts.
- Manually exercise the v0.4.0 Design assistant panel in a real window: Generate draft, Accept and simulate, Edit first, Discard, prompt and sketch error states, and the fabric applied on accept.
- Manually exercise the v0.5.0 editor depth in a real window: live seam mismatch labels while dragging points, custom measurement fields and reset, pose blend slider, per-piece fabric override combos, Export modal for all six formats, and pointer drag of tack/pleat handles with undo.
- Review the XPBD compliance mapping or a closed-volume pressure model if inflatable garments become a target use case.
- Replace the legacy v0.1.0 cloth-on-rail files in `assets/brand/` with Meridian-mark exports, or remove them if nothing links to them.
- Set the GitHub repository social preview in repository settings if desired.
- Decide whether macOS release binaries should be signed/notarised and whether to ship a universal build in a later release.
- Revisit the default solver parameters, sleeve-cap seam mapping, and templates when real garment blocks and fabric calibration data are available.
- Manually exercise the v0.3.0 inspector controls and the new tack/pleat modals in a real window.
- Replace the tuned fabric presets with measured swatch data when a lab or supplier data is available, and document the calibration method.
- Consider a closed-volume pressure model for inflatable garments; the v0.5 implicit mode is a CFL-capped velocity update.
- Confirm the FBX SDK or converter strategy before a later release; none is bundled in v0.4.0.
- Calibrate or replace the fit-score weights and thresholds in `fit.rs`/`pipeline.rs` with fitting data; today they are transparent heuristics, and the default pleated skirt run stays at 74.3 because mean strain is just over 2%.
- Improve the parametric blocks and sketch tracer for darts, multi-piece sketches, sleeves from sketches, closures, grading, and more garment families; today they are simple blocks and a single mirrored back proposal.


## D-47: Fabric material previews are procedural WGSL patterns, not image assets

**Context.** v0.6.0 asks for per-fabric material previews in the 3D viewport and headless renderer, including real procedural or generated textures/normal maps where appropriate (denim twill, knit rib, wool, leather grain). The project must stay offline, dependency-light, and free of copied copyrighted assets.

**Decision.** Generate every material pattern in the fragment shader from pattern-space millimetre coordinates. Each `FabricKind` maps to a pattern id and a PBR-ish parameter set (base colour, roughness, sheen, specular): plain weave (cotton poplin), denim twill, silk, knit rib, wool, leather grain, organza weave, and neoprene matte. The shader perturbs the normal and shading analytically; no image files, normal-map PNGs, or downloaded textures are shipped or loaded. The renderer and docs state that the patterns are generated.

**Consequences.** Materials are deterministic, tiny, and license-clean, and they work on llvmpipe with no asset pipeline. They are stylised procedural approximations, not scan-accurate or physically measured BRDFs. glTF/GLB export still has no material textures; the patterns exist only in the Muslin viewport and renderer.

## D-48: Camera presets, orthographic toggle, fit-to-garment, and focus

**Context.** The v0.5 viewport had orbit yaw/pitch/distance/target/FOV only. v0.6.0 needs orthographic/perspective, focus/reset, fit-to-garment, and front/back/side/three-quarter presets in the app, CLI, and MCP.

**Decision.** Add `CameraPreset::{Front, Back, Side, ThreeQuarter}` with fixed yaw/pitch/distance/target values, an `orthographic` flag on `Camera`, `fit_to_bounds` over the cloth bounds, and `focus` on a selected piece. Presets set the orbit angles; `--fit` / `fit_to_garment` overrides distance and target from the garment bounds; orthographic projection uses an ortho scale derived from the perspective distance and FOV so framing stays comparable. Expose `--camera-preset`, `--ortho`, `--fit` in the CLI and editor, `camera_preset`, `orthographic`, `fit_to_garment` in MCP `render_viewport`, and toolbar/inspector controls in the app.

**Consequences.** Camera framing is reproducible across CLI, MCP, and app. Presets are fixed bookmarks; user-saved camera bookmarks are not implemented. Fit uses the simulated cloth bounds, so it depends on the last simulation result.

## D-49: Studio look presets and turntable frames

**Context.** v0.6.0 asks for better lighting presets, background/floor options, an optional turntable render, and a clean render output for showcase images, while keeping the Meridian look and Lucide-only icons.

**Decision.** Add `LightingPreset::{Studio, Dusk, Neutral}` (analytic key/fill/rim plus ambient, no HDRI or image-based lighting), `BackgroundStyle::{Studio, Neutral, Clean}`, and `FloorStyle::{Grid, Plain, None}`. A clean render is the combination of `clean` background, `plain` or `none` floor, and no overlays. Turntable rendering takes `N` frames (1..=240) around the garment at a fixed elevation and writes `PREFIX_000.png` ... with deterministic names; it is still-image output, not a video encoder. The app exposes the same presets in a Studio inspector section and toolbar; CLI/MCP expose matching flags/arguments.

**Consequences.** Showcase renders are reproducible with one command and need no external assets. Lighting is a stylised studio approximation, not a calibrated light stage. Turntable output is a frame sequence; assembling a GIF or video is left to external tools.

## D-50: Inspection overlays are render-only and stored as optional result geometry

**Context.** v0.6.0 needs selected piece highlight, seam lines, pins/tacks, collision points, wireframe toggle, and a measurements readout in the 3D view and 2D canvas, plus headless flags for each state.

**Decision.** Extend `SimulationResult` (schema stays 1) with optional `seam_lines`, `pinned_particles`, and `tacks`, defaulted and skipped when empty; validation checks all particle and piece indices. `ClothFrame` carries the same overlay geometry. The renderer draws selection as a shader tint plus outline, seams/pins/tacks/collision as line or point markers through a line pipeline, wireframe as an edge overlay, and the measurements readout as a built-in 5x7 bitmap font in headless renders (egui text in the app; the 2D canvas draws pin markers and a readout). CLI `--overlay LIST|all|none` and `--selected-piece N`, editor `--overlay`/`--selected-piece`, and MCP `overlays`/`selected_piece` select the states; `--ui-demo studio-overlays` enables all overlays for screenshots.

**Consequences.** Overlays are inspection aids and are not exported to OBJ/glTF. Collision points are sampled from the final result, not a continuous contact manifold. The headless readout uses a fixed bitmap font so it works without a font stack; the app uses egui text. `RenderSettings` is now `Clone` rather than `Copy` because it carries per-piece fabric overrides and overlay state.

## D-51: Performance numbers are release-binary wall times on the named machine

**Context.** v0.6.0 asks for measured viewport/render times and simulation-while-viewing on the named machine, with no unmeasured FPS claims.

**Decision.** Measure with the release binaries on the same cloud VM named in [PERFORMANCE.md](PERFORMANCE.md), three runs per workload, reporting all runs and the median wall time. Workloads: `render-3d` default 1400x1400, `render-3d` 900x900 with all overlays, a 12-frame 700x700 turntable, headless `muslin-editor --screenshot` studio at 1600x1000 with 30 steps and with 1 step, and `simulate` 120 steps. Wall time includes process startup, simulation where applicable, rendering, and PNG encoding. Do not convert these numbers into FPS or claim hardware-GPU performance.

**Consequences.** The numbers are local and reproducible with the listed commands, not a benchmark. Windowed frame rate, live pointer interaction, and hardware GPU rendering remain unmeasured because the VM has no display server or GPU.

## D-52: Cudic was offline for v0.6.0; local decisions and release discipline

**Context.** Cudic has been offline for months, including the v0.6.0 cycle. Product and engineering questions could not be sent for approval in real time.

**Decision.** Make the calls locally and record them here (D-47 to D-52) instead of blocking. Keep all work offline and add no new services, network calls, or dependencies. Reuse the existing release workflow and packaging scripts: Linux x86_64, macOS arm64, Windows x86_64 archives, source archive, per-file `.sha256`, combined `SHA256SUMS.txt`, notes with sizes and hashes, and post-publish download verification with `sha256sum -c`. Generate showcase images with the release binary on llvmpipe, inspect them, and commit only the intended files. Never claim unmeasured speed or cross-machine performance.

**Consequences.** These decisions are reviewable and reversible; Cudic can override any of them later. Open manual QA items (windowed pointer/modal interaction, hardware GPU performance) are listed in the release notes and PERFORMANCE.md.

## D-53: Seam-aware UV unwrap is the default; shelf stays available

**Context.** v0.7.0 asks for seam-aware UV unwrap with distortion minimisation, islands cut along pieces/seams, a guaranteed fallback, padded atlas packing, and before/after distortion stats. The existing shelf atlas had to stay available or be replaced only if never worse on test scenes.

**Decision.** Implement `muslin-core::uv` with `UvMethod::{SeamAware, Shelf}` and make `SeamAware` the default for OBJ, retopo OBJ, FBX, glTF, and GLB. Islands are connected components after cutting seam edges, piece boundaries, and mesh boundaries. Each island is flattened with an LSCM-style least-squares conformal solve (Jacobi-preconditioned conjugate gradient, two pinned boundary vertices, pattern-space initialisation). The conformal result is accepted only when both mean stretch error and mean area error are no worse than the pattern projection; otherwise the island falls back to the pattern projection, with a final planar projection as the guaranteed fallback. Islands are rescaled to equal 3D area and packed deterministically into one square atlas with 90-degree rotation and 3% padding. `export_diagnostics` reports shelf stats (before), selected stats (after), and mesh processing stats; `--mesh-report` writes them and MCP `export_mesh` returns them in `detail`.

**Consequences.** On the T-shirt test scene seam-aware UVs lower mean stretch (0.3084 -> 0.1464) and mean area error (0.2831 -> 0.1609), but max stretch is higher (3.6432 -> 4.2336) and atlas coverage is lower (0.6830 -> 0.4337). The shelf atlas remains selectable with `--uv-mode shelf` / `UvMethod::Shelf`. The conformal solve is a local LSCM-style approximation, not a full ABF++ implementation; it is deterministic and has no external solver dependency.

## D-54: Decimation preserves seams exactly and treats the triangle target as a goal

**Context.** v0.7.0 asks for game-ready triangle budgets with seam/boundary-aware edge collapse, UV interpolation, optional uniform remesh, and documented quality measures.

**Decision.** Implement `muslin-core::decimate` with QEM edge collapse using plane quadrics, link-condition and normal-flip checks, linear UV interpolation, seam vertices fixed (seam edges preserved exactly), and boundary vertices collapsible only along boundary edges. Uniform remesh splits edges longer than 1.35L and collapses edges shorter than 0.70L while keeping seam vertices fixed. `MeshProcessReport` records requested target, actual source/output triangle and vertex counts, boundary/seam edge counts, mean edge length, surface area, mean UV stretch/area error, mean and p95 normal deviation, area ratio, and `seam_preserved`/`boundary_preserved` flags. Processing applies to OBJ, retopo, FBX, glTF, and GLB; glTF/GLB animation is omitted when processing changes topology.

**Consequences.** The requested triangle count is a goal, not a guarantee: seam and boundary constraints can leave more triangles than requested, and the report records the actual count. On the T-shirt scene, decimating to 250 triangles gives 250 triangles / 207 vertices, keeps all 132 seam edges, reduces boundary edges from 196 to 156 (`boundary_preserved: false`), and has high normal deviation at this coarse target (mean 26.64 degrees, p95 114.68 degrees). Per-frame OBJ and the JSON animation cache remain available for animation after decimation.

## D-55: FBX is a documented ASCII 7.4 subset; OBJ and mesh JSON import complete the round-trip

**Context.** v0.7.0 asks for FBX export and import with a documented honest approach, plus OBJ mesh import so exported geometry round-trips. No permissively licensed Rust FBX crate was available offline, and Blender 4.2.9 does not accept ASCII FBX.

**Decision.** Implement ASCII FBX 7.4 writer and reader in `muslin-core::fbx` for the Muslin subset: `FBXHeaderExtension`, `GlobalSettings` (`UnitScaleFactor = 100`), one `Geometry` + `Model` per piece, normals (`ByPolygonVertex`, `Direct`), UVs (`ByPolygonVertex`, `IndexToDirect`), `LayerElementMaterial` (`AllSame`), Lambert `Material` blocks with `DiffuseColor`/`SpecularColor`, and `Connections`. Binary FBX, animation/takes, skinning, blend shapes, cameras, lights, textures, constraints, n-gons with holes, and older FBX versions are not supported. Add `MeshDocument` (`muslin-mesh` v1, metres, Y up) and `muslin-core::meshio` for OBJ import/export and mesh JSON; `import_mesh_file` accepts `.obj`, ASCII `.fbx`, and `.json`. Expose CLI `import-mesh`, batch `import`, and MCP `import_mesh` (22 tools).

**Consequences.** Muslin's own FBX reader round-trips its FBX output, and OBJ/JSON round-trips are tested. Blender 4.2.9 rejects ASCII FBX with `ASCII FBX files are not supported`, so the third-party load check uses GLB and OBJ; this is documented in [EXPORT.md](EXPORT.md). OBJ `.mtl` files are not parsed; imported material names get neutral factors.

## D-56: glTF/GLB materials are per-fabric PBR factors with sheen, no textures

**Context.** v0.7.0 asks for PBR material parameters per fabric in glTF/GLB (base colour, roughness, metallic 0, sheen if supported) and either embedded textures or factors only, with each piece assigned its fabric material.

**Decision.** Write one primitive per piece, each with its own material index. Materials are `fabric_<kind>` with `baseColorFactor`, `metallicFactor = 0`, `roughnessFactor`, `doubleSided: true`, and `KHR_materials_sheen` (`sheenColorFactor`, `sheenRoughnessFactor`); `extensionsUsed` lists `KHR_materials_sheen`. No textures are embedded. `--no-materials` / `include_materials: false` writes one neutral material. Fabric factors come from `muslin-core::fabric` and match the studio material presets' intent.

**Consequences.** Viewers that support `KHR_materials_sheen` show fabric sheen; viewers without it fall back to the base PBR factors. There are no texture images, UV-mapped patterns, or baked maps in glTF/GLB; the procedural WGSL patterns remain viewport-only. Blender 4.2.9 loaded the GLB with both fabric materials and populated sheen inputs.

## D-57: Cudic was offline for v0.7.0; local decisions and release discipline

**Context.** Cudic has been offline for months, including the v0.7.0 cycle. Product and engineering questions could not be sent for approval in real time.

**Decision.** Make the calls locally and record them here (D-53 to D-57) instead of blocking. Keep all work offline and add no new services, network calls, or dependencies. Reuse the existing release workflow and packaging scripts: Linux x86_64, macOS arm64, Windows x86_64 archives, source archive, per-file `.sha256`, combined `SHA256SUMS.txt`, notes with sizes and hashes, and post-publish download verification with `sha256sum -c`. Generate showcase images with the release binary and Blender 4.2.9 LTS on CPU, inspect them, and commit only the intended files. Never claim unmeasured speed or cross-machine performance.

**Consequences.** These decisions are reviewable and reversible; Cudic can override any of them later. Open items (ASCII FBX rejected by Blender, no binary FBX/animation/textures, windowed editor interaction, hardware GPU performance) are listed in the release notes and [EXPORT.md](EXPORT.md).

## D-58: Validation collects every issue and lenient load is editor-only

**Context.** v1.0.0 requires validation errors highlighted in the UI with the offending piece and segment. `Pattern::validate` returned only the first error and rejected files with geometry issues, so the editor could not open a broken pattern to show what was wrong.

**Decision.** Add `muslin-core::validation` with `ValidationIssue { message, piece_id, segment_id }` and `validation_issues(&Pattern)` that collects all issues. `Pattern::validate` returns the first issue as an error so existing callers and CLI/MCP validation keep the same behaviour. Add `Pattern::from_json_lenient` / `load_lenient` for the editor: structural JSON errors still fail, but geometry issues are kept so the editor can open the file, show the banner, and highlight the piece and segment. Opening a pattern with issues does not start a simulation.

**Consequences.** CLI `validate` and MCP `validate_pattern` report every issue with piece and segment ids. The editor can open and repair a broken pattern. Lenient load is not used by `open` or simulation, so invalid patterns still fail there.

## D-59: Pattern library is a flat folder with an environment override

**Context.** v1.0.0 requires saving and reusing patterns from the app and CLI/MCP. A database or project format would add dependencies and migration work beyond the core loop.

**Decision.** Add `muslin-core::library`: a flat folder of `<slug>.muslin` files, default `~/.muslin/patterns`, overridden by `MUSLIN_LIBRARY` or `--dir`. `list_library` skips unreadable files and returns name, file, path, piece count, sewing count, and bytes. `save_to_library` refuses to overwrite unless asked. `load_from_library` accepts display name, slug, or file name. Expose it through CLI `library`, MCP `pattern_library`, and the editor Pattern library and Save As modals.

**Consequences.** Patterns are plain `.muslin` files that can be copied or versioned. There are no thumbnails, tags, folders, or block libraries; name collisions resolve by slug and require overwrite.

## D-60: Editor core-loop UI choices and honest headless verification

**Context.** The v1.0.0 checklist names piece deletion, validation highlighting, dirty-state prompt, mm rulers and snapping, and library/save-as in the app. The cloud VM has no display server, so live windowed interaction cannot be tested.

**Decision.** Implement the UI in `muslin-app` with the existing Meridian look and Lucide icons only: validation banner with clickable issues and red piece/segment highlight (ring and alert icon for zero-length segments), dirty tracking with a Save/Discard/Cancel modal on New/Open/close, top/left mm rulers, 5 mm snap toggle (`N`) for point/handle/internal-line/tack/pleat drags, pattern library and Save As modals, piece rename/delete/layer controls, segment Line/Cubic toggle, cubic handle dragging, internal line delete, remove sewing, fit readout, FBX in the export modal, and `--ui-demo validation|library|save-as|dirty` states. Verify with Rust tests and headless screenshots on llvmpipe; mark windowed interaction unverified in the matrix, docs, and release notes.

**Consequences.** The UI logic and rendered states are checked, but a human has not clicked through a live window in this environment. The matrix and release notes say so.

## D-61: Core loop is verified through CLI, batch, MCP, and headless editor; matrix statuses are conservative

**Context.** v1.0.0 asks for an end-to-end core-loop test or script, a task matrix filled from what the code does, and an honest gap list. There is pressure to overstate "60%".

**Decision.** Add `crates/muslin-cli/tests/cli.rs::v10_core_loop_without_json_edits_works` covering CLI, batch, and MCP stdio; `scripts/core-loop.sh` with recorded output in `docs/CORE_LOOP.md`; and `docs/MATRIX.md` with 33 rows (29 yes, 3 partial, 1 no). Mark darts, fit, and retopology partial and sewing order no, with workarounds. Keep windowed interaction, hardware GPU performance, binary FBX, textures, manual UV editing, trim/hardware, and animation editing listed as caveats or gaps. Add no new services, network calls, or dependencies.

**Consequences.** The matrix is a point-in-time judgement against Marvelous Designer's core loop, not a measured percentage. The gap list is the honest boundary of v1.0.0.

## D-62: Sewing order is a stage number with computed step activation

**Context.** v1.0.0 marked sewing order as `no`: every stitch constraint was active from step 1, so a user could not sew the body first and attach sleeves later. The matrix named it as the most visible missing sewing task.

**Decision.** Add `SewingRelation.stage: u32` (serde default 0, validated 0..=999) and `set_sewing_stage`. The mesh records each stitch pair's stage (earliest stage wins if a pair is shared). At simulation time, with `max_stage` the highest stage and `ramp = sewing_ramp_steps.unwrap_or(steps)`, stage `k` activates at step `1 + ceil(ramp * k / (max_stage + 1))`: stage 0 from step 1, later stages spread evenly over the run or over `sewing_ramp_steps`. Inactive stitches stay in the mesh but are not constrained. Both the PBD and XPBD loops use the same rule. `SimulationSummary` records `sewing_max_stage` and `sewing_ramp_steps`. Expose it through editor (Add sewing Stage field, row label, Stage −/+ for the selected relation), CLI (`add-sewing --stage`, `set-sewing-stage`, `simulate --sewing-ramp-steps`), batch, and MCP (`add_sewing` `stage`, `set_sewing_stage`, `run_simulation` `sewing_ramp_steps`).

**Consequences.** Patterns with all stages 0 keep the v1.0.0 code path exactly (every stitch active from step 1), so existing templates and regression hashes are unchanged. There is no exact per-relation frame and a sewn stage is never released; the test `staged_sewing_delays_later_stages` checks that stage 1 stitches have a larger gap before activation than after, and that the all-zero case is unchanged.

## D-63: Auto-fit resizes any pattern with the existing critique loop

**Context.** v1.0.0 marked fit `partial`: the editor showed fit metrics, and the design-flow fit loop only ran inside prompt/spec `simulate_design` and `design-to-mesh`, so a user with an existing `.muslin` pattern could not ask Muslin to resize it. The matrix named automatic pattern resize as the missing half.

**Decision.** Add `muslin_core::pipeline::auto_fit_pattern(&Pattern, &AutoFitOptions) -> Result<AutoFitResult>`. It reuses `critique`, the same ease/length adjustment rules, and `transform_pattern_ease` (now also transforming pin points, tacks, internal lines, and pleats). `AutoFitOptions` defaults to `max_iterations = 2` (capped at 4) and the design-flow simulation defaults (110 steps, 30 mm spacing, 2 substeps, 8 iterations), forces `avatar = true`, keeps the highest fit score (ties keep the earlier run), and returns the best pattern, its result, and the full `FitReport`. Width ease is a uniform scale about X = 0; length scale is about Y = 0, or the pattern's minimum Y when it starts within 100 mm of Y = 0. Expose it as CLI `auto-fit`, MCP `auto_fit_pattern`, and the editor **Auto-fit pattern** button (worker thread, max 2 retries, pattern applied through undo, fit metrics refreshed). The button is headless-verified with `--ui-demo auto-fit`.

**Consequences.** Fit becomes `yes` in the matrix with the caveat that it is uniform resizing, not point-level tailoring: it cannot move one point, transfer a dart, or show fit pressure maps, and patterns far from X = 0 widen asymmetrically. The heuristic score is unchanged from v0.4.0 and is not a tailoring standard. On the core-loop T-shirt (12 steps, 80 mm spacing, one retry) the loop kept the unchanged baseline at 65.4/100 after rejecting a 13 mm ease candidate at 63.7/100; on the default 30-step editor demo it kept a resized iteration at 74.4/100 (within target).

## D-64: Cudic was offline for v1.1.0; scope chosen from the gap list and verified headlessly

**Context.** Cudic was away for the v1.1.0 cycle. The matrix gap list had four open rows: darts (partial), fit (partial), retopology (partial), sewing order (no). Darts and retopology need larger geometry/remeshing work; sewing order and fit are the two a Marvelous Designer user notices first and both could reuse existing core code.

**Decision.** Ship sewing order and auto-fit as v1.1.0; leave darts and retopology partial and keep them at the top of the gap list. Add no services, network calls, or dependencies. Keep the pattern and result schema at version 1 with serde defaults for new fields. Verify with Rust unit/CLI/MCP tests, the updated core-loop script, headless screenshots on llvmpipe, and measured v1.1.0 timings on the named VM. Use the existing release workflow, 9 assets, and `sha256sum -c` post-publish verification.

**Consequences.** Decisions are reviewable and reversible. Windowed interaction (Stage −/+ buttons, Auto-fit button) remains unverified in the cloud VM; hardware GPU performance remains unmeasured. The v1.1.0 timings are on a different (smaller) VM than v1.0.0, so they are recorded as standalone numbers with no speedup comparison.

## D-65: GitHub Primer is the UI standard, as a native port

**Context.** Cudic set GitHub Primer (`@primer/react`, `@primer/primitives`, `@primer/octicons`) as the single UI standard for all core apps and internal tools; marketing websites are excluded. Muslin is a native Rust/egui desktop app, so Primer React cannot be embedded. The earlier Meridian v1.1 look (dark studio only, Lucide icons) was the documented standard through v1.1.0.

**Decision.** Port Primer into `crates/muslin-app/src/primer.rs` with real values from `@primer/primitives` 11.10.1: light and dark colour roles (foreground, background, border, accent, success, attention, danger, control, button, focus, selection, overlay, shadow), the Primer type scale, verbatim `FONT_STACK_SANS`/`FONT_STACK_MONO` constants, the 4 px spacing scale, radii (3/6/12 px), control sizes (28/32/40 px), and 1 px borders. Replace static Meridian constants with runtime semantic accessors read from the active palette. Style egui built-ins through Primer `Visuals` and add custom Primer widgets for icon buttons, action/primary/danger buttons, checkboxes, sliders, segmented controls, pills, section labels, and the mark. Restyle every panel, menu, button, input, list, table, tab, toggle, slider, dialog, and modal, including the 2D canvas chrome, 3D viewport chrome, sewing list, layers/piece panel, fit readout, export modal, pattern library, Save As, validation banner, dirty prompt, settings, timeline, and status bar. Rewrite [BRAND.md](BRAND.md) for the Primer standard and remove `theme.rs` and the Lucide assets.

**Consequences.** Both light and dark modes are first-class and checked for contrast in tests. egui cannot query OS font stacks, so bundled Inter and JetBrains Mono are documented stand-ins for Primer's stack; the SVG software preview, `render-3d` output, and the 3D viewport scene keep their existing look while viewport chrome and overlays follow the theme. No solver, schema, CLI, batch, or MCP behaviour changes; the matrix stays 31 yes, 2 partial, 0 no. Marketing sites are out of scope.

## D-66: Octicons from real SVG paths, rasterised once and theme-tinted

**Context.** Cudic's rule requires icons from real `@primer/octicons` SVG paths and no typed glyphs or emoji anywhere in the UI. egui has no SVG renderer, and the previous Lucide code parsed and stroked a different icon set. The app has 30-plus icon uses across toolbar, rail, tool buttons, layers, and modal headers.

**Decision.** Add 38 unmodified `@primer/octicons` 19.44.0 SVG files under `crates/muslin-app/assets/octicons/` and map every existing UI alias to a real octicon file stem in `icons.rs` (for example `save` → `file-check-16`, `magnet` → `table-16`, `spline` → `graph-16`, `layers` → `stack-16`, `rotate-3d` → `sync-16`, `library` → `book-16`). Parse the real SVG path data (all path commands, even-odd fill), rasterise each icon once per `(context, icon)` to a 64 x 64 alpha texture with 4 x 4 supersampling, cache it per UI thread, and paint it tinted with the active theme foreground. Replace glyph buttons (layer −/+) with octicon icon buttons, draw the checkbox check from `check-16`, and keep text labels such as `×` only in sentences or numeric steppers, never as icon substitutes. No SVG crate or font-icon dependency is added.

**Consequences.** Icons are crisp in light and dark mode and scale with the theme without regenerating textures. Sprites are filled paths rather than Lucide strokes, so some silhouettes differ from v1.1.0; that is expected under the Primer standard. Crisp rasterisation of the largest octicons costs a one-time scanline pass per icon per UI context, which is negligible compared to simulation and rendering startup.

## D-67: Theme preference resolution and real Xvfb window captures

**Context.** The brief asks for a working light/dark toggle that follows the system by default and lets the user pick in settings, with both modes correct and legible. It also asks for real screenshots captured under Xvfb with llvmpipe. Earlier releases used only the headless offscreen path because the cloud VM had no running display server.

**Decision.** Add `ThemeMode::{System, Light, Dark}`. On every frame `primer::apply` resolves `System` from `ctx.system_theme()` (dark only if the OS says dark; unknown falls back to light), while explicit Light/Dark override it. Settings adds a Primer segmented control (`System` / `Light` / `Dark`) that applies immediately and saves to `~/.muslin/ui-theme`; startup loads that preference. CLI `muslin-editor --theme system|light|dark` overrides the mode for one run (window or `--screenshot`) without saving. For verification, start a patched Xvfb copy with the VM's `xkbcomp` directory on a virtual display, run the release `muslin-editor` under llvmpipe Vulkan in each theme, and read the root window with a small X11 `XGetImage` capture script. Inspect the captures and the headless states; fix what is visibly wrong (opaque modal card with `.fade_in(false)`, measured seam-label widths and clamping in 2D view, legible light/dark control colours).

**Consequences.** Light/dark is user-controllable and persisted without config files for the CLI/MCP paths. Real windowed rendering in both modes is verified, not only offscreen rendering; live pointer/keyboard/modal interaction is still not manually clicked in this VM, and the docs and matrix say so. The Xvfb recipe is recorded in [PERFORMANCE.md](PERFORMANCE.md#xvfb-window-captures-for-v120); window captures are not a timing benchmark, and no FPS or hardware GPU claim is made.

## D-68: Darts are an optional full two-leg spec on dart internal lines

**Context.** v1.2.0 had only straight `dart` internal lines that added fold constraints. Cudic asked to close the Darts partial row with the manipulation garment makers notice: apex, legs, intake, rotate, and transfer. Existing `.muslin` files and tests use the old straight dart lines, and pattern schema `1` must keep loading.

**Decision.** Add `InternalLine.dart: Option<DartSpec>` with `DartSpec { apex, leg_a, leg_b }` and serde skip/default so old files load with `dart: None`. A line with `dart: Some` is a full dart: validation checks non-zero length, non-zero intake, and non-self-intersecting legs; `mouth_center`, `intake_mm`, and `length_mm` are derived. Meshing closes the wedge between the legs in the rest shape by mapping wedge particles onto the dart axis with lift and crease pairs; legacy lines keep the old fold path. Core edit functions are `add_dart`, `update_dart`, `set_dart_intake`, `rotate_dart`, `transfer_dart`, all rollback-safe through `apply_edit`. CLI/MCP expose all five; the editor Dart tool creates a full dart, with draggable apex/leg handles and inspector intake and ±5° rotate controls; transfer stays CLI/MCP because it needs a target mouth centre.

**Consequences.** Darts are now `yes` in the matrix. Darts are straight, not curved, and the editor has no transfer button. Simulation closes the wedge at rest and creases the dart axis; it is a geometric constraint model, not cloth sewing with a dart seam.

## D-69: Retopology is an all-quad linear QEM + Catmull-Clark remesher with a target budget

**Context.** v1.2.0 retopo paired source triangles into quads and kept leftover triangles. The matrix marked it partial because it was not a true quad remesher and could not target an output count. A field-aligned or edge-loop remesher is a large research project and not reliable to ship unattended in one release.

**Decision.** Default retopology performs one linear Catmull-Clark step on the source triangles: each source triangle becomes three quads using its corners, edge midpoints, and centroid. Output has `3 * source_triangles` quads, zero leftover triangles, `quad_only: true`, interpolated UVs from the seam-aware or shelf layout, and smooth area-weighted quad normals. Optional `target_quads` runs existing seam-preserving QEM decimation to `floor(target / 3)` triangles first. The target is an upper budget goal, not a hard cap: seam-pinned boundaries can stop decimation above it, and the report and OBJ header always give the actual count. Vertex positions are not smoothed beyond the linear subdivision points, and the remesher is not field-aligned.

**Consequences.** Retopology is `yes` because shipped retopo OBJ is now a true all-quad output with a usable budget control in CLI, MCP, and the export modal. Edge-loop/quad-flow retopology, curvature alignment, and a hard triangle/quad count guarantee remain unshipped; the matrix row and docs say so. Existing `--decimate` and `--remesh uniform` remain separate tools.

## D-70: Explicit sewing start/release steps extend stages rather than replace them

**Context.** v1.1.0 stages activate at computed step fractions and never release a sewn stitch. Cudic asked for the remaining sewing gaps, and exact per-relation timing is the most visible one: basting seams that release later.

**Decision.** `SewingRelation` gains optional `start_step` and `release_step` (1-based simulation steps; both must be >= 1 and release must be greater than start). When either is present, it overrides the stage schedule for that relation: the stitch is inactive before `start_step`, active from `start_step`, and released from `release_step` on. Relations without explicit timing keep the stage ramp. Timing is recorded in `ClothTopology`, `SewingMeshReport`, and simulation sewing reports. CLI adds `set-sewing-timing` and timing flags on `add-sewing`; MCP adds `set_sewing_timing` (28 tools) and timing args on `add_sewing`; batch `add_sewing` accepts the timing options; the editor adds Start/Release fields to the Add sewing form and a timing editor with Clear on the selected relation.

**Consequences.** Basting/release seams and exact sewing frames are now possible without breaking v1.1 stage behaviour. There is still no per-seam ramp or stitch tension control, and batch has no `set_sewing_timing` command (only file-level CLI/MCP).

## D-71: OBJ exports write a sidecar `.mtl` library; import still ignores it

**Context.** OBJ had `usemtl fabric_*` names but no material factors unless a user made a `.mtl`. glTF/GLB already carried PBR factors.

**Decision.** `export_mtl_string` writes a `.mtl` with one material per fabric used (`newmtl fabric_<name>`, diffuse `Kd`, specular `Ks`, shininess `Ns`, opacity `d`, roughness `Pr`), and OBJ writers `write_obj`/`write_obj_with_options` write `<stem>.mtl` beside the OBJ and add `mtllib <stem>.mtl`. Retopo OBJ stays geometry-only (quads, UVs, normals, groups). OBJ import still ignores `.mtl` and gives imported material names neutral factors.

**Consequences.** Blender and other OBJ importers now show fabric colours without extra steps, and the `mtllib` line depends on the output stem. Importing `.mtl` factors remains open; binary FBX, texture maps, and trim/hardware remain out of scope.

## D-72: v1.3.0 scope and verification while Cudic is away

**Context.** Cudic asked for continuous work and to choose the scope: close the partial rows and the next highest-value open items, then ship v1.3.0. The cloud VM has no GPU (llvmpipe only), and the work is unattended.

**Decision.** Scope is the two partial rows plus two small high-value gaps: explicit sewing timing and OBJ `.mtl` sidecars. Keep all work Rust native, keep Primer UI and Octicons, and keep existing 3D/canvas unchanged. Verify with core tests for each feature, new CLI and MCP end-to-end tests, an editor handle-drag test, full workspace tests, fmt, clippy, headless v1.3.0 UI captures (dart light/dark, sewing timing dark, retopo export modal light), and release-profile wall timings for retopo, dart simulation, and the core loop on the named VM. Windowed Xvfb captures from v1.2.0 remain valid for the theme; live pointer interaction for the new dart handles and timing fields is not manually clicked in this VM and the docs say so.

**Consequences.** v1.3.0 closes the matrix gap list (33 yes, 0 partial, 0 no) without claiming field-aligned retopology, curved darts, or live interaction coverage. Hardware GPU performance and windowed FPS remain unmeasured.


## D-73: Pin and tack release timing and timeline cues

**Context.** v1.3.0 added explicit `start_step`/`release_step` for sewing relations. The release requirement says each seam, pin, and stitch gets a release time, shown on the timeline and saved in the project.

**Decision.** Add optional `release_step` to `PinGroup` and `Tack` (serde default, skipped when none, validated >= 1). `ClothTopology` carries `pin_release_steps` and `tack_release_steps` (`usize::MAX` for never release); the PBD/XPBD step loop zeroes inverses masses for held pins and restores them at the release step, and filters tacks per step. Core setters `set_pin_release` and `set_tack_release` validate and edit; CLI adds `set-pin-release`/`set-tack-release`; MCP adds `edit_piece` actions `set_pin_release`/`set_tack_release` and `add_tack.release_step` (tool count stays 28). The Primer timeline draws green ticks for sewing starts and amber ticks for seam, pin, and tack releases, and the frame readout shows the cue count.

**Consequences.** Patterns save all release timing in schema `1`; older files load with `None` and keep old behaviour. Releasing a pin frees its particles; releasing a tack skips its projection. No per-stitch ramp or tension control is added.

## D-74: Generated texture maps for the OBJ MTL sidecar

**Context.** The release requirement asks for an OBJ `.mtl` with each fabric's colour, roughness, and texture paths, and README instructions for Blender and another DCC. `muslin-core` has no image dependency and glTF/GLB remain factor-only.

**Decision.** Keep `export_mtl_string` factor-only for callers, and have `write_obj`/`write_obj_with_options` write `<stem>.mtl` with `map_Kd`/`map_Pr` paths to two generated 64 x 64 PNG maps per fabric (`<stem>_fabric_<name>_diffuse.png` and `_roughness.png`). A small dependency-free PNG encoder (stored-deflate zlib, CRC32, Adler32) and deterministic weave pattern live in `muslin-core::export`. README and EXPORT document opening the OBJ/MTL/PNG set in Blender (File > Import > Wavefront (.obj)) and Autodesk Maya (File > Import > Wavefront (OBJ)). OBJ import still ignores `.mtl`.

**Consequences.** OBJ exports now write three files per fabric plus the OBJ/MTL pair; the maps are stylised procedural approximations, not measured scans. glTF/GLB and FBX remain factor-only, and no texture baking or `.mtl` import is added.

## v1.4.0 decisions

- **D-75 - Imported avatars collide via BVH triangle projection, not SDFs.** The collider walks candidate triangles in a BVH and uses a pseudo-normal winding test to decide inside versus outside. This keeps OBJ and glTF imports self-contained and deterministic without a volume grid, at the cost of requiring outward-wound triangles. Documented in README, CLI, SPEC, and release notes.
- **D-76 - Animation is evaluated linearly per simulation step.** Skinned glTF/GLB translation and rotation channels are sampled at simulation time, the posed vertices replace the body set, and the collider updates before projection. Frames capture body poses for timeline scrub. Morph targets, constraints, and IK are out of scope.
- **D-77 - Multi-layer collision stays particle-based.** Per-piece thickness and `layer_gap_mm` shape cross-layer targets, with symmetric mass weighting so a 3-layer stack keeps order. Identical footprints collide reliably; offset lattices can miss contact, so the `stack` template keeps matched footprints and distinguishes layers with piece fabrics rather than offsets.
- **D-78 - Fabric library search is metadata matching, not fuzzy ranking.** `search_fabrics` lowercases and matches substrings across name, category, tags, description, and aliases, preserving preset order. Deterministic and offline; no scoring model.
- **D-79 - Solver optimisation keeps the grid clear simple.** Reusing a scratch grid with `clear()` and a FNV-hashed pair set, plus early rejects, gave 1.05x-1.12x. A bucket-reuse grid variant was slower and was reverted; measurements are recorded in PERFORMANCE.
- **D-80 - Showcase avatar examples are generated, not external assets.** `examples/avatar-body.obj`, `avatar-static.gltf`, and `avatar-rigged.glb` are synthetic outward-wound meshes built for docs and tests, so the repository stays self-contained and offline.

## v1.5.0 decisions

- **D-81 - Trims are bound to cloth triangles, not separate rigid bodies.** Each trim vertex stores a barycentric binding to one cloth triangle plus a local frame offset in rest space; evaluation moves it with the triangle. This keeps trims attached through large folds with no extra collision solver and no risk of floating off or tunnelling through the cloth. The trade-off is that trims have no independent mass or collision, and buttonholes/zipper opening are not modelled. Referenced in `crates/muslin-core/src/trims.rs`.
- **D-82 - Trim attachments serialise with an `attachment` tag and trim `kind` stays the trim type.** `Trim` has `kind: button|zipper|piping`; the edge attachment flattens with `"attachment": "seam"|"internal_line"` plus `seam` or `line`. The first attempt used tag `kind`, which collided with the trim kind in flattened JSON. `Trim` does not use `deny_unknown_fields` because serde rejects that combination with flattened enums; unknown-field strictness is kept on the rest of the pattern model.
- **D-83 - Pleat `count` repeats parallel pleats at the width pitch; box spreads both sides.** One `Pleat` with count N generates N fold lines offset along the fold-line normal by `width_mm`. Knife folds to one side of each line (interior particles only); box folds symmetrically about the line, includes boundary particles, and lifts both halves. This closes the "depth and count" request without a new array of pleat objects. Validation limits count to 1..=64.
- **D-84 - Blocks are full front/back panels drafted from fixed size charts.** Blocks are meant to be inserted into Muslin patterns and simulated directly, so the bodice and skirt blocks use full front and back panels sized from half-chest/half-hip plus ease, not quarter-pattern drafting halves. Sizes XS-S-M-L-XL use one fixed chart each; no grading rules or custom measurements are added. Inserted pieces are ordinary pattern pieces with seams, darts, and grainlines, so every edit command works on them. The sleeve is a standalone piece; the ensemble template sews bodice and skirt seams and waist tacks but not sleeves.
- **D-85 - `.muslin` and result schema stay `1`; `ensemble` uses existing tacks and layers.** New fields (`Pattern.trims`, `Pleat.kind`, `Pleat.count`, `Trim.*` defaults, `SimulationResult.trims` default empty) use serde defaults so v0.1-v1.4 files still load. In the `ensemble` template the shirt sits on layer 1 and the skirt on layer 0 so the shirt hem lies over the skirt, and two waist tacks hold the skirt to the shirt hem so it does not slide down the mannequin. No new schema bump was needed.

## v1.6.0 decisions

## D-86: Trim colliders are simple volumes evaluated on non-owning cloth particles

**Context.** v1.5.0 trims followed cloth triangles but had no physics, so buttons and zippers could pass through cloth.

**Decision.** Each `TrimMesh` carries `TrimCollider` volumes: spheres for buttons and capsules for zippers. `project_trim_collisions` pushes cloth particles that do not belong to the trim's owning piece out of those volumes with a 0.4 mm margin and returns the hit count. The result JSON records `collides`, `trim_collider_count`, and `trim_collision_count`. This is a projection step, not a rigid-body solver: trims have no mass and do not react to cloth.

**Consequences.** Buttons and zippers visibly keep cloth away from them and no longer pass through cloth. Trim motion still comes from barycentric bindings, not from collision response.

## D-87: Buttonholes are pattern entities; fastening projects the button particle to the hole

**Context.** A buttonhole needs to exist on a pattern piece before any cloth is simulated, and a fastened button must visibly close through it.

**Decision.** Add `Buttonhole { id, name, piece, at, angle_deg, length_mm }` with `Pattern.buttonholes` (schema `1`, serde default empty) and `PatternSummary.buttonhole_count`. A button trim links to a hole with `Trim.buttonhole` and `Trim.fastened` (default true). Topology creates a `ButtonClosure` that projects the button-bound particle to the hole particle at rest length 0 and excludes that pair from self-collision. Unfastening removes the closure. The result JSON and CLI/MCP expose the hole, link, and state.

**Consequences.** Buttonholes are editable, validated (piece, range, angle, length, unique id, optional button link cleared when a hole is removed), and work in simulation, UI, CLI, MCP, and exports.

## D-88: Opening a zipper changes rest geometry at open stations

**Context.** A zipper must open and close and change the garment shape, not only change a visual parameter.

**Decision.** `Trim.open_fraction` (0..=1) is evaluated per zipper station. A station is open when `open_fraction > 1 - open_fraction`; consecutive stations on opposite sides get a rest constraint of `open_gap_mm / 1000` (65% of `size_mm`) instead of 0. Closed zippers keep rest 0. Result summaries record `zipper_constraint_count` and `zipper_open_count`, and the open geometry is visible in the viewport, renders, and exports.

**Consequences.** Opening a zipper spreads the cloth at the open stations and changes drape. The gap is a fixed geometric opening, not a per-tooth slider model.

## D-89: Blocks sew by role mapping, reversible and non-destructive

**Context.** Inserted blocks had editable seams but no way to connect them to a garment at the seam lines.

**Decision.** `sew_block(pattern, piece_id, target)` maps a sleeve block's `cap_front` to the target front armhole, `cap_back` to the back armhole, and its underarms to the target underarms; generic blocks pair matching side and shoulder seams. It prefers target pieces with armhole seams, then shirt/bodice pieces, and adds ordinary sewing relations. `unsew_block` removes the relations created by sewing that block. Darts and seam lines are untouched, and failure leaves the pattern unchanged. The `ensemble` template now has a sleeve piece, three sleeve relations, and five buttonholes.

**Consequences.** Sleeve and body stay sewn through drape and simulation while remaining editable. Sewing is role-based, not a general seam-pairing editor.

## D-90: Generated rig is a 13-joint humanoid with two-joint inverse-square skin weights

**Context.** Cudic asked for a generated skeleton bound to the garment, walk and turn clips baked from the solver, and glTF/GLB export that loads without errors.

**Decision.** New `rig.rs` fits a 13-joint humanoid skeleton to the garment bounding box and skins each vertex to its two nearest joints with normalized inverse-square distance weights. Clips `walk` (arm, leg, forearm rotation plus root bob) and `turn` (root Y rotation) are keyed on solver frame times; `SimConfig.rig_animation` forces frame capture. glTF/GLB writes `JOINTS_0`/`WEIGHTS_0`, joint nodes, a skin with inverse bind matrices, and animations `cloth_baked`, `walk`, and `turn` (morph weights stay on rig clip timelines). The rig is attached only when `include_animation` is true and the cloth mesh is not decimated/remeshed. Khronos glTF-Validator 2.0.0-dev.3.10 reports 0 errors and 0 warnings on an ensemble `.glb`/`.gltf` (5 infos, 13 hints, `animationCount: 3`, `hasSkins: true`).

**Consequences.** Exported garments load in glTF viewers with a skeleton and baked clips. The skeleton is fitted, not a general humanoid rig editor, and there is no inverse kinematics.

## D-91: Benchmark harness uses fixed scenes and Linux `/proc` metrics

**Context.** v1.5.0 timed individual commands by hand; Cudic asked for one command with wall, CPU, and peak memory, written to JSON and docs with the VM name and CPU count.

**Decision.** `muslin bench --runs N --json PATH --markdown PATH [--json-stdout]` runs four fixed scenes (`tshirt_avatar_60`, `layered_outfit_avatar_40`, `ensemble_trims_avatar_60`, `stack_three_layer_flat_60`), records wall time with `Instant`, CPU time from `/proc/self/stat` utime+stime, peak memory from `/proc/self/status` VmHWM, hostname from `/etc/hostname`, CPU count and model from `/proc/cpuinfo`, per-run arrays, medians, and a deterministic hash. The first measured report is `docs/benchmarks/v1.6.0.json` on host `rqsekr2v1k`, 2 logical CPUs, AMD Ryzen 7 3800X 8-Core Processor, Linux x86_64, 3 runs.

**Consequences.** Numbers are same-process and same-host; peak RSS is a process high-water mark (non-decreasing within one process), CPU ticks are quantized to 100 Hz, and no competitor or cross-machine comparison is claimed.

## v1.7.0 decisions

- **D-92 - Trim bodies are lightweight rigid bodies with tether springs and two-way contact.** `TrimBodySpec`/`TrimBodyKind` generate button, zipper-slider, and pull bodies attached to cloth bindings. Each step integrates gravity, a tether spring to the bound cloth points, triangle collision and friction against the cloth surface, and push-out on nearby cloth particles (reported as `contacts_solved`). This stays deterministic and cheap enough for the PBD loop; the trade-off is no full rigid-body constraint solver and no tooth-to-tooth collision. Referenced in `crates/muslin-core/src/sim.rs` (`TrimBodyRuntime`, `solve_trim_bodies`).
- **D-93 - Zipper teeth are per-tooth state driven by slider position.** The zipper mesh generates every tooth with a side and open flag; `Trim.open_fraction` maps to slider travel and teeth open in order from the slider position (fully open marks all teeth open). `ResultTrim.teeth`, slider travel, and pull travel are reported so the animation is inspectable. The trade-off is that the tape is not tearable and open teeth do not collide with each other.
- **D-94 - Arbitrary seams reuse ordinary sewing relations.** `sew_seams` validates both pieces/seams and adds a normal `SewingRelation` (with optional `reverse_b`), including same-piece pairs; `unsew_seams` removes it and `list_sewing` reports the seams and status. No new pattern field is needed, schema stays `1`, and sewn seams survive a drape because the solver already enforces ordinary stitch constraints. The trade-off is no automatic length easing; mismatch hints remain advisory.
- **D-95 - Rig edits keep skin indices and remap every reference.** Joint edits are core functions on `RigData`; `RigData.ik_handles` is serde-defaulted. Removing a joint remaps skin weights, clip tracks, and IK handles, and renormalizes weights, and skin joint indices stay `0..n` in order so exported glTF remains valid. IK uses CCD along `ik_chain` and writes rotation tracks into the chosen clip; retargeting matches joints by name. The trade-off is that editing is limited to the generated rig and there is no weight painting or keyframe editor.
- **D-96 - Rig/GLB export validation is part of the feature.** Khronos glTF-Validator 2.0.0-dev.3.10 is run on an exported edited-rig GLB; v1.7.0 reports 0 errors and 0 warnings (4 infos, 9 hints; `animationCount: 4`, `hasSkins: true`). Only the validator's reported numbers are cited; no renderer or DCC load is claimed beyond the existing Blender checks.
- **D-97 - Live window verification uses a patched Xvfb plus xdotool with explicit X focus.** The VM had no usable Xvfb xkb path or window manager, so a binary-patched `/tmp/Xvfb-patched` with `-xkbdir` and `XKB_CONFIG_ROOT` ran a 1440 x 900 display, the release editor ran on llvmpipe Vulkan with `WGPU_BACKEND=vulkan`, and xdotool sent XTEST mouse/key events after setting X input focus on the Muslin window (`getwid.py` tree lookup). This proves real-window input for typing, DragValue drags, combo popups, slider drag, and button clicks; it is not a hardware-mouse, window-manager, resize, or keyboard-navigation test. Captures are in `assets/showcase/v17-live-*.png`.

## v1.8.0 decisions

- **D-98 - SVG and DXF patterns import through one strict raw-shape pipeline.** `pattern_import.rs` parses SVG paths/polygons/lines/circles/rects and DXF LINE/LWPOLYLINE/CIRCLE entities into `RawShape`s, converts to millimetres (SVG user units from the viewBox width, DXF from `$INSUNITS`), maps piece outlines to pieces, holes to closed `InternalLineKind::Hole` cut lines, and grain lines to `InternalLineKind::Grainline` lines, and runs matching-edge detection (0.5 mm tolerance, greedy) to add ordinary seam lines and sewing relations. Holes are stored as closed internal cut lines instead of cutting the mesh so schema version 1, triangulation, and existing export paths stay unchanged; the mesh ignores the cutout and the editor draws it in the danger colour. The optional `--no-sew`/`sew_matching_edges: false` switch turns off automatic sewing. Trade-off: matching is greedy and geometry-based, not a full commercial marker/draw-order parser.
- **D-99 - Per-layer fabric and pressure are solver settings, not pattern edits.** `SimConfig.layer_settings` is a list of `LayerSetting { layer, fabric: Option<FabricKind>, pressure_scale }`; layer fabric overrides the global preset unless `piece_fabrics` names the piece, and pressure applies `pressure_pa * pressure_scale` with `pressure_scale` clamped to 0..=2. Paired with the existing layer-gap self-collision, this gives padded puffer-style inflation and inter-layer separation without changing pattern JSON schema. Settings live in the app's simulation settings and are passed to CLI/MCP as repeatable flags/arrays; the trade-off is that they are not saved inside `.muslin` pattern files.
- **D-100 - Body motion is a procedural per-step rig transform, not a new animation clip format.** `SimConfig.body_motion` (`none`, `walk`, `turn`) and `body_motion_cycles` drive deterministic limb swings (walk) or yaw oscillation ±0.85 rad (turn) on the built-in avatar each step; it requires `avatar = true` and rejects imported avatars. The simulation summary records start/end step, cycle count, and peak centroid displacement, and frames capture the moving body with the cloth. Trade-off: the cycle lives only during simulation and does not create or edit `RigData` clips.
- **D-101 - Compact packed-key spatial hash keeps self-collision output identical.** `SelfCollisionScratch` replaces the `HashMap` cell grid with an open-addressed table keyed by packed `(x, y, z)` cell coordinates and contiguous particle buckets filled in ascending particle index; pair visit order is preserved so all four v1.7 reference scene hashes are unchanged. On host `k11fifbu5e`, the fixed `pressure_layers_3` scene measured 223.5 ms wall median (legacy grid, 3 runs) vs 218.0 ms (5 runs), a 5.5 ms (-2.5%) difference. The trade-off is that the broad phase is still single-threaded and the measured win is small and scene-dependent; no cross-machine or competitor claim is made.

- **D-102 - Pattern import, layer stack, and playback finish inside the existing Primer UI.** The pattern import dialog is a normal modal opened from the top-bar upload Octicon; the Layer stack panel sits at the top of the inspector with per-layer fabric combo and pressure `DragValue` (0..2x), Body motion combo, and Cycles; the timeline adds loop and speed cycle (0.5x/1x/2x). Controls use Primer tokens in light/dark and existing Octicon SVGs only (no typed glyphs or emoji), and `--ui-demo pattern|layer-stack|motion` drives both headless screenshots and live windows. The trade-off is that layer/motion settings are session settings, not persisted in `.muslin` patterns.
- **D-103 - v1.8.0 live window check reuses Xvfb plus xdotool with real pointer and keyboard input.** A patched `/tmp/Xvfb-patched` (xkbcomp path patched to the sysroot copy) ran a 1440 x 900 display on `k11fifbu5e`, the release `muslin-editor` ran on llvmpipe Vulkan, and xdotool sent XTEST events after focusing the Muslin window. The run opened the Pattern dialog from the top-bar upload button, typed a DXF path with ctrl+a, clicked Import, changed L1 fabric to Silk, dragged L0 pressure from 1.00x to 2.00x, selected Walk cycle, and clicked speed 2.0x, loop, and play; captures are `assets/showcase/v18-live-*.png`. It is not a hardware-mouse, window-manager, or resizing test.

- **D-104 - Grading is proportional about each piece's bounds centre from one body chart.** `grading.rs` uses one table in centimetres (XS-XXL: bust, waist, hip, shoulder, back length) and derives a per-size `GradingRule` with deltas and two scale factors: X by bust ratio and Y by back-length ratio. This grades any pattern to any size and scales darts, pleats, tacks, pins, trims, and buttonholes with their piece, with no hand-authored grade points. Trade-off: no independent shoulder-slope, dart-tip, or per-point grading; the chart is one consistent reference set, not a regional standard. `grade_nest` lays copies along X with `@{size}` ids and remaps all references for display and export.
- **D-105 - Pleats gain explicit pitch and fold side with v1.8-compatible defaults.** `Pleat.spacing_mm` (0 = width pitch) sets the repeat distance and `fold_direction` (+1/-1 knife side, 0/box both sides) selects the fold side; the mesher reproduces the old offsets exactly when spacing is 0 and fold is 1. This makes pleat spacing and fold side editable without a new schema version. Trade-off: pleats are still construction folds with rest offsets/lifts/creases, not permanent press.
- **D-106 - Motion import returns named local joint tracks and retargets by name.** BVH hierarchy channels and ASCII FBX animation curves become a `MotionClip` of named local quaternion tracks plus optional translations; retime resamples at a chosen FPS and blend uses slerp on normalized joint-name matches. Retargeting maps names heuristically onto the generated 13-joint rig and adds a `RigClip`. Binary FBX and arbitrary skeletons are out of scope. Trade-off: imported clips drive rig export and timeline preview, not cloth simulation or imported avatars.
- **D-107 - Pattern export embeds the full pattern for exact round-trip.** SVG and DXF exports draw plain vector geometry for other tools and embed the complete `.muslin` pattern as metadata (SVG metadata element, DXF code 999 comments). Muslin import prefers metadata for exact curves, darts, pleats, and sewing; external files still use the ordinary geometry importer. Trade-off: full round-trip fidelity depends on the metadata, while the visible geometry omits sewing and dart/pleat semantic fields for non-Muslin tools.
- **D-108 - v1.9.0 UI uses the same Primer-in-egui approach and existing Octicons.** Grading table/nest, dart/pleat controls, and motion capture panel use Primer tokens in light/dark and existing Octicon SVGs, with no new icon fonts or emoji; headless `--ui-demo grading|dart-pleat|motion-import` screenshots were captured on llvmpipe at 1440 x 900. Trade-off: live interaction was verified by app tests and headless screenshots, not a physical hardware-mouse/window-manager session.

- **D-109 - The v2.0.0 AI workflow is an offline deterministic procedural generator plus contour tracer, not a neural model.** `generate.rs` parses simple garment intents with the existing rule-based grammar (garment type, sleeve length, neckline, fit, length, fabric), builds the parametric blocks, and runs the same sew/fit/retopo/UV/texture pipeline. Sketch input traces up to two clean closed contours as front and back, with single-contour mirroring kept. There is no cloud API, API key, runtime model download, LLM, or image model; docs state the prose and sketch limits plainly. Trade-off: it does not understand arbitrary prose, photos, or more than two sketch pieces, and the blocks remain simple approximations.
- **D-110 - Target-edge retopology uses seam-preserving uniform remesh feeding the linear Catmull-Clark quad step.** `retopologize_with_edge_length(result, target_edge_mm, uv_method)` adds an explicit output edge target, with `RetopoMesh.target_edge_mm` and `mean_edge_mm` reported and OBJ headers carrying both. The target is a goal, not a hard guarantee; seams and boundaries stay pinned, so the mean edge can land below target (measured 18.66 mm and 19.54 mm at a 25 mm target on the sample prompt workflow; T-shirt test 25 mm -> 21.268 mm and 40 mm -> 28.112 mm). Existing no-target retopo behavior is unchanged. Trade-off: the quad mesh is not field-aligned and has no guaranteed face count.
- **D-111 - UV overlap is checked with a real per-island triangle separating-axis test.** `uv_overlap_report(result, layout)` groups triangles by seam/boundary-cut island and tests island pairs, returning `overlap_free`, `overlapping_pairs`, `overlapping_islands`, and `checked_islands`. Touching along a shared edge or vertex is not overlap; a deliberately shifted island is detected. Panel and T-shirt layouts are overlap-free for seam-aware and shelf. Trade-off: checked layouts are automatic; there is still no manual UV seam editor.
- **D-112 - Fabric paint is baked from the actual UV layout and embedded per format.** `texture.rs` rasterises covered UV texels with a deterministic procedural pattern (plain, stripes, checks, denim twill) and encodes a real RGB PNG. Textured OBJ writes a sidecar `.mtl` with `map_Kd` plus `<stem>_texture.png`; textured retopo OBJ/MTL/PNG uses the quad mesh and its UVs; glTF/GLB embeds the PNG as an image bufferView and material `baseColorTexture` with `TEXCOORD_0`; ASCII FBX adds a texture block referencing `muslin_fabric_texture.png`. Legacy non-textured exports are unchanged. CLI/`GenerateOptions` default to 1024 px; MCP defaults to 512 px for faster calls. Trade-off: textures are procedural atlas paint limited to UV islands, not scans or neural textures; ASCII FBX remains unsupported by Blender.
- **D-113 - AI Studio is a separate editor view with real previews and a wgpu retopo overlay.** `ViewMode::Ai` (`--mode ai`) adds a worker-backed Generate garment action (synchronous in headless screenshots), eight pipeline step rows with real metrics, and per-step previews from actual generated data: vector pattern/seams, 3D simulation, real quad-edge overlay in the viewport, actual UV atlas with overlap badge, actual baked texture, and an export package action writing 11 files. `ClothFrame` carries an optional `RetopoOverlay` for the cyan quad-edge line overlay; normal Studio also gets a retopo toggle. Four 1440 x 900 screenshots (`v20-ai-*`, `v20-retopo-*`) were captured in Primer light/dark with existing Octicons only. Trade-off: live-window interaction was not retested in v2.0.0; tests and headless screenshots cover the UI.
- **D-114 - Main CI stays on `macos-15-intel` and tag v1.9.0 is not moved.** GitHub-hosted arm64 runners were starved, so main CI keeps the Intel macOS label that acquired runners reliably; the v1.9.0 tag keeps its original CI file (`macos-15`) and assets, and a one-line note was added to the v1.9.0 release notes and `docs/releases/v1.9.0.md`. Trade-off: release workflow still uses `macos-15` for the arm64 asset, which can need queue time.

## D-115: Pattern-level marking state with serde defaults (v2.1.0)

Notches, seam allowances, and the manual UV edit document are stored on `Pattern` as pattern-level fields (`notches`, `seam_allowances`, `uv_edit`) with `#[serde(default, skip_serializing_if = ...)]`. Schema stays `1`; older patterns load with empty markings and v2.1.0 patterns remain readable by the v2.1.0 tools. UV edit state is attached to the source mesh layout so seam vertex indices refer to the document's simulated mesh.

## D-116: Manual UV edits apply to the source mesh and return a full layout (v2.1.0)

`UvEditDocument::apply` returns the source-mesh `UvLayout` plus the overlap report. Split vertices keep per-corner UVs in `UvLayout.corner_uvs`, so a seam edge can split without duplicating the mesh. Island move/rotate/scale transform corner UVs inside an island; repack re-shelves islands with padding. Undo/redo is a bounded document snapshot stack saved with the pattern. The 2D atlas picks via `triangle_uvs` (corner UVs), not vertex UVs, which fixes picking after splits.

## D-117: Field-aligned retopology keeps target-edge mode and projects vertices onto the source (v2.1.0)

`RetopoMode::{TargetEdge, FieldAligned}` is selected by `--retopo-mode` (generate), `--mode` (retopologize and MCP `retopologize_mesh`), and the editor combo. Field mode builds a curvature-aligned direction field on the source, places seeds along the field, relaxes loops for `field_relax_iterations` rounds (default 2), and projects relaxed vertices onto the source cloth surface. Because of that projection, measured surface distance is about 1e-14 mm on fixed patterns and 0.000 mm on the generated dress; this is a construction property, not a claim of better fit, and is reported with that explanation. Target-edge mode remains the faster option and keeps its original metric values (field alignment is not reported for it).

## D-118: UV flatten rejects folded LSCM and clamps spikes (v2.1.0)

The seam-aware UV unwrap checks each LSCM island for flipped triangles (`has_flipped_triangle`); a folded solution is rejected and the island falls back to pattern projection. `clamp_uv_spikes` pulls outlier LSCM vertices toward the island median so atlases remain drawable and pickable. This fixed pre-existing broken atlas rendering (for example sleeves) without changing the seam-aware method or the overlap check.

## D-119: Notches are segment-parametric and seam allowance is piece-or-edge scoped (v2.1.0)

`NotchMark` references a piece and outline segment plus arc-length parameter `t` in [0,1], kind (single/double/v), depth in mm, and optional label, so a notch follows outline edits that preserve segment identity. Seam allowance is a piece-level millimetre value with optional per-edge overrides keyed by segment id; `0 mm` removes the rule. The 2D pattern draws the offset as a dashed outline and notches as slits/dots/labels; SVG/DXF export emits `muslin-seam-allowance` polylines and `muslin-notch` entities with matching metadata; simulation offsets the cut outline and treats matching notches as seam constraints.

## D-120: Export carries notch/seam-allowance data; import does not restore it yet (v2.1.0)

Pattern SVG/DXF export writes seam-allowance and notch geometry plus metadata. Pattern import still restores outlines, seams, internal lines, darts, and pleats; parsing the notch/seam-allowance metadata back is recorded as open work rather than claimed as supported. Release notes, ROADMAP, and MATRIX state this limit.

## D-121: Benchmarks and CI scope for v2.1.0

Measurements are taken on the build VM named in each file (`w8f40yayit`, 2 logical CPUs, Intel Xeon E-2386G, linux x86_64); no cross-machine or speedup claims are made. Field-aligned retopology is slower than target-edge on the same input and the benchmark says so. CI main stays on `macos-15-intel`; macOS arm64 and Windows x86_64 release assets are built by the release workflow and not run locally. Website repositories are untouched.


## Visual quality guide (2026-12-28)

The root `design.md` is the current agent-facing visual QA contract. The current Adobe Spectrum 2 token generator, shared desktop/web primitives, workbench and audit gate remain authoritative; this guide does not authorize a return to the legacy Primer styling described in older brand history.
