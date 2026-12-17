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

## Open items for Cudic

- Manually exercise the windowed app on a real desktop (Linux/macOS/Windows): orbit camera drag, timeline scrub/play, point dragging, modals, open/save dialogs, and keyboard shortcuts.
- Replace the legacy v0.1.0 cloth-on-rail files in `assets/brand/` with Meridian-mark exports, or remove them if nothing links to them.
- Set the GitHub repository social preview in repository settings if desired.
- Decide whether macOS release binaries should be signed/notarised and whether to ship a universal build in a later release.
- Revisit the default solver parameters, sleeve-cap seam mapping, and templates when real garment blocks and fabric calibration data are available.
- Add CLI `remove-seam`, `remove-internal-line`, piece deletion, and batch `avatar`/`render3d` support for full CLI/MCP/batch parity.
- Confirm the FBX SDK or converter strategy before v0.6; none is bundled in v0.2.0.
