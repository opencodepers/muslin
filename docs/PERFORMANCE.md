# Measured performance

This page records only measurements taken on this build machine. It is not a benchmark against other hardware and makes no cross-machine or speedup claims.

## v2.8.0 high-resolution drape measurements (2026-12-27, host `1ufca7ihya`)

- **VM/host:** `1ufca7ihya`, 4 logical CPUs, Intel(R) Xeon(R) E-2386G CPU @ 3.50GHz, linux x86_64.
- **Build:** `cargo build --release -p muslin-cli --locked`, Muslin 2.4.0, release profile.
- **Garment and method:** built-in T-shirt template on the avatar mannequin, cotton poplin, 60 steps, substeps 1, iterations 8. Baseline 25 mm spacing from `muslin bench --runs 3` (scene `tshirt_avatar_60`); both spacings from 3 fresh `muslin simulate examples/tshirt.muslin --avatar --steps 60 --spacing <25|18> --summary ...` processes, reading `timings_ms.simulation` and the child process peak RSS. Full data and exact commands: [benchmarks/v2.8.0-drape-resolution.md](benchmarks/v2.8.0-drape-resolution.md) and `.json`.

| Spacing | Steps | Particles | Triangles | Sim ms median | ms per step | Process peak RSS MiB | Stitch gap max mm |
| --- | ---: | ---: | ---: | ---: | ---: | --- | ---: |
| 25 mm | 60 | 1,410 | 2,518 | 114.2 | 1.90 | 15.09-15.25 | 1.042 |
| 18 mm | 60 | 2,637 | 4,861 | 215.6 | 3.59 | 14.98-15.19 | 3.225 |

Ratios 18 mm / 25 mm: particles x1.87, triangles x1.93, simulation time x1.89. The bench in-process run of the same 25 mm scene measured 126.4 ms wall median, 120.0 ms CPU median, 9.38 MiB peak RSS, hash `3ab2837072a18f9a`. Quality in this one scene: stitch gap max 1.042 -> 3.225 mm, mean 0.076 -> 0.115 mm; max stretch error 1.472 -> 1.413, mean 0.0233 -> 0.0362.

**Browser frame rate:** not measured. This VM is CPU-only and the browser WASM build was not timed. The native 18 mm step costs about 3.59 ms here; a 60 fps frame budget is 16.7 ms including WASM solver work and rendering. The finer resolution is not claimed to hold 60 fps in the browser. Not measured: browser WASM solver time, browser or GPU frame rate, hardware GPU, other garments or spacings, memory beyond process peak RSS.

## v2.1.0 measurements (2026-12-23, host `w8f40yayit`)

### Machine and build

- **VM/host:** `w8f40yayit`, 2 logical CPUs, Intel(R) Xeon(R) E-2386G CPU @ 3.50GHz, linux x86_64.
- **Build:** `cargo build --release --locked -p muslin-cli -p muslin-app`, version 2.1.0, `--release` profile.
- **Method:** release CLI `target/release/muslin 2.1.0`. Fixed scenes: `muslin bench --runs 5 --json docs/benchmarks/v2.1.0.json --markdown docs/benchmarks/v2.1.0.md` (one process, per-scene median). Workflows: 5 runs each with prompt `"long sleeve wrap dress, relaxed fit, knee length, denim"`, lean flags `--steps 40 --spacing 40 --fit-iterations 0 --retopo-edge 25 --texture-pattern denim_twill --texture-size 512`, field-aligned vs target-edge; fixed patterns `tshirt`, `panel`, `ensemble` via `retopologize --target-edge-mm 25` (3 runs each); editing commands 10 runs (markings) or 5 runs (`uv-edit`). Process wall time includes startup; reported total is CLI JSON `total_ms`.
- **Full data:** `docs/benchmarks/v2.1.0.json`, `docs/benchmarks/v2.1.0-workflows.json` and their `.md` renderings. No speedup is claimed: the solver is unchanged in v2.1.0.

### Workflow: field-aligned vs target-edge retopology (same VM, 5 runs)

| Workflow | Retopo mode | Wall median ms | Wall range ms | Reported total median ms | Quads | Quad ratio | Loop count | Boundary edges | Mean edge mm | Surface distance mean / max mm | Field alignment deg | UV islands | Overlap-free |
| --- | --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | --- | ---: | ---: | --- |
| `generate` lean | `field_aligned` | 1,810.0 | 1,794.8-1,828.0 | 1,805.6 | 4,575 | 1.0000 | 898 | 526 | 18.736 | 0.000e+00 / 0.000e+00 | 23.80 | 4 | true |
| `generate` lean | `target_edge` | 948.1 | 899.4-1,496.8 | 944.0 | 4,575 | 1.0000 | 898 | 526 | 18.659 | 8.340e-01 / 1.217e+01 | n/a | 4 | true |

### Fixed pattern retopology (target edge 25 mm, 3 runs each)

| Template | Mode | Wall median ms | Quad ratio | Quads | Loop count | Boundary edges | Mean edge mm | Surface distance mean / max mm | Field alignment deg |
| --- | --- | ---: | ---: | ---: | ---: | ---: | ---: | --- | ---: |
| tshirt | field-aligned | 273.3 | 1.0000 | 2,313 | 475 | 342 | 19.781 | 1.468e-14 / 2.384e-13 | 23.76 |
| tshirt | target-edge | 106.5 | 1.0000 | 2,313 | 475 | 342 | 19.826 | 1.772e-01 / 1.019e+01 | n/a |
| panel | field-aligned | 31.0 | 1.0000 | 432 | 96 | 92 | 40.256 | 2.486e-14 / 2.392e-13 | 23.12 |
| panel | target-edge | 14.1 | 1.0000 | 432 | 96 | 92 | 40.531 | 2.172e-14 / 2.408e-13 | n/a |
| ensemble | field-aligned | 582.0 | 1.0000 | 2,946 | 607 | 444 | 22.092 | 1.306e-14 / 2.372e-13 | 23.72 |
| ensemble | target-edge | 250.5 | 1.0000 | 2,946 | 607 | 444 | 22.013 | 7.756e-01 / 1.143e+01 | n/a |

### Editing commands (release CLI)

| Command | Runs | Wall median ms | Wall range ms |
| --- | ---: | ---: | ---: |
| `add-notch` | 10 | 3.0 | 2.9-3.5 |
| `set-seam-allowance` | 10 | 3.0 | 2.9-4.1 |
| `uv-edit` (islands; also re-simulates the pattern) | 5 | 34.0 | 33.8-34.3 |

Surface distance is the distance from final retopo vertices to the source cloth surface. Field-aligned relaxation projects vertices onto the source surface, so measured distance is about zero (`1e-14` mm on fixed patterns, `0.000` mm on the generated dress); this is a property of the construction, not a fit-quality score. Target-edge keeps non-zero distance and does not report field alignment. Field-aligned is slower than target-edge on the same input because it builds and relaxes the curvature field; no speedup is claimed.

### Fixed benchmark scenes (v2.1.0, 5 runs)

| Scene | Steps | Particles | Wall ms (median) | CPU ms (median) | Peak RSS MiB |
| --- | ---: | ---: | ---: | ---: | ---: |
| tshirt_avatar_60 | 60 | 1410 | 141.0 | 140.0 | 9.4 |
| layered_outfit_avatar_40 | 40 | 1644 | 109.3 | 110.0 | 9.8 |
| ensemble_trims_avatar_60 | 60 | 1282 | 419.2 | 420.0 | 9.9 |
| stack_three_layer_flat_60 | 60 | 810 | 45.1 | 50.0 | 9.9 |
| pressure_layers_1 | 45 | 772 | 51.1 | 50.0 | 9.9 |
| pressure_layers_2 | 45 | 1544 | 110.2 | 110.0 | 10.0 |
| pressure_layers_3 | 45 | 2316 | 153.8 | 150.0 | 10.8 |
| motion_still_45 | 45 | 585 | 35.4 | 40.0 | 10.8 |
| motion_walk_45 | 45 | 585 | 36.7 | 40.0 | 10.8 |
| motion_turn_45 | 45 | 585 | 40.1 | 40.0 | 10.8 |

## v2.0.0 measurements (2026-12-22, host `k11fifbu5e`)

### Machine and build

- **VM/host:** `k11fifbu5e`, 2 logical CPUs, AMD Ryzen 7 3800X 8-Core Processor, linux x86_64.
- **Build:** `cargo build --release --locked -p muslin-cli -p muslin-app`, version 2.0.0, `--release` profile.
- **Method:** release CLI `target/release/muslin 2.0.0` for the workflow rows; process wall time around the process (includes startup) and the CLI JSON `total_ms`; 10 runs for the lean workflows and 3 runs for the default-scale workflows. Fixed scenes: `target/release/muslin bench --runs 5 --json docs/benchmarks/v2.0.0.json --markdown docs/benchmarks/v2.0.0.md` in one process (per-scene median of 5 runs, deterministic hash per scene, wall/CPU time, peak RSS). Raw workflow runs are in `docs/benchmarks/v2.0.0-workflows.json`/`.md`; fixed-scene data is in `docs/benchmarks/v2.0.0.json`/`.md`.
- **Prompt:** `"long sleeve wrap dress, relaxed fit, knee length, denim"`. Default flags are 110 steps, 30 mm spacing, 2 fit retries, target edge 25 mm, texture 1024 px. Lean flags are `--steps 40 --spacing 40 --fit-iterations 0 --retopo-edge 25 --texture-size 512`. Sketch runs use `examples/sketch-front-back.svg` (two closed contours, 2 pieces). All measured runs reported quad coverage 1.0 and zero leftover triangles.

### AI workflow timings (same VM)

| Workflow | Runs | Wall ms median | Wall range ms | Reported total ms median | Quads | Mean quad edge mm (target 25) | UV islands | Overlap-free | Texture PNG bytes |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | --- | ---: |
| `generate` lean, `--texture-pattern denim_twill` | 10 | 787.5 | 782.5-812.3 | 782.3 | 4,575 | 18.66 | 4 | true | 787,072 |
| `generate` default, `--texture-pattern denim_twill` | 3 | 5,399.2 | 5,389.4-5,409.6 | 5,393.9 | 3,942 | 19.54 | 4 | true | 3,147,060 |
| `generate-sketch` lean, `--texture-pattern checks` | 10 | 110.8 | 110.0-139.4 | 106.0 | 1,290 | 24.17 | 2 | true | 787,072 |
| `generate-sketch` default, `--texture-pattern stripes` | 3 | 688.2 | 687.4-688.5 | 682.4 | 1,386 | 22.12 | 2 | true | 3,147,060 |

Lean/default prompt workflows produce 4 pieces (`front`, `back`, `sleeve_right`, `sleeve_left`); sketch workflows produce 2 pieces (`front`, `back`) with `front_back_sheet: true`, `back_proposed: false`, `piece_count: 2`, width 280 mm, height 560 mm. Texture rows are 512 x 512 or 1024 x 1024 PNGs. The target edge is a goal, not a hard guarantee: mean quad edge landed below the 25 mm target on every measured run. No speedup is claimed; v2.0.0 does not change the solver, and differences from the v1.9.0 run on the same VM are run-to-run variation.

### Fixed benchmark scenes (v2.0.0, 5 runs)

Machine: `k11fifbu5e` · 2 logical CPUs · AMD Ryzen 7 3800X 8-Core Processor · linux x86_64 · Muslin 2.0.0

| Scene | Steps | Particles | Wall ms (median) | CPU ms (median) | Peak RSS MiB |
| --- | ---: | ---: | ---: | ---: | ---: |
| tshirt_avatar_60 | 60 | 1410 | 178.1 | 180.0 | 9.3 |
| layered_outfit_avatar_40 | 40 | 1644 | 141.0 | 140.0 | 9.4 |
| ensemble_trims_avatar_60 | 60 | 1282 | 600.1 | 600.0 | 9.4 |
| stack_three_layer_flat_60 | 60 | 810 | 61.3 | 60.0 | 9.4 |
| pressure_layers_1 | 45 | 772 | 72.8 | 70.0 | 9.4 |
| pressure_layers_2 | 45 | 1544 | 147.2 | 150.0 | 9.8 |
| pressure_layers_3 | 45 | 2316 | 220.2 | 220.0 | 10.6 |
| motion_still_45 | 45 | 585 | 53.1 | 50.0 | 10.6 |
| motion_walk_45 | 45 | 585 | 52.7 | 50.0 | 10.6 |
| motion_turn_45 | 45 | 585 | 53.8 | 50.0 | 10.6 |

The four v1.7 reference hashes are unchanged (`tshirt_avatar_60` `3ab2837072a18f9a`, `layered_outfit_avatar_40` `70f381628236a3d7`, `ensemble_trims_avatar_60` `2ece042284727d65`, `stack_three_layer_flat_60` `e97757c3dc0e5c79`). Hardware GPU rendering is unmeasured; screenshots used llvmpipe CPU Vulkan. Live-window interactive behavior was not retested in v2.0.0.




## v1.8.0 measurements (2026-12-22)

### Machine and build

- **Date:** 2026-12-22.
- **VM/host:** `k11fifbu5e`, 2 logical CPUs, AMD Ryzen 7 3800X 8-Core Processor, linux x86_64, 3.8 GiB RAM class container.
- **Build:** `cargo build --release --locked --workspace`, version 1.8.0, `--release` profile.
- **Method:** `target/release/muslin bench --runs 5 --json docs/benchmarks/v1.8.0.json --markdown docs/benchmarks/v1.8.0.md` in one process. Wall time: `Instant`. CPU time: Linux `/proc/self/stat` utime+stime clock ticks (100 Hz ticks, so values are quantized; falls back to wall time when unavailable). Memory: Linux `/proc/self/status` VmHWM (process peak resident set size high-water mark; non-decreasing within one process). Per-scene median of 5 runs; deterministic hash per scene.
- **Not a cross-machine benchmark.** The v1.7.0 results in this file were measured on a different host (`rqsekr2v1k`) and are not used here for a speed claim. Hardware GPU performance is unmeasured (CPU only); no competitor comparison is made.

### Results (10 fixed scenes, 5 runs)

Machine: `k11fifbu5e` · 2 logical CPUs · AMD Ryzen 7 3800X 8-Core Processor · linux x86_64 · Muslin 1.8.0

| Scene | Steps | Particles | Wall ms (median) | CPU ms (median) | Peak RSS MiB |
| --- | ---: | ---: | ---: | ---: | ---: |
| tshirt_avatar_60 | 60 | 1410 | 177.8 | 180.0 | 8.6 |
| layered_outfit_avatar_40 | 40 | 1644 | 140.7 | 140.0 | 8.8 |
| ensemble_trims_avatar_60 | 60 | 1282 | 596.8 | 600.0 | 8.9 |
| stack_three_layer_flat_60 | 60 | 810 | 61.2 | 60.0 | 8.9 |
| pressure_layers_1 | 45 | 772 | 72.7 | 70.0 | 8.9 |
| pressure_layers_2 | 45 | 1544 | 146.9 | 150.0 | 9.0 |
| pressure_layers_3 | 45 | 2316 | 218.0 | 220.0 | 10.0 |
| motion_still_45 | 45 | 585 | 52.4 | 50.0 | 10.0 |
| motion_walk_45 | 45 | 585 | 52.4 | 50.0 | 10.0 |
| motion_turn_45 | 45 | 585 | 52.9 | 50.0 | 10.0 |

Raw per-run arrays, triangle counts, and hashes are in `docs/benchmarks/v1.8.0.json`.

### Measured cost of layered garments with pressure (same host and fixed scene)

The three `pressure_layers_*` scenes build 1, 2, or 3 sewn duplicated T-shirt layers from the same geometry, with pressure 12 Pa and 45 steps; layer settings are cotton poplin 1.0x, wool 1.5x, and denim 2.0x.

| Layers | Particles | Wall ms (median) | Difference vs single layer |
| ---: | ---: | ---: | ---: |
| 1 | 772 | 72.7 | baseline |
| 2 | 1544 | 146.9 | +74.2 ms (2.02x) |
| 3 | 2316 | 218.0 | +145.3 ms (3.00x) |

### Measured cost of body motion (same host)

Fixed scenes at 45 steps, 585 particles: `motion_still_45` 52.4 ms, `motion_walk_45` 52.4 ms, `motion_turn_45` 52.9 ms wall median (5 runs each). In a separate release CLI run on the same host (45 steps, spacing 40, substeps 1, iterations 8, avatar, frames every 15 steps), captured frames are steps 0, 15, 30, 45 and motion runs over steps 1..=45 for one cycle: still 0.53 mm max stitch gap, walk 0.65 mm (peak centroid displacement 1.48 mm), turn 3.80 mm (peak centroid displacement 6.67 mm); mean stitch gaps 0.045 mm, 0.044 mm, and 0.209 mm. Single-run simulation local times were still 53.10 ms, walk 52.94 ms, turn 53.52 ms.

### Self-collision broad phase before/after (same host and fixed scene)

The legacy `HashMap` grid was temporarily restored from the same tree and measured on the same VM in release builds against the compact packed-key spatial hash. On the fixed `pressure_layers_3` scene (3 layers, 12 Pa, 45 steps, 2316 particles): legacy 223.5 ms wall median (3 runs) vs compact spatial hash 218.0 ms wall median (5 runs), a difference of -5.5 ms (-2.5%). All four v1.7 reference scene hashes are unchanged: `tshirt_avatar_60` `3ab2837072a18f9a`, `layered_outfit_avatar_40` `70f381628236a3d7`, `ensemble_trims_avatar_60` `2ece042284727d65`, `stack_three_layer_flat_60` `e97757c3dc0e5c79`.

### Pattern import time (same host)

Release CLI `muslin import-pattern <file> --json`, median of 10 runs on `k11fifbu5e`: SVG `examples/patterns/muslin_sample_tee.svg` 0.069 ms reported import time (range 0.062–0.088 ms), process wall median 1.70 ms; DXF `examples/patterns/muslin_sample_tee.dxf` 0.048 ms reported import time (range 0.045–0.081 ms), process wall median 1.48 ms. Both files import 2 pieces, 1 hole, 2 grain lines, and 2 sewing relations. No competitor comparison is made.

### UI live check

The new Pattern, Layer stack, and playback controls were driven in a real 1440 x 900 X window using Xvfb and xdotool pointer/keyboard events on host `k11fifbu5e` (llvmpipe Vulkan, release editor); captures are in `assets/showcase/v18-live-*.png` and the procedure is recorded in `docs/releases/v1.8.0.md`. This is a functional live-window check, not a hardware-mouse or window-manager test.

## v1.7.0 measurements (2026-12-22)

### Machine and build

- **Date:** 2026-12-22.
- **VM/host:** `rqsekr2v1k`, 2 logical CPUs, AMD Ryzen 7 3800X 8-Core Processor, linux x86_64, 3.8 GiB RAM class container.
- **Build:** `cargo build --release -p muslin-app -p muslin-cli`, version 1.7.0, `--release` profile.
- **Method:** `muslin bench --runs 3 --json docs/benchmarks/v1.7.0.json --markdown docs/benchmarks/v1.7.0.md` in one process. Wall time: `Instant`. CPU time: Linux `/proc/self/stat` utime+stime clock ticks (100 Hz ticks, so values are quantized; falls back to wall time when unavailable). Memory: Linux `/proc/self/status` VmHWM (process peak resident set size high-water mark; non-decreasing within one process, so the per-scene value is the high-water mark reached by that point in the run). Per-scene median of 3 runs; deterministic hash per scene.
- **Not a cross-machine benchmark.** Hardware GPU performance is unmeasured (CPU only); no competitor comparison is made.

### Results

Machine: `rqsekr2v1k` · 2 logical CPUs · AMD Ryzen 7 3800X 8-Core Processor · linux x86_64 · Muslin 1.7.0

| Scene | Steps | Particles | Wall ms (median) | CPU ms (median) | Peak RSS MiB |
| --- | ---: | ---: | ---: | ---: | ---: |
| tshirt_avatar_60 | 60 | 1410 | 181.4 | 180.0 | 8.3 |
| layered_outfit_avatar_40 | 40 | 1644 | 152.6 | 150.0 | 8.5 |
| ensemble_trims_avatar_60 | 60 | 1282 | 612.0 | 610.0 | 8.5 |
| stack_three_layer_flat_60 | 60 | 810 | 62.0 | 60.0 | 8.5 |

Runs per scene: 3. Raw per-run arrays, triangle counts, and hashes are in `docs/benchmarks/v1.7.0.json`.

### Measured cost of rigid trims and per-tooth zipper (before/after, same VM and scene)

| Build | Scene | Wall ms (median) | CPU ms (median) | Peak RSS MiB |
| --- | --- | ---: | ---: | ---: |
| v1.6.0 (same host `rqsekr2v1k`, v1.6.0 run) | ensemble_trims_avatar_60 | 450.7 | 450.0 | 8.8 |
| v1.7.0 (this run) | ensemble_trims_avatar_60 | 612.0 | 610.0 | 8.5 |
| Difference | ensemble_trims_avatar_60 | +161.3 (+35.8%) | +160.0 (+35.6%) | -0.3 |

The v1.6.0 450.7 ms number is the earlier v1.6.0 measurement on the same VM (`docs/benchmarks/v1.6.0.json`), not a same-process A/B rerun; treat the delta as the measured cost on this host and scene with that caveat. The v1.7.0 `ensemble_trims_avatar_60` scene now includes 6 rigid trim bodies (button, slider, and pull bodies), 89 zipper teeth, and per-step body collision/friction and cloth push-out, in addition to the v1.6.0 ensemble geometry. No competitor or speedup claim is made.

## v1.6.0 measurements (2026-12-22)

### Machine and build

- **Date:** 2026-12-22.
- **VM/host:** `rqsekr2v1k`, 2 logical CPUs, AMD Ryzen 7 3800X 8-Core Processor, linux x86_64, 3.8 GiB RAM class container.
- **Build:** `cargo build --release --locked -p muslin-cli`, version 1.6.0, `--release` profile.
- **Method:** `muslin bench --runs 3 --json docs/benchmarks/v1.6.0.json --markdown docs/benchmarks/v1.6.0.md` in one process. Wall time: `Instant`. CPU time: Linux `/proc/self/stat` utime+stime clock ticks (100 Hz ticks, so values are quantized; falls back to wall time when unavailable). Memory: Linux `/proc/self/status` VmHWM (process peak resident set size high-water mark; non-decreasing within one process, so the per-scene value is the high-water mark reached by that point in the run). Per-scene median of 3 runs; deterministic hash per scene.
- **Not a cross-machine benchmark.** Hardware GPU performance is unmeasured (CPU only); no competitor comparison is made.

### Results

Machine: `rqsekr2v1k` · 2 logical CPUs · AMD Ryzen 7 3800X 8-Core Processor · linux x86_64 · Muslin 1.6.0

| Scene | Steps | Particles | Wall ms (median) | CPU ms (median) | Peak RSS MiB |
| --- | ---: | ---: | ---: | ---: | ---: |
| tshirt_avatar_60 | 60 | 1410 | 175.9 | 170.0 | 8.4 |
| layered_outfit_avatar_40 | 40 | 1644 | 140.4 | 140.0 | 8.6 |
| ensemble_trims_avatar_60 | 60 | 1282 | 450.7 | 450.0 | 8.8 |
| stack_three_layer_flat_60 | 60 | 810 | 61.3 | 60.0 | 8.8 |

Runs per scene: 3. Overall peak RSS high-water mark recorded in the JSON: 8.78125 MiB. Raw per-run arrays, triangle counts, and hashes are in `docs/benchmarks/v1.6.0.json`.

### Interpretation

- `ensemble_trims_avatar_60` includes the ensemble sleeve, pleats, trims, buttonholes, fastened buttons, and zipper; it is the slowest scene on this host.
- CPU medians are quantized by the 100 Hz tick source (for example 450.0 ms); wall medians are not.
- Peak RSS is a high-water mark for the process, not isolated per-scene allocation; the near-identical values (8.4-8.8 MiB) reflect that.

## v1.5.0 measurements (2026-12-22)

### Machine and build

- **Date:** 2026-12-22.
- **Host:** `rqsekr2v1k`, 2 vCPUs (AMD Ryzen 7 3800X 8-Core Processor), 3.8 GiB RAM, Linux container.
- **Build:** `cargo build --release --locked -p muslin-cli`, version 1.5.0, `--release` profile.
- **Method:** 5 runs per workload via the release `muslin` binary, wall time measured with Python `time.perf_counter` around each process, CPU time from `getrusage(RUSAGE_CHILDREN)`; medians reported. Single process at a time; no other build jobs running.
- **Not a cross-machine benchmark.** Hardware GPU performance is unmeasured (CPU only).

### Results

| Workload | Median wall | Median CPU | Notes |
| --- | ---: | ---: | --- |
| Ensemble on avatar: 4 pieces, 6 pleats, 3 trims, 140 steps, spacing 24, substeps 2, iterations 10, shirt linen / skirt denim | 1444.0 ms | 1443.6 ms | Runs: 1463.7, 1444.0, 1443.1, 1446.8, 1440.4 ms; 2192 particles, 3968 cloth triangles |
| Same ensemble with `trims: []` (no trim geometry or bindings) | 1439.1 ms | 1438.8 ms | Runs: 1436.7, 1437.8, 1439.5, 1439.1, 1446.9 ms; trim cost is about 5 ms (0.3%) on this workload |
| Ensemble on avatar, 60 steps, spacing 32, substeps 2, iterations 8, 3 trims | 263.7 ms | 263.5 ms | Runs: 263.6, 263.3, 264.1, 263.7, 264.0 ms |
| T-shirt on avatar, 60 steps, spacing 25, substeps 1, iterations 8 (`examples/tshirt.muslin`, v1.4 workload reference) | 177.5 ms | 177.2 ms | Runs: 176.9, 176.9, 177.5, 180.8, 181.9 ms; differs from the v1.4.0 table because that table ran on host `bmbp3lu6s4` |

### Interpretation

- Trim binding, mesh generation, and per-frame evaluation add about 5 ms to the 140-step ensemble workload on this host; the cloth solver dominates.
- The ensemble workload includes 6 pleats (2 box, 4 knife with count 2), 2 waist tacks, 6 sewing relations, and 3 trims (zipper, buttons, piping). The cloth/pleat solve is the same in both rows; only the trim list differs.
- No speedup over v1.4.0 is claimed on this host; the T-shirt row is a same-host reference, not a before/after pair (v1.4 numbers were measured on a different VM).

## v1.4.0 measurements (2026-12-21)

### Machine and build

- **Date:** 2026-12-21
- **Machine:** Freebuff cloud VM, host `bmbp3lu6s4`
- **CPU (as exposed):** 2 vCPUs on an Intel Xeon E-2386G CPU
- **RAM:** 3.8 GiB total
- **Toolchain:** rustc 1.100.1 (20ddd0171 2026-11-25)
- **Build:** release profile (`cargo build --release --locked -p muslin-cli -p muslin-app`)
- **Graphics adapter:** llvmpipe (LLVM 17.0.6, 256 bits) (Vulkan, Cpu) via Mesa lavapipe; no hardware GPU is exposed.

New in v1.4.0: solver self-collision reuses scratch buffers (`SelfCollisionScratch`), `PairSet` uses an FNV `GridHasher`, contacts reject on squared distance and on the max-target bound before hash lookups, and ellipsoid/capsule collider rejection skips `sqrt`. The baseline binary was built from the same v1.4.0 tree with the old collision hot path (`/tmp/muslin-before`); both ran the same workloads and options.

### Workloads and commands

```sh
# Workloads: /tmp/v14/tshirt.muslin (T-shirt template) and /tmp/v14/layered.muslin (layered outfit).
# 5 runs per binary; wall and CPU time with /usr/bin/time; medians reported.
./target/release/muslin simulate /tmp/v14/tshirt.muslin --avatar --steps 60 --spacing 25 \
  --substeps 1 --iterations 8 --save-result /tmp/v14/out.json
./target/release/muslin simulate /tmp/v14/layered.muslin --avatar --steps 40 --spacing 35 \
  --save-result /tmp/v14/out.json
./target/release/muslin simulate /tmp/v14/tshirt.muslin --steps 120 --spacing 25 \
  --save-result /tmp/v14/out.json
./target/release/muslin simulate /tmp/v14/layered.muslin --avatar --steps 60 --spacing 25 \
  --save-result /tmp/v14/out.json
```

### Results (median of 5 runs, release profile, host `bmbp3lu6s4`)

| Workload | Before wall / CPU | After wall / CPU | Speedup (wall) |
| --- | ---: | ---: | ---: |
| T-shirt on avatar, 60 steps, spacing 25, substeps 1, iterations 8 | 125.3 ms / 125.1 ms | 116.9 ms / 116.8 ms | 1.07x |
| Layered outfit on avatar, 40 steps, spacing 35 | 98.2 ms / 98.0 ms | 88.4 ms / 88.2 ms | 1.11x |
| Flat T-shirt, 120 steps, spacing 25 | 135.2 ms / 135.0 ms | 129.2 ms / 129.0 ms | 1.05x |
| Layered outfit on avatar, 60 steps, spacing 25 | 276.3 ms / 276.1 ms | 245.8 ms / 245.6 ms | 1.12x |

A bucket-reuse variant of the grid clear was measured and reverted because it was much slower than `scratch.grid.clear()`. These numbers are local timings on the named machine, not a cross-machine benchmark; a different CPU or build will differ.

### What this does not measure

- Memory use, peak allocation, startup time, or GPU rendering.
- Other CPUs, operating systems, Rust versions, or debug builds.
- Larger patterns, finer spacing, or collision-heavy scenes beyond the four workloads above.

## v1.3.0 measurements (2026-12-21)

### Machine and build

- **Date:** 2026-12-21
- **Machine:** Freebuff cloud VM, host `67qoucsytw` (same host as v1.1.0 and v1.2.0)
- **CPU (as exposed):** 2 vCPUs on an Intel Xeon E-2386G CPU @ 3.50 GHz (`lscpu` model name)
- **RAM:** 3.8 GiB total (`MemTotal` 4,004,696 kB)
- **OS / kernel:** Ubuntu 24.04.5 LTS, Linux 7.0.0-38-generic x86_64
- **Toolchain:** rustc 1.100.1 (20ddd0171 2026-11-25)
- **Build:** release profile (`cargo build --release --locked -p muslin-cli -p muslin-app`; workspace `[profile.release] lto = "thin"`, `codegen-units = 1`, `strip = true`)
- **Graphics adapter:** llvmpipe (LLVM 17.0.6, 256 bits) (Vulkan, Cpu) via Mesa lavapipe; no hardware GPU is exposed. Retopology and CLI simulation are CPU-only; the core-loop script includes headless editor screenshots on llvmpipe.

New in v1.3.0: full darts, all-quad retopology with a quad budget, explicit sewing/pin/tack release timing with timeline markers, and OBJ `.mtl` sidecars with generated diffuse/roughness PNG maps. All numbers below were measured on the final release build on 2026-12-21; no speedup is claimed against earlier releases.

### Workloads and commands

```sh
# Three runs each; wall time with date +%s%N around the whole process.
./target/release/muslin new /tmp/muslin-v13-perf/tshirt.muslin --template tshirt --name "V13 perf tee"
./target/release/muslin simulate /tmp/muslin-v13-perf/tshirt.muslin --avatar --steps 20 \
  --spacing 60 --substeps 1 --iterations 6 --save-result /tmp/muslin-v13-perf/result.json

# All-quad retopo, default (1353 quads from 451 source triangles) and with --retopo-quads 600.
./target/release/muslin export /tmp/muslin-v13-perf/result.json --obj-retopo /tmp/muslin-v13-perf/out-def-$i.obj
./target/release/muslin export /tmp/muslin-v13-perf/result.json --obj-retopo /tmp/muslin-v13-perf/out-600-$i.obj --retopo-quads 600

# Dart scene: same T-shirt with a full dart on the front piece (apex -240,140; legs -262,330 / -218,330).
./target/release/muslin new /tmp/muslin-v13-perf/dart.muslin --template tshirt --name "V13 perf dart"
./target/release/muslin add-dart /tmp/muslin-v13-perf/dart.muslin --piece front --id perf-dart \
  --apex=-240,140 --leg-a=-262,330 --leg-b=-218,330
./target/release/muslin simulate /tmp/muslin-v13-perf/dart.muslin --avatar --steps 20 \
  --spacing 60 --substeps 1 --iterations 6 --save-result /tmp/muslin-v13-perf/dart-result-$i.json
# Baseline without the dart uses the same simulate flags on tshirt.muslin.

bash scripts/core-loop.sh /tmp/muslin-v13-perf/loop-$i
```

Each CLI run includes process startup, simulation or export, and file writing. The core-loop script runs the full CLI/batch/editor loop with 8 editor screenshots and 2 renders on llvmpipe.

### Results

| Workload | Median | Runs |
| --- | ---: | --- |
| `muslin export --obj-retopo` (all-quad, 1,353 quads, 1,482 vertices) | 6 ms | 5, 6, 8 ms |
| `muslin export --obj-retopo --retopo-quads 600` (600 quads, 712 vertices) | 25 ms | 29, 24, 25 ms |
| `muslin simulate` T-shirt with a full dart (20 steps, 60 mm, 1 substep, 6 iterations) | 9 ms | 9, 9, 10 ms |
| `muslin simulate` baseline T-shirt, no dart (same flags) | 9 ms | 9, 9, 9 ms |
| `scripts/core-loop.sh` (full loop, 8 editor screenshots, 2 renders) | 9665 ms | 9739, 9650, 9665 ms |

The v1.2.0 core-loop median was 9653 ms on the same host; the difference is recorded as standalone numbers, not a speedup or regression claim. The dart and baseline simulation medians are equal at millisecond resolution; this run does not claim a dart timing difference.

### Showcase images generated for v1.3.0

All five are headless real-UI captures (`muslin-editor --screenshot`, 1600 x 1000, llvmpipe) at release build `1.3.0`, inspected after capture. The sewing timing capture was re-run with `--steps 12` so the full timeline range is present; the timeline marker capture uses 3D mode because the timeline panel is drawn above the status bar there. The export capture was re-run after moving the Quad budget field into the Export modal and fixing the Retopo destination extension.

| Asset | Size (bytes) | Dimensions | Source / command summary |
| --- | ---: | --- | --- |
| `assets/showcase/v13-dart-light.png` | 389,288 | 1600 x 1000 | Headless `--mode 2d --ui-demo dart --theme light --steps 4` |
| `assets/showcase/v13-dart-dark.png` | 412,983 | 1600 x 1000 | Headless `--mode 2d --ui-demo dart --theme dark --steps 4` |
| `assets/showcase/v13-sewing-timing-dark.png` | 457,806 | 1600 x 1000 | Headless `--mode 2d --ui-demo sewing-timing --theme dark --steps 12` |
| `assets/showcase/v13-timeline-markers-dark.png` | 622,031 | 1600 x 1000 | Headless `--mode 3d --ui-demo sewing-timing --theme dark --steps 12` (timeline cue ticks visible; frame readout shows cue count) |
| `assets/showcase/v13-export-retopo-light.png` | 493,490 | 1600 x 1000 | Headless `--mode 3d --ui-demo export-retopo --theme light --steps 6` |

### What this does not measure

- Windowed frame rate, live pointer interaction (including the new dart apex/leg handles and timing/intake fields), keyboard shortcuts, modal clicks, and window resizing were not measured or manually tested; v1.2.0 Xvfb captures remain the windowed rendering check for the Primer theme. Timeline cue markers are verified in the headless 3D capture and by code path, not by pointer clicking in a live window.
- Hardware GPU rendering is unmeasured; every run here is CPU-only (llvmpipe where rendering is involved).
- No speedup is claimed against v1.1.0 or v1.2.0.

## v1.2.0 measurements (2026-12-20)

### Machine and build

- **Date:** 2026-12-20
- **Machine:** Freebuff cloud VM, host `67qoucsytw` (same host as v1.1.0)
- **CPU (as exposed):** 2 vCPUs on an Intel Xeon E-2386G CPU @ 3.50 GHz (`lscpu` model name)
- **RAM:** 3.8 GiB total (`MemTotal` 4,004,696 kB)
- **OS / kernel:** Ubuntu 24.04.5 LTS, Linux 7.0.0-38-generic x86_64
- **Toolchain:** rustc 1.100.1 (20ddd0171 2026-11-25)
- **Build:** release profile (`cargo build --release --locked -p muslin-cli -p muslin-app`; workspace `[profile.release] lto = "thin"`, `codegen-units = 1`, `strip = true`)
- **Graphics adapter:** llvmpipe (LLVM 17.0.6, 256 bits) (Vulkan, Cpu) via Mesa lavapipe; no hardware GPU is exposed
- **Display:** headless `--screenshot` path for timings; a real Xvfb virtual display (1440 x 900) for the windowed captures

v1.2.0 changes the UI layer only. The host is the same as v1.1.0, so these are standalone numbers from this build; no speedup is claimed, and the small differences from v1.1.0 are within run-to-run variation.

### Workloads and commands

```sh
# Three runs each; wall time with date +%s%N around the whole process.
./target/release/muslin-editor --screenshot /tmp/perf-light-$i.png --theme light \
  --width 1600 --height 1000 --ui-demo studio
./target/release/muslin-editor --screenshot /tmp/perf-dark-$i.png --theme dark \
  --width 1600 --height 1000 --ui-demo studio
bash scripts/core-loop.sh /tmp/muslin-core-loop/perf-$i
```

Each screenshot run includes the default headless simulation before the UI, egui layout with the Primer widgets and Octicon texture cache, offscreen wgpu rendering, and PNG encoding. The core-loop script runs the full CLI/batch/editor loop with 8 editor screenshots and 2 renders.

### Results

| Workload | Median | Runs |
| --- | ---: | --- |
| `muslin-editor --screenshot` 1600 x 1000, studio, `--theme light` | 1470 ms | 1450, 1478, 1470 ms |
| `muslin-editor --screenshot` 1600 x 1000, studio, `--theme dark` | 1512 ms | 1512, 1495, 1532 ms |
| `scripts/core-loop.sh` (full loop, 8 editor screenshots, 2 renders) | 9653 ms | 9755, 9653, 9600 ms |

### Xvfb window captures for v1.2.0

The cloud VM had no running display server, so earlier releases only used the offscreen screenshot path. For v1.2.0 a real window was opened on a virtual X11 display and captured in both themes.

- The VM's packaged `Xvfb` looks for `/usr/bin/xkbcomp`, which is not present at that path in this sysroot. A copy at `/tmp/Xvfb` was binary-patched to use `/tmp/bin/xkbcomp` instead, with `xkbcomp` copied there from the sysroot.
- Virtual display: `Xvfb :98 -screen 0 1440x900x24 -nolisten tcp -xkbdir $SYS/usr/share/X11/xkb` (a private display number; no other processes were touched).
- Environment: `DISPLAY=:98`, `WGPU_BACKEND=vulkan`, `VK_ICD_FILENAMES=$HOME/sysroot/lvp_icd.json` (llvmpipe), `XKB_CONFIG_ROOT=$SYS/usr/share/X11/xkb`, `XDG_RUNTIME_DIR=/tmp/xdg-muslin`.
- Each theme: `./target/release/muslin-editor --theme light|dark` was started as a normal window, given 20 s to open, settle, and simulate, then the 1440 x 900 root window was read with an X11 `XGetImage` call (32 bpp BGRA) and written to PNG. The app was stopped between themes.
- Result: `assets/showcase/v12-primer-light.png` (350,011 bytes) and `assets/showcase/v12-primer-dark.png` (351,273 bytes), both 1440 x 900, captured 2026-12-20. Both were inspected: the full window, top bar, rail, inspector, 2D canvas, 3D viewport, timeline, and status bar render in the selected Primer theme with the llvmpipe adapter string visible in the viewport.
- This is a rendering verification, not a timing benchmark. No FPS value is derived and no windowed interaction was clicked through.

### Showcase images generated for v1.2.0

| Asset | Size (bytes) | Dimensions | Source / command summary |
| --- | ---: | --- | --- |
| `assets/showcase/v12-primer-light.png` | 350,011 | 1440 x 900 | Real window under Xvfb + llvmpipe, `--theme light` |
| `assets/showcase/v12-primer-dark.png` | 351,273 | 1440 x 900 | Real window under Xvfb + llvmpipe, `--theme dark` |
| `assets/showcase/v12-primer-2d-light.png` | 390,781 | 1600 x 1000 | Headless `--mode 2d --ui-demo measurements --theme light` |
| `assets/showcase/v12-primer-settings-dark.png` | 542,319 | 1600 x 1000 | Headless `--mode studio --ui-demo settings --theme dark` |
| `assets/showcase/v12-primer-library.png` | 528,215 | 1600 x 1000 | Headless `--mode studio --ui-demo library --theme light` |
| `assets/showcase/v12-primer-export-light.png` | 494,127 | 1600 x 1000 | Headless `--mode 3d --ui-demo export-dialog --theme light` |

### What this does not measure

- Windowed frame rate, live pointer interaction, keyboard shortcuts, modal clicks, clicking the Settings theme control, and window resizing were not measured or manually tested; windowed rendering was verified only by the Xvfb captures above.
- Hardware GPU rendering is unmeasured; every run here is llvmpipe on CPU.
- The 3D viewport scene renderer, SVG software preview, and older CLI/MCP solver workloads were not changed in v1.2.0; their earlier numbers remain below.

## v1.1.0 measurements (2026-12-20)

### Machine and build

- **Date:** 2026-12-20
- **Machine:** Freebuff cloud VM, host `67qoucsytw`
- **CPU (as exposed):** 2 vCPUs on an Intel Xeon E-2386G CPU @ 3.50 GHz (`lscpu` model name)
- **RAM:** 3.8 GiB total (`MemTotal` 4,004,696 kB)
- **OS / kernel:** Ubuntu 24.04.5 LTS, Linux 7.0.0-38-generic x86_64
- **Toolchain:** rustc 1.100.1 (20ddd0171 2026-11-25), cargo 1.100.1 (3acc79c0c 2026-11-05)
- **Build:** release profile (`cargo build --release --locked`; workspace `[profile.release] lto = "thin"`, `codegen-units = 1`, `strip = true`)
- **Graphics adapter:** llvmpipe (LLVM 17.0.6, 256 bits) (Vulkan, Cpu) via Mesa lavapipe; no hardware GPU is exposed
- **Display:** none; app UI renders use the headless `--screenshot` path

This VM is smaller and from a different host than the v1.0.0 machine (`w9cpnext4o`), so v1.1.0 numbers are standalone and no speedup or slowdown against v1.0.0 is claimed.

### Workloads and commands

```sh
# Pattern created from the T-shirt template, front bottom segment set to cubic with c1 moved,
# shoulder-left at sewing stage 1, sleeve-right-underarm at stage 2.
./target/release/muslin new tshirt.muslin --template tshirt --name "Core loop tee"
./target/release/muslin set-segment tshirt.muslin --piece front --segment bottom --kind cubic
./target/release/muslin set-point tshirt.muslin --piece front --segment bottom --field c1 --x=-320 --y 40
./target/release/muslin set-sewing-stage tshirt.muslin --id shoulder-left --stage 1
./target/release/muslin set-sewing-stage tshirt.muslin --id sleeve-right-underarm --stage 2

# Validation and sewing-stage edit.
./target/release/muslin validate tshirt.muslin
./target/release/muslin set-sewing-stage tshirt.muslin --id shoulder-left --stage 1 --output staged.muslin

# Auto-fit any pattern: baseline plus one resized candidate.
./target/release/muslin auto-fit tshirt.muslin --max-iterations 1 --steps 12 --spacing 80 \
  --substeps 1 --iterations 6 --fabric cotton-poplin --output autofit.muslin \
  --result autofit.sim.json --report autofit.report.json

# Core-loop simulation with staged sewing, custom measurements, pose blend, per-piece fabric,
# implicit pressure, PBD, and OBJ/FBX/GLB/report/SVG outputs.
./target/release/muslin simulate tshirt.muslin --avatar --steps 20 --spacing 60 --substeps 1 \
  --iterations 6 --body-size m --body-pose a-pose --height-cm 172 --chest-cm 92 --waist-cm 74 \
  --hip-cm 98 --pose-blend a-pose:t-pose:0.2 --piece-fabric front=denim \
  --piece-fabric back=knit-jersey --pressure 10 --pressure-mode implicit --solver pbd \
  --fabric cotton-poplin --sewing-ramp-steps 18 --save-result perf.sim.json --obj perf.obj \
  --fbx perf.fbx --glb perf.glb --mesh-report perf.report.json --preview perf.svg

# Retopo OBJ + decimate 150 + mesh report from the saved result.
./target/release/muslin export perf.sim.json --obj-retopo perf.retopo.obj --decimate 150 \
  --mesh-report perf-dec.report.json

# 3D studio render.
./target/release/muslin render-3d perf.sim.json --png perf.png --width 640 --height 800 \
  --camera-preset three-quarter --fabric denim --lighting studio --background clean

# Headless editor states (1600 x 1000): validation state, and studio auto-fit demo (steps 30).
./target/release/muslin-editor --screenshot perf-editor.png --mode 2d \
  --pattern tshirt.muslin --ui-demo validation
./target/release/muslin-editor --screenshot perf-editor-fit.png --mode studio \
  --pattern tshirt.muslin --ui-demo auto-fit --steps 30

# Full core-loop script (CLI, batch, auto-fit, staged sewing, 8 editor screenshots, 2 renders).
./scripts/core-loop.sh /tmp/muslin-v11-loop
```

Each workload ran three times sequentially in the same VM session; wall time is measured around the whole process and includes startup, simulation where applicable, rendering, and PNG encoding. No CPU pinning was used. The editor runs include the default headless simulation before the UI state is applied; the auto-fit editor run also includes the auto-fit worker.

### Results

| Workload (v1.1.0, release profile) | Median | Runs |
| --- | --- | --- |
| `muslin validate` (T-shirt pattern) | 1.2 ms | 1.3, 1.2, 1.1 ms |
| `muslin set-sewing-stage` (write copy) | 1.7 ms | 1.6, 2.3, 1.7 ms |
| `muslin auto-fit` (12 steps, 80 mm, 1 retry, pattern + result + report) | 7.9 ms | 7.8, 7.9, 7.9 ms |
| `muslin simulate` core-loop settings with `--sewing-ramp-steps 18` (20 steps, 60 mm, 6 iterations, custom measurements, pose blend, per-piece fabric, 10 Pa implicit, PBD, OBJ/FBX/GLB/report/SVG) | 17.6 ms | 17.2, 17.6, 18.6 ms |
| `muslin export` retopo OBJ + decimate 150 + mesh report | 28.6 ms | 28.7, 28.4, 28.6 ms |
| `muslin render-3d` 640 x 800, three-quarter, studio, clean, denim | 63.6 ms | 67.8, 63.6, 62.2 ms |
| `muslin-editor --screenshot` 1600 x 1000, 2D validation state | 1493.9 ms | 1493.9, 1417.6, 1570.3 ms |
| `muslin-editor --screenshot` 1600 x 1000, studio auto-fit demo (`--ui-demo auto-fit --steps 30`) | 689.2 ms | 680.3, 691.2, 689.2 ms |
| `scripts/core-loop.sh` (full loop, 8 editor screenshots, 2 renders) | 9890.0 ms | 9996.0, 9890.0, 9817.3 ms |

Showcase images generated with the release binaries on llvmpipe: `assets/showcase/v11-sewing-order.png` 385,103 bytes; `assets/showcase/v11-auto-fit.png` 626,285 bytes.

The auto-fit workload above kept the baseline: iteration 0 scored 65.4/100 (mean strain 2.66%, 0 penetration, coverage 83%) and the 13 mm ease candidate scored 63.7/100, so the baseline was selected. The editor auto-fit demo (30 steps, max 2 retries) reported `Auto-fit kept iteration 1: fit score 74.4/100 (within target)`.

## v1.0.0 measurements (2026-12-18)

### Machine and build

- **Date:** 2026-12-18
- **Machine:** Freebuff cloud VM, host `w9cpnext4o`
- **CPU (as exposed):** 4 vCPUs on an AMD Ryzen 7 3800X 8-Core Processor (`/proc/cpuinfo` model name)
- **RAM:** 7.8 GiB total (`MemTotal` 8,126,620 kB)
- **OS / kernel:** Ubuntu 24.04.5 LTS, Linux 7.0.0-38-generic x86_64
- **Toolchain:** rustc 1.100.1 (20ddd0171 2026-11-25), cargo 1.100.1 (3acc79c0f 2026-11-05)
- **Build:** release profile (`cargo build --release --locked`; workspace `[profile.release] lto = "thin"`, `codegen-units = 1`, `strip = true`)
- **Graphics adapter:** llvmpipe (LLVM 17.0.6, 256 bits) (Vulkan, Cpu) via Mesa lavapipe; no hardware GPU is exposed
- **Display:** none; app UI renders use the headless `--screenshot` path

### Workloads and commands

```sh
# Pattern created from the T-shirt template, front bottom segment set to cubic with c1 moved.
./target/release/muslin new tshirt.muslin --template tshirt --name "Core loop tee"
./target/release/muslin set-segment tshirt.muslin --piece front --segment bottom --kind cubic
./target/release/muslin set-point tshirt.muslin --piece front --segment bottom --field c1 --x=-320 --y 40

# Validation and library operations.
./target/release/muslin validate tshirt.muslin
./target/release/muslin library save tshirt.muslin --dir /tmp/muslin-perf/library --name "Core loop tee"
./target/release/muslin library list --dir /tmp/muslin-perf/library
./target/release/muslin library open "Core loop tee" --dir /tmp/muslin-perf/library --output opened.muslin

# Core-loop simulation: custom measurements, pose blend, per-piece fabric, implicit pressure, PBD,
# with OBJ/FBX/GLB/report/SVG outputs.
./target/release/muslin simulate tshirt.muslin --avatar --steps 20 --spacing 60 --substeps 1 \
  --iterations 6 --body-size m --body-pose a-pose --height-cm 172 --chest-cm 92 --waist-cm 74 \
  --hip-cm 98 --pose-blend a-pose:t-pose:0.2 --piece-fabric front=denim \
  --piece-fabric back=knit-jersey --pressure 10 --pressure-mode implicit --solver pbd \
  --fabric cotton-poplin --save-result perf.sim.json --obj perf.obj --fbx perf.fbx --glb perf.glb \
  --mesh-report perf.report.json --preview perf.svg

# Retopo OBJ + decimate 150 + mesh report from the saved result.
./target/release/muslin export core.sim.json --obj-retopo perf.retopo.obj --decimate 150 \
  --mesh-report perf-dec.report.json

# 3D studio render.
./target/release/muslin render-3d core.sim.json --png perf.png --width 640 --height 800 \
  --camera-preset three-quarter --fabric denim --lighting studio --background clean

# Headless editor states (1600 x 1000).
./target/release/muslin-editor --screenshot perf-editor.png --mode 2d \
  --pattern tshirt.muslin --ui-demo validation
MUSLIN_LIBRARY=/tmp/muslin-perf/library ./target/release/muslin-editor \
  --screenshot perf-editor-lib.png --mode 2d --pattern tshirt.muslin --ui-demo library

# Full core-loop script (CLI, batch, 2 renders, 6 editor screenshots).
./scripts/core-loop.sh /tmp/muslin-perf/loop0
```

Each workload ran three times sequentially in the same VM session (the full script ran twice); wall time is measured around the whole process and includes startup, simulation where applicable, rendering, and PNG encoding. No CPU pinning was used. The editor runs include the default headless simulation before the UI state is applied.

### Results (release profile, llvmpipe)

| Workload | Runs (ms) | Median (ms) | Notes |
| --- | --- | ---: | --- |
| `muslin validate` | 1.3, 1.4, 1.2 | 1.3 | T-shirt pattern, 4 pieces, 10 sewing relations |
| `muslin library save` | 1.4, 1.4, 1.4 | 1.4 | 15 KB pattern, overwrite enabled |
| `muslin library list` | 1.2, 1.2, 1.3 | 1.2 | 2 entries |
| `muslin library open` | 1.5, 1.4, 1.4 | 1.4 | writes `opened.muslin` |
| `muslin simulate` core-loop settings | 30.8, 30.8, 31.3 | 30.8 | 293 particles, 452 triangles, 20 steps, 60 mm spacing, 6 iterations; writes result JSON, OBJ, FBX, GLB, report, SVG |
| `muslin export` retopo OBJ + decimate 150 + report | 40.3, 43.5, 40.8 | 40.8 | 452 source triangles; output count in report |
| `muslin render-3d` 640 x 800 | 66.0, 75.7, 69.5 | 69.5 | three-quarter, studio, clean, denim; 2.05 MB PNG |
| `muslin-editor --screenshot` 1600 x 1000, 2D validation state | 2032.4, 2119.3, 2101.2 | 2101.2 | includes default headless simulation + UI + PNG encode |
| `muslin-editor --screenshot` 1600 x 1000, 2D library state | 1911.5, 1899.7, 1935.8 | 1911.5 | includes default headless simulation + UI + PNG encode |
| `scripts/core-loop.sh` full loop | 13224.5, 13183.6 | 13204.1 | 2 runs; 2 renders, 6 editor screenshots, CLI + batch + library |

- The core-loop simulation is 20 steps at 60 mm spacing (293 particles); the v0.6.0 120-step 30 mm run (1410 particles) is not comparable, so no speedup is claimed.
- The editor screenshot runs are dominated by the default headless simulation and UI startup, not by the new validation or library code; the CLI timings for `validate` and `library` show those operations are about 1-2 ms on this pattern.
- No FPS value is derived from these numbers. Windowed frame rate, live pointer interaction, and hardware GPU rendering were not measured because the VM has no display server or GPU.

### Showcase images generated for v1.0.0

All three images were produced with the release `muslin-editor` binary on llvmpipe through the headless `--screenshot` path; none was edited or composited.

| Asset | Size (bytes) | Dimensions | Command summary |
| --- | ---: | --- | --- |
| `assets/showcase/v10-core-loop-2d.png` | 380,139 | 1600 x 1000 | `muslin-editor --screenshot ... --mode 2d --pattern reopened.muslin` |
| `assets/showcase/v10-validation.png` | 388,911 | 1600 x 1000 | same, `--ui-demo validation` |
| `assets/showcase/v10-library.png` | 423,087 | 1600 x 1000 | same, `--ui-demo library` with `MUSLIN_LIBRARY` pointing at the core-loop library |

### What this does not measure

- Windowed frame rate, hardware GPU rendering, live pointer dragging, or manual clicks; the cloud VM has no display server.
- Memory use, peak allocation, or startup time.
- Larger patterns, finer spacing, or other decimation targets.
- Cross-machine comparisons or speedups over v0.7.0; workloads differ.

## v0.6.0 measurements (2026-12-17)

### Machine and build

- **Date:** 2026-12-17
- **Machine:** Freebuff cloud VM, host `w9cpnext4o`
- **CPU (as exposed):** 4 vCPUs on an AMD Ryzen 7 3800X 8-Core Processor (`/proc/cpuinfo` model name)
- **RAM:** 7.8 GiB total (`MemTotal` 8,126,620 kB)
- **OS / kernel:** Ubuntu 24.04.5 LTS, Linux 7.0.0-38-generic x86_64
- **Toolchain:** rustc 1.100.1 (20ddd0171 2026-11-25), cargo 1.100.1 (3acc79c0f 2026-11-05)
- **Build:** release profile (`cargo build --release --offline`; workspace `[profile.release] lto = "thin"`, `codegen-units = 1`, `strip = true`)
- **Graphics adapter:** llvmpipe (LLVM 17.0.6, 256 bits) (Vulkan, Cpu) via Mesa lavapipe; no hardware GPU is exposed
- **Display:** none; app UI renders use the headless `--screenshot` path

### Workloads and commands

```sh
# Single 3D studio render, default settings (denim, studio lighting, grid floor, no overlays)
./target/release/muslin render-3d /tmp/v06/result.json --png /tmp/v06/perf-render.png \
  --width 1400 --height 1400

# Same result with every inspection overlay and piece 0 selected
./target/release/muslin render-3d /tmp/v06/result.json --png /tmp/v06/perf-overlay.png \
  --width 900 --height 900 --overlay all --selected-piece 0

# Turntable: 12 frames around the garment at 700 x 700
./target/release/muslin render-3d /tmp/v06/result.json --png /tmp/v06/perf-turn.png \
  --width 700 --height 700 --turntable 12 --turntable-dir /tmp/v06/perf-turn

# Simulation-while-viewing: headless editor screenshot, 30 steps vs 1 step
./target/release/muslin-editor --screenshot /tmp/v06/perf-editor.png --mode studio \
  --width 1600 --height 1000 --steps 30 --fabric denim --pattern /tmp/v06/tshirt.muslin
./target/release/muslin-editor --screenshot /tmp/v06/perf-editor1.png --mode studio \
  --width 1600 --height 1000 --steps 1 --fabric denim --pattern /tmp/v06/tshirt.muslin

# Simulation only, for comparison
./target/release/muslin simulate /tmp/v06/tshirt.muslin --avatar --steps 120 \
  --spacing 30 --iterations 10 --fabric denim --save-result /tmp/v06/perf-result.json
```

The result file `/tmp/v06/result.json` is the denim T-shirt on the avatar (`examples/tshirt.muslin`, 120 steps, 30 mm spacing, 10 iterations, 1410 particles, 2518 triangles). Each workload ran three times sequentially in the same VM session; wall time is measured around the whole process and includes startup, simulation where applicable, rendering, and PNG encoding. No CPU pinning was used.

### Results (release profile, llvmpipe)

| Workload | Runs (ms) | Median (ms) | Notes |
| --- | --- | ---: | --- |
| `render-3d` 1400 x 1400, default studio look, no overlays | 145.9, 162.3, 112.2 | 145.9 | 1.96 MB PNG; includes process startup and PNG encode |
| `render-3d` 900 x 900, all overlays, selected piece 0 | 118.6, 111.7, 118.4 | 118.4 | selection, seams, pins, tacks, collision, wireframe, measurements |
| `render-3d` turntable, 12 frames at 700 x 700 | 360.6, 296.1, 303.9 | 303.9 | 303.9 ms total, about 25.3 ms per frame including startup amortised |
| `muslin-editor --screenshot` studio 1600 x 1000, 30 steps | 403.2, 386.2, 387.1 | 387.1 | simulation + viewport + egui UI + PNG encode |
| `muslin-editor --screenshot` studio 1600 x 1000, 1 step | 175.5, 159.4, 182.9 | 175.5 | startup + UI + viewport baseline |
| `simulate` 120 steps, 30 mm, 10 iterations, denim, avatar | 616.0, 585.9, 643.5 | 616.0 | solver + result JSON only |

- The 30-step editor run took 387.1 ms median versus 175.5 ms for the 1-step baseline, so the extra 29 simulation steps plus the final frame capture added about 211.6 ms in this headless run. This is a wall-time comparison, not a frame-rate measurement.
- The overlay render is smaller (900 x 900 vs 1400 x 1400) and still took 118.4 ms median; the overlay line pipeline and readout are included in that number.
- No FPS value is derived from these numbers. Windowed frame rate, live pointer interaction, and hardware GPU rendering were not measured because the VM has no display server or GPU.

### Showcase images generated for v0.6.0

All images were produced with the release binaries on llvmpipe; none was edited or composited. Material previews and turntable frames come from `muslin render-3d` on the denim T-shirt result; the panel image comes from `muslin-editor --screenshot`.

| Asset | Size (bytes) | Dimensions | Command summary |
| --- | ---: | --- | --- |
| `assets/showcase/studio-material-denim.png` | 83,590 | 320 x 320 | `render-3d ... --camera-preset three-quarter --distance 2.1 --target-y 1.15 --lighting studio --background clean --floor-style plain --fabric denim` |
| `assets/showcase/studio-material-knit-jersey.png` | 85,428 | 320 x 320 | same, `--fabric knit-jersey` |
| `assets/showcase/studio-material-leather.png` | 93,384 | 320 x 320 | same, `--fabric leather` |
| `assets/showcase/studio-material-wool.png` | 91,332 | 320 x 320 | same, `--fabric wool` |
| `assets/showcase/studio-material-silk.png` | 65,017 | 320 x 320 | same, `--fabric silk` |
| `assets/showcase/studio-clean-render.png` | 87,796 | 450 x 450 | `render-3d ... --camera-preset three-quarter --lighting studio --background clean --floor-style plain --fabric denim` |
| `assets/showcase/studio-overlays.png` | 138,469 | 450 x 450 | `render-3d ... --camera-preset front --lighting studio --background studio --floor-style grid --fabric denim --overlay all --selected-piece 0` |
| `assets/showcase/studio-turntable-000.png` ... `-003.png` | 76,581; 62,572; 70,288; 78,516 | 320 x 320 | `render-3d ... --camera-preset three-quarter --lighting studio --background neutral --floor-style grid --fabric denim --turntable 4 --turntable-dir ... --turntable-prefix studio-turntable` |
| `assets/showcase/studio-panel.png` | 452,942 | 1200 x 750 | `muslin-editor --pattern examples/tshirt.muslin --mode studio --ui-demo studio --overlay all --selected-piece 0 --camera-preset front --steps 30 --fabric denim --width 1200 --height 750 --screenshot ...` |

### What this does not measure

- Windowed frame rate, hardware GPU rendering, live pointer dragging, or manual clicks; the cloud VM has no display server. UI state and controls are covered by Rust tests and headless screenshots, not a live desktop session.
- Memory use, isolated startup time, or garments larger than the shipped examples.
- Cross-machine or cross-architecture performance; all numbers are from the named VM and build only.
- Any speedup over v0.5.0; workloads differ, and no speedup is claimed.

## v0.5.0 measurements (2026-12-17)

### Machine and build

- **Date:** 2026-12-17
- **Machine:** Freebuff cloud VM, host `w9cpnext4o`
- **CPU (as exposed):** 4 vCPUs on an AMD Ryzen 7 3800X 8-Core Processor (`/proc/cpuinfo` model name)
- **RAM:** 7.8 GiB total (`MemTotal` 8,126,620 kB)
- **OS / kernel:** Ubuntu 24.04.5 LTS, Linux 7.0.0-38-generic x86_64
- **Toolchain:** rustc 1.100.1 (20ddd0171 2026-11-25), cargo 1.100.1 (3acc79c0f 2026-11-05)
- **Build:** release profile (`cargo build --release --offline`; workspace `[profile.release] lto = "thin"`, `codegen-units = 1`, `strip = true`)
- **Graphics adapter:** llvmpipe (LLVM 17.0.6, 256 bits) (Vulkan, Cpu) via Mesa lavapipe; no hardware GPU is exposed
- **Display:** none; app UI renders use the headless `--screenshot` path

### Workloads and commands

```sh
# Regression scene pack (8 scenes, 2 runs per scene) with default PBD solver
./target/release/muslin regression --dir examples/regression --runs 2 \
  --out /tmp/v05bench/reg-pbd.json

# Same pack with "solver": "xpbd" added to each scene config, in a temporary copy
./target/release/muslin regression --dir /tmp/v05bench/xpbd --runs 2 \
  --out /tmp/v05bench/reg-xpbd.json

# High pressure on a light fabric: direct vs implicit pressure
./target/release/muslin simulate examples/tshirt.muslin --avatar --fabric organza \
  --steps 40 --spacing 35 --iterations 8 --pressure 6000 --pressure-mode direct \
  --summary /tmp/v05bench/pressure-direct.json
./target/release/muslin simulate examples/tshirt.muslin --avatar --fabric organza \
  --steps 40 --spacing 35 --iterations 8 --pressure 6000 --pressure-mode implicit \
  --summary /tmp/v05bench/pressure-implicit.json
```

The regression report records `run_ms` per scene run, final max speed, mean stretch error, maximum coordinate, particle/triangle counts, and the determinism hash (FNV-1a 64 over nanometre-quantised final positions and counts). The scene pack covers cotton T-shirt, layered wool T-pose, pleated denim skirt, high-wind silk, high-pressure organza with implicit pressure, stretchy knit with custom measurements and pose blend, fast/tight silk with self-collision, and layered per-piece fabrics. Times are wall-clock measurements from one shared cloud VM, no CPU pinning, two sequential runs per scene. No speedup is claimed.

### PBD vs XPBD (v0.5.0 evaluation)

Both solvers ran the same 8 scenes twice each. Every scene was deterministic across its two runs and passed stability bounds (finite positions, max absolute coordinate <= 25 m, final max speed <= 100 m/s, mean stretch error < 0.5) with no errors. The XPBD path uses per-constraint compliance and Lagrange multipliers reset each substep; it is selectable with `--solver xpbd` and is not the default.

| Scene | Particles | PBD mean ms (runs) | XPBD mean ms (runs) | PBD / XPBD max speed (m/s) | PBD / XPBD mean stretch error | Same hash PBD vs XPBD |
| --- | ---: | ---: | ---: | ---: | ---: | --- |
| `tshirt_cotton` | 772 | 115.9 (114, 118) | 136.0 (141, 131) | 0.919 / 1.207 | 1.086% / 2.436% | no |
| `layered_wool_tpose` | 1283 | 143.1 (143, 143) | 140.3 (141, 140) | 2.276 / 3.698 | 2.072% / 2.856% | no |
| `pleated_skirt_denim` | 714 | 108.1 (107, 109) | 134.7 (141, 129) | 3.106 / 2.586 | 1.335% / 1.165% | no |
| `high_wind_silk` | 772 | 118.3 (122, 115) | 115.5 (119, 112) | 30.267 / 30.296 | 0.664% / 1.206% | no |
| `high_pressure_organza_implicit` | 772 | 115.3 (115, 116) | 119.5 (113, 126) | 5.065 / 9.982 | 7.875% / 5.619% | no |
| `stretchy_knit_custom` | 772 | 115.7 (116, 116) | 147.9 (156, 140) | 0.943 / 0.778 | 1.290% / 2.171% | no |
| `fast_tight_silk` | 1124 | 185.5 (189, 182) | 204.1 (190, 218) | 26.252 / 26.327 | 0.505% / 0.966% | no |
| `layered_piece_fabric` | 1283 | 141.6 (141, 142) | 149.8 (156, 144) | 2.281 / 6.351 | 2.629% / 3.178% | no |
| **Total (16 runs)** | | **2087.1 ms** (wall 2091 ms) | **2295.5 ms** (wall 2300 ms) | | | |

- XPBD took about 10% more total time in this run (2295.5 ms vs 2087.1 ms reported elapsed) and 6 of 8 scenes had higher mean stretch error under XPBD.
- Hash values differ between PBD and XPBD (different constraint projections), so each solver is deterministic only against itself. PBD hashes: `tshirt_cotton` `376b9809fa963795`, `layered_wool_tpose` `ec42dcfd09ac9a2e`, `pleated_skirt_denim` `c1861c4645e1af7b`, `high_wind_silk` `b1af38f09170e0da`, `high_pressure_organza_implicit` `3493dfc297912c60`, `stretchy_knit_custom` `868a737a7c450e33`, `fast_tight_silk` `567b65a4150bf4cf`, `layered_piece_fabric` `6179f462cb030633`.
- Decision: keep PBD as the default; XPBD stays available as an evaluation option. See [DECISIONS.md](DECISIONS.md#d-42-pbd-stays-the-default-solver-after-the-xpbd-evaluation).

### High pressure on light fabric: direct vs implicit

Organza T-shirt, avatar on, 40 steps, 35 mm spacing, 8 iterations, 6000 Pa. Each mode ran once; both processes exited with status 0. Stability bound for the regression pack is max speed <= 100 m/s; the direct run is far outside it, and the implicit run is inside it.

| Mode | Wall (ms) | Solver simulation (ms) | Final max speed (m/s) | Kinetic energy (J) | Stretch error mean / max | Stitch gap mean / max (mm) |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| `direct` | 130 | 127.924 | 26788.426 | 9519810.4633 | 1071.721% / 47271.237% | 29.327 / 496.513 |
| `implicit` | 178 | 175.408 | 5.065 | 0.0342 | 7.875% / 426.996% | 0.100 / 1.226 |

- The implicit mode caps the pressure-driven normal velocity change per substep using a CFL-style limit; it is a velocity-limited pressure integration, not a closed-volume gas law. It is slower on this workload (175.4 ms vs 127.9 ms solver time) and keeps the result finite and bounded. `direct` remains the default and is unchanged from earlier releases.
- The 6000 Pa value is a stress test, not a calibrated pressure range. See [DECISIONS.md](DECISIONS.md#d-41-implicit-pressure-is-a-velocity-limited-cfl-cap-not-a-gas-law).

### Showcase images generated for v0.5.0

All five images were produced with the release `muslin-editor` on llvmpipe using headless `--screenshot`; none was edited or composited. The `mismatch` demo state moves one real outline point with the edit API before the screenshot.

| Asset | Size (bytes) | Dimensions | Command summary |
| --- | ---: | --- | --- |
| `assets/showcase/seam-mismatch-hints.png` | 444,370 | 1600 x 1200 | `--pattern examples/tshirt.muslin --mode 2d --ui-demo mismatch --steps 10` |
| `assets/showcase/avatar-measurements-panel.png` | 544,419 | 1600 x 1000 | `--pattern examples/tshirt.muslin --mode studio --ui-demo measurements --height-cm 182 --chest-cm 104 --waist-cm 88 --hip-cm 106 --pose-blend a-pose:t-pose:0.45 --steps 20 --yaw 18 --pitch 5` |
| `assets/showcase/export-dialog.png` | 557,520 | 1600 x 1000 | `--pattern examples/tshirt.muslin --mode 3d --ui-demo export-dialog --steps 20 --yaw 18 --pitch 5` |
| `assets/showcase/tack-drag.png` | 412,807 | 1600 x 1000 | `--pattern examples/layered.muslin --mode 2d --ui-demo tack-drag --steps 4` |
| `assets/showcase/pleat-drag.png` | 415,452 | 1600 x 1000 | `--pattern examples/layered.muslin --mode 2d --ui-demo pleat-drag --steps 4` |

The headless editor export flags were also exercised on this build: `--export-format glb --export-out /tmp/v05-export/tshirt.glb` wrote a 134,232-byte GLB, and `--export-format obj-frames --export-out /tmp/v05-export/frames` wrote two frame OBJ files (`cloth_0000.obj`, `cloth_0001.obj`). The app unit test covers all six export formats.

### What this does not measure

- Windowed frame rate, hardware GPU rendering, live pointer dragging, or manual clicks; the cloud VM has no display server. Drag logic and UI state are covered by Rust tests and headless screenshots, not a live desktop session.
- Cross-machine or cross-architecture bit equality; determinism is shown on this machine and build only.
- Memory use, startup time, or garments larger than the shipped examples.
- XPBD beyond this scene pack and setting; only one compliance mapping was tried, and no claim is made that another mapping cannot do better.
- A general pressure-volume gas model; implicit mode is a CFL-capped velocity update.
- Any speedup over v0.4.0; workloads differ.

## v0.4.0 measurements (2026-12-17)

### Machine and build

- **Date:** 2026-12-17
- **Machine:** Freebuff cloud VM, host `w9cpnext4o`
- **CPU (as exposed):** 2 vCPUs on an AMD Ryzen 7 3800X 8-Core Processor
- **RAM:** 3.8 GiB total
- **OS / kernel:** Ubuntu 24.04.5 LTS, Linux 7.0.0-38-generic x86_64
- **Toolchain:** rustc 1.100.1 (20ddd0171 2026-11-25), cargo 1.100.1
- **Build:** release profile (`cargo build --release --locked -p muslin-cli -p muslin-app`; workspace `[profile.release] lto = "thin"`, `codegen-units = 1`, `strip = true`)
- **Graphics adapter:** llvmpipe (LLVM 17.0.6, 256 bits) (Vulkan, Cpu) via Mesa lavapipe; no hardware GPU is exposed
- **Display:** none; app UI renders use the headless `--screenshot` path

### Workloads and commands

```sh
# Prompt design flow with default fit loop (three runs, separate output dirs)
./target/release/muslin design-to-mesh "pleated midi skirt in denim" \
  --out-dir /tmp/muslin-v04/perf/prompt-1 --accept

# Sketch design flow with default fit loop (three runs)
./target/release/muslin design-to-mesh --sketch examples/sketch-dress.png \
  --out-dir /tmp/muslin-v04/perf/sketch-1 --accept

# Editor design draft screenshot, unaccepted draft preview (three runs)
./target/release/muslin-editor --screenshot /tmp/muslin-v04/perf/editor-draft-1.png \
  --width 1600 --height 1000 --mode 2d --design-prompt "pleated midi skirt in denim"

# Viewport render of the simulated prompt skirt result (three runs)
./target/release/muslin render-3d /tmp/muslin-v04/flow-prompt/result.json \
  --png /tmp/muslin-v04/perf/render-1.png --width 1200 --height 1500 --yaw 24 --pitch 8
```

Wall-clock times were measured around each process with `date +%s%N` in bash, three sequential runs each, no CPU pinning, in a shared cloud VM. The design flows use the release defaults: fit loop max 2 retries, avatar on, 110 steps, 30 mm spacing, 2 substeps, 8 iterations, body size M, A-pose. The prompt flow uses the parsed denim fabric preset; the sketch flow uses the default cotton poplin.

### Raw runs

| Run | Prompt design flow (ms) | Sketch design flow (ms) | Editor design draft 1600 x 1000 (ms) | `render-3d` prompt skirt 1200 x 1500 (ms) |
| --- | ---: | ---: | ---: | ---: |
| 1 | 1484 | 414 | 68 | 74 |
| 2 | 1430 | 431 | 67 | 71 |
| 3 | 1488 | 414 | 68 | 71 |

The prompt flow is three full simulations (baseline plus two retries) and seven output files; the sketch flow is also three simulations and seven output files. Each full run took under 1.5 s wall time on this machine. `render-3d` time includes process startup, wgpu device creation on llvmpipe, render, readback, and PNG encoding. The editor draft screenshot creates the draft and renders the real UI through offscreen wgpu without simulating.

### Prompt design flow result (`"pleated midi skirt in denim"`, defaults)

| Iteration | Label | Ease (mm) | Length x | Fit score | Mean strain | Max strain | Penetration | Collisions | Coverage | Stitch gap max | Selected |
| ---: | --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | --- |
| 0 | baseline | 148 | 1.00 | 74.25 | 2.15% | 39.19% | 0 | 0 | 100.0% | 0.0 mm | no |
| 1 | adjustment 1 | 160 | 1.00 | 74.32 | 2.14% | 42.78% | 0 | 0 | 100.0% | 0.0 mm | yes |
| 2 | adjustment 2 | 172 | 1.00 | 74.32 | 2.14% | 42.78% | 0 | 0 | 100.0% | 0.0 mm | no |

- Decision: iteration 1 kept (74.32 vs 74.25), iteration 2 rejected (tie did not beat best by >0.001). `best_fit_ok` is false because mean strain 2.14% is just above the 2% heuristic target; the reported best is the best available. No speedup or fit-quality guarantee is claimed.
- Pattern: 2 pieces (`skirt_front`, `skirt_back`), 2 sewing relations, 8 pleats; 7,675 bytes.
- Simulation: 1,188 particles, 2,184 triangles, 110 steps, 2 substeps, 8 iterations, denim preset, avatar M/A-pose.
- Report timings (run 1): fitting 1473.4 ms, simulation 1470.6 ms, export 7.8 ms, total 1481.3 ms.
- Output sizes: `pattern.muslin` 7,675; `result.json` 261,869; `preview.svg` 313,040; `mesh.obj` 138,358; `mesh-retopo.obj` 154,682; `mesh.gltf` 112,530; `mesh.glb` 84,768 bytes.

### Sketch design flow result (`examples/sketch-dress.png`, defaults)

- Trace: PNG, 1,298 traced points -> 7 simplified points -> 7 cubic curves + 0 lines, 291 x 560 mm, closed outline, mirrored back proposed.
- Pattern: 2 pieces (`front`, `back`), 2 sewing relations (left/right side seams with equal lengths), 0 pleats; 8,934 bytes.
- Simulation: 342 particles, 566 triangles, 110 steps, 2 substeps, 8 iterations, cotton poplin, avatar M/A-pose.

| Iteration | Label | Ease (mm) | Length x | Fit score | Mean strain | Max strain | Penetration | Collisions | Coverage | Stitch gap max | Selected |
| ---: | --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | --- |
| 0 | baseline | 0 | 1.00 | 80.75 | 0.60% | 20.52% | 0 | 0 | 95.8% | 0.0 mm | yes |
| 1 | adjustment 1 | 0 | 1.02 | 79.99 | 0.82% | 17.66% | 0 | 0 | 97.0% | 0.0 mm | no |
| 2 | adjustment 2 | 0 | 1.02 | 79.99 | 0.82% | 17.66% | 0 | 0 | 97.0% | 0.0 mm | no |

- Decision: baseline selected (`fit_ok` true); both longer retries scored lower (79.99) and were rejected.
- Report timings (run 1): fitting 404.8 ms, simulation 402.5 ms, export 2.5 ms, total 407.3 ms.
- Output sizes: `pattern.muslin` 8,934; `result.json` 76,046; `preview.svg` 83,306; `mesh.obj` 36,617; `mesh-retopo.obj` 41,764; `mesh.gltf` 32,521; `mesh.glb` 24,768 bytes.

### Showcase images generated from these runs

| Asset | Size (bytes) | Dimensions |
| --- | ---: | --- |
| `assets/showcase/design-prompt-draft.png` | 314,629 | 1600 x 1000 |
| `assets/showcase/design-prompt-render.png` | 598,403 | 1200 x 1500 |
| `assets/showcase/design-sketch-draft.png` | 374,431 | 1600 x 1000 |
| `assets/showcase/design-sketch-render.png` | 571,123 | 1200 x 1500 |

The draft screenshots are the editor with the unaccepted draft panel (`--design-prompt ...` / `--design-sketch ...`, `--mode 2d`); the renders are `muslin render-3d` of the simulated results (`--yaw 24 --pitch 8`). All use llvmpipe software Vulkan.

### Determinism observed

All three runs of each flow produced byte-identical result JSON and GLB files:

```text
948b9a36c137a2ee98fcffc6220f461ef386511f7a92cdc55277dc7ef7bef03f  prompt-{1,2,3}/result.json
9dc87b06be61c50102a939c3069929892df65ac492507e69f970ae7df1baf2ce  prompt-{1,2,3}/mesh.glb
22d35ad58d876c24b4dc6809c35728deda702a4b62ee642016026a36e6ececa8  sketch-{1,2,3}/result.json
d00136c456e17a5d76fd727a9f6166614585eb7e07de63957d9bcf6192c1886f  sketch-{1,2,3}/mesh.glb
```

Reports contain timings and therefore differ in timing fields; the deterministic result and mesh outputs match. This confirms determinism on this machine and build only; cross-architecture bit equality is not claimed.

### What this does not measure

- Hardware GPU rendering, windowed frame rate, interactive input latency, or live window design-panel clicks; llvmpipe is software Vulkan and the UI was rendered headlessly.
- Memory use, startup time, or larger garments/finer meshes.
- Fit quality against real garments or wearers; the fit score/thresholds are heuristics (see [DECISIONS.md](DECISIONS.md#d-39-fit-critique-and-retry-is-a-transparent-heuristic-over-solver-metrics-not-a-tailoring-standard)).
- Sketch tracing accuracy on noisy, low-contrast, colour, multi-piece, or photo inputs; only the shipped SVG/PNG samples are measured.
- Prompt parser coverage beyond the tested lists; it is a rule-based grammar, not a language model.
- No speedup claim over v0.3.0; workloads and code differ.

## v0.3.0 measurements (2026-12-17)

### Machine and build

- **Date:** 2026-12-17
- **Machine:** Freebuff cloud VM, host `w9cpnext4o`
- **CPU (as exposed):** 2 vCPUs on an AMD Ryzen 7 3800X 8-Core Processor
- **RAM:** 3.8 GiB total
- **OS / kernel:** Ubuntu 24.04.5 LTS, Linux 7.0.0-38-generic x86_64
- **Toolchain:** rustc 1.100.1 (20ddd0171 2026-11-25), cargo 1.100.1
- **Build:** release profile (`cargo build --release --locked -p muslin-cli -p muslin-app`; workspace `[profile.release] lto = "thin"`, `codegen-units = 1`, `strip = true`)
- **Graphics adapter:** llvmpipe (LLVM 17.0.6, 256 bits) (Vulkan, Cpu) via Mesa lavapipe; no hardware GPU is exposed
- **Display:** none; all app UI renders use the headless `--screenshot` path

### Workloads and commands

```sh
# T-shirt avatar simulation (three runs; result and summary saved)
./target/release/muslin simulate /tmp/muslin_v03/bench/tshirt.muslin --avatar \
  --steps 240 --spacing 25 --iterations 12 \
  --save-result /tmp/muslin_v03/bench/tshirt-1.sim.json \
  --summary /tmp/muslin_v03/bench/tshirt-1.summary.json

# Layered showcase simulation plus all exports (three runs)
./target/release/muslin simulate examples/layered.muslin --avatar \
  --steps 90 --spacing 35 --substeps 2 --iterations 8 \
  --fabric cotton-poplin --wind-speed 4 --wind-direction 1,0,0.2 \
  --pressure 25 --pressure-pieces jacket_front,jacket_back \
  --body-size m --body-pose a-pose --frames 15 \
  --save-result /tmp/muslin_v03/bench/layered-1.sim.json \
  --summary /tmp/muslin_v03/bench/layered-1.summary.json \
  --obj-retopo /tmp/muslin_v03/bench/layered-1.retopo.obj \
  --gltf /tmp/muslin_v03/bench/layered-1.gltf \
  --glb /tmp/muslin_v03/bench/layered-1.glb \
  --obj-frames /tmp/muslin_v03/bench/layered-frames-1 \
  --animation-cache /tmp/muslin_v03/bench/layered-1.cache.json

# Viewport renders (three runs each)
./target/release/muslin render-3d /tmp/muslin_v03/bench/layered-1.sim.json \
  --png /tmp/muslin_v03/bench/layered-render-1.png --width 1200 --height 1500 --yaw 26 --pitch 8
./target/release/muslin render-3d /tmp/muslin_v03/bench/tshirt-1.sim.json \
  --png /tmp/muslin_v03/bench/tshirt-render-1.png --width 1200 --height 1500 --yaw 24 --pitch 7 --distance 3.55

# Editor screenshots (three runs each)
./target/release/muslin-editor --screenshot /tmp/muslin_v03/bench/editor-tshirt-1.png \
  --width 1600 --height 1000 --mode studio
./target/release/muslin-editor --pattern examples/layered.muslin \
  --screenshot /tmp/muslin_v03/bench/editor-layered-fixed-1.png \
  --width 1600 --height 1000 --mode studio --frame last --steps 90 \
  --fabric cotton-poplin --wind-speed 4 --wind-gust 2 --wind-direction 78 \
  --pressure 25 --pressure-pieces jacket_front,jacket_back --body-size m --body-pose a-pose
```

Wall-clock times were measured around each command with `date +%s%N` in bash, three sequential runs each, no CPU pinning, in a shared cloud VM. Editor-layered timings were re-measured after fixing `--steps` to set the solver step count (the first version of the flag changed frame stride instead; earlier 3845/4053/4180 ms numbers are discarded and are not reported as v0.3.0 results).

### Raw runs

| Run | T-shirt avatar sim (ms) | Layered showcase sim + all exports (ms) | `render-3d` layered 1200 x 1500 (ms) | `render-3d` T-shirt 1200 x 1500 (ms) | Editor studio T-shirt screenshot (ms) | Editor studio layered screenshot (ms) |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| 1 | 2041 | 596 | 107 | 111 | 2077 | 1706 |
| 2 | 1771 | 577 | 108 | 108 | 2087 | 1682 |
| 3 | 2128 | 570 | 120 | 101 | 1959 | 1709 |

The T-shirt screenshot uses the app defaults (240 steps, 25 mm spacing, 12 iterations, cotton poplin, self-collision on) and includes the synchronous simulation before UI rendering. The layered screenshot uses 90 steps and the physics flags listed above. Both render the egui UI through offscreen wgpu on llvmpipe. `render-3d` times include process startup, wgpu device creation on llvmpipe, render, readback, and PNG encoding.

### Layered showcase result (90 steps, 35 mm, 2 substeps, 8 iterations, cotton poplin, wind 4 m/s + 2 m/s gust, 25 Pa on jacket pieces, 15-frame stride)

| Metric | Value |
| --- | ---: |
| Particles | 1644 |
| Triangles | 2830 |
| Fabric mass | 0.251 kg (251.1 g) |
| Stretch / shear / bend constraints | 4466 / 1631 / 4022 |
| Fold / stitch / tack constraints | 112 / 102 / 4 |
| Simulated time | 0.75 s |
| Bounds Y | 0.788 .. 1.572 m |
| Mean drop | -0.121 m (cloth rises above the drop plane on the mannequin) |
| Stitch gap max / mean | 0.598 mm / 0.022 mm |
| Stretch error mean / max | 2.288% / 46.856% (max is a local short-edge artifact) |
| Final max speed | 0.759 m/s |
| Solver-reported local time (run 1) | simulation 565.74 ms, total 585.55 ms |
| Frames captured | 7 (steps 0, 15, 30, 45, 60, 75, 90) |
| Result JSON size | 1,634,352 bytes (includes 7 frames) |
| GLB / glTF / retopo OBJ / cache sizes | 255,040 / 338,787 / 212,382 / 1,409,168 bytes |
| Showcase render PNG size (1200 x 1500) | 586,430 bytes |
| Showcase studio screenshot PNG size (1600 x 1000) | 559,949 bytes |

### T-shirt result (v0.3.0, 240 steps, 25 mm, 12 iterations, cotton poplin, self-collision on)

| Metric | Value |
| --- | ---: |
| Particles | 1410 |
| Triangles | 2518 |
| Fabric mass | 0.115 kg (115.0 g) |
| Stretch / shear / bend constraints | 3924 / 1441 / 3628 |
| Fold / stitch / tack constraints | 14 / 106 / 0 |
| Simulated time | 2.00 s |
| Bounds Y | 0.850 .. 1.482 m |
| Stitch gap max / mean | 1.217 mm / 0.078 mm |
| Stretch error mean / max | 1.006% / 74.690% (local sleeve-cap short edges; see DECISIONS.md D-22) |
| Final max speed | 0.042 m/s |
| Solver-reported local time (run 1) | simulation 2037.72 ms, total 2038.44 ms |
| T-shirt render PNG size (1200 x 1500) | 590,357 bytes |

### Determinism observed

All three result JSON files in each set were byte-identical:

```text
6f712e005fa201ebee34533ccf4f240359485db7f73de6b557c9facd744d00ae  tshirt-1.sim.json
6f712e005fa201ebee34533ccf4f240359485db7f73de6b557c9facd744d00ae  tshirt-2.sim.json
6f712e005fa201ebee34533ccf4f240359485db7f73de6b557c9facd744d00ae  tshirt-3.sim.json
d9518736336451fb17b5a3e04c1d1ca616cacb585d22cb8a89f323dce7e5d245  layered-1.sim.json
d9518736336451fb17b5a3e04c1d1ca616cacb585d22cb8a89f323dce7e5d245  layered-2.sim.json
d9518736336451fb17b5a3e04c1d1ca616cacb585d22cb8a89f323dce7e5d245  layered-3.sim.json
```

This confirms determinism on this machine and build only; cross-architecture bit equality is not claimed.

### What this does not measure

- Windowed FPS, interactive input latency, or hardware GPU rendering; llvmpipe is software Vulkan.
- Memory use, startup time, or larger garments/patterns.
- A solver speedup from v0.2.0: v0.2.0 numbers above used the dev profile and v0.3.0 uses release; the workloads also differ (v0.3.0 enables self-collision, shear, and frictional contacts by default). No speedup is claimed.
- Accuracy against real fabric tests; presets are tuned, not lab-measured.

## v0.2.0 measurements (2026-12-17)

### Machine and build

- **Date:** 2026-12-17
- **Machine:** Freebuff cloud VM, host `w9cpnext4o`
- **CPU (as exposed):** 2 vCPUs on an AMD Ryzen 7 3800X 8-Core Processor
- **RAM:** 3.8 GiB total
- **OS / kernel:** Ubuntu 24.04.5 LTS, Linux 7.0.0-38-generic x86_64
- **Toolchain:** rustc 1.100.1 (20ddd0171 2026-11-25), cargo 1.100.1
- **Build:** dev profile (`cargo build -p muslin-cli -p muslin-app`; workspace `[profile.dev] debug = 0`, unoptimized)
- **Graphics adapter:** llvmpipe (LLVM 17.0.6, 256 bits) (Vulkan, Cpu) via Mesa lavapipe; no hardware GPU is exposed
- **Display:** none; all app UI renders use the headless `--screenshot` path

### Workloads and commands

```sh
./target/debug/muslin new /tmp/muslin-v02/tshirt.muslin --template tshirt --force
./target/debug/muslin simulate /tmp/muslin-v02/tshirt.muslin --avatar \
  --steps 240 --spacing 25 --iterations 12 \
  --save-result /tmp/muslin-v02/tshirt-1.sim.json --summary /tmp/muslin-v02/tshirt-1.summary.json
./target/debug/muslin render-3d /tmp/muslin-v02/tshirt-1.sim.json \
  --png /tmp/muslin-v02/render-1.png --width 1200 --height 1500 --yaw 24 --pitch 7 --distance 3.55
./target/debug/muslin-editor --screenshot /tmp/muslin-v02/shot-1.png \
  --width 1600 --height 1000 --mode studio
```

Wall-clock times were measured around each command with `date +%s%N` in bash, three sequential runs each, no CPU pinning, in a shared cloud VM.

### Raw runs

| Run | T-shirt avatar simulation (ms) | `render-3d` 1200 x 1500 (ms) | `muslin-editor --screenshot` 1600 x 1000 studio (ms) |
| --- | ---: | ---: | ---: |
| 1 | 6376 | 354 | 6856 |
| 2 | 6654 | 368 | 6958 |
| 3 | 6828 | 316 | 7557 |

The screenshot command includes the synchronous 240-step T-shirt simulation before rendering the UI, so its time is close to the simulation time plus UI and offscreen wgpu overhead. `render-3d` time includes process startup, wgpu device creation on llvmpipe, rendering, readback, and PNG encoding.

### Work and result quality (T-shirt, 240 steps, 25 mm, 12 iterations)

| Metric | Value |
| --- | ---: |
| Particles | 1410 |
| Triangles | 2518 |
| Fabric mass | 0.115 kg (115.0 g) |
| Stretch constraints | 3924 |
| Bend constraints | 3628 |
| Stitch constraints | 106 |
| Simulated time | 2.00 s |
| Bounds Y | 0.851 .. 1.479 m |
| Stitch gap max / mean | 0.650 mm / 0.031 mm |
| Stretch error mean | 0.938% |
| Stretch error max | 65.968% (local sleeve-cap short edges; see DECISIONS.md D-22) |
| Final max speed | 0.075 m/s |
| Result JSON size | 251,662 bytes |
| PNG size (1200 x 1500) | 584,806 bytes |
| Screenshot PNG size (1600 x 1000) | 544,301 bytes |

### Determinism observed

All three T-shirt result JSON files were byte-identical:

```text
a0e67a4f9ea3fe043640577fd9396d44a08ed82e5d3d8c69eb2fc0b7baaa2891  tshirt-1.sim.json
```

This confirms determinism on this machine and build only; cross-architecture bit equality is not claimed.

### What this does not measure

- Release-build timings for v0.2.0 (only the dev profile was timed here).
- Hardware GPU rendering, windowed frame rate, or interactive latency; llvmpipe is software Vulkan.
- Memory use, startup time, or larger garments and finer meshes.
- Accuracy against real fabric tests.

## v0.1.0 measurements (2026-12-17)

### Machine and build

- **Date:** 2026-12-17
- **Machine:** Freebuff cloud VM, host `w9cpnext4o`
- **CPU (as exposed):** 2 vCPUs on an AMD Ryzen 7 3800X 8-Core Processor (`/proc/cpuinfo` model name)
- **RAM:** 3.8 GiB total
- **OS / kernel:** Ubuntu 24.04.5 LTS, Linux 7.0.0-38-generic x86_64
- **Toolchain:** rustc 1.100.1 (20ddd0171 2026-11-25), cargo 1.100.1
- **Build:** `cargo build --release --locked -p muslin-cli`, release profile with `lto = "thin"`, `codegen-units = 1`, `strip = true`
- **Binary size at measurement:** 1,698,736 bytes
- **GPU:** none used; the core, CLI, MCP server, and SVG preview run on the CPU

### Workload

```sh
for i in 1 2 3 4 5; do
  target/release/muslin simulate examples/two-panel-drape.muslin \
    --steps 180 --spacing 25 \
    --save-result /tmp/muslin-bench/drape-$i.sim.json \
    --summary /tmp/muslin-bench/drape-$i.summary.json \
    --obj /tmp/muslin-bench/drape-$i.obj \
    --preview /tmp/muslin-bench/drape-$i.svg
done
```

The pattern is the committed two-panel drape: two 300 x 500 mm panels sewn along a centre seam, pinned along both top edges, 150 g/m² areal density, default solver settings (120 Hz, 2 substeps, 8 iterations, gravity 9.81 m/s², bend stiffness 0.15, friction 0.35, drag 0.8/s, ground at y = 0). Simulated time is 1.50 s.

### Raw runs

`timings_ms.simulation` is measured inside the CLI around the `simulate` call with `std::time::Instant`. `timings_ms.total` covers the solver plus writing the result JSON, OBJ, and SVG, stopping just before the summary file is written. Runs were sequential in a shared cloud VM with no CPU pinning.

| Run | Solver (ms) | Command total (ms) |
| --- | ---: | ---: |
| 1 | 124.745 | 126.572 |
| 2 | 125.319 | 127.138 |
| 3 | 124.748 | 126.606 |
| 4 | 125.524 | 127.501 |
| 5 | 129.981 | 131.794 |
| **Median** | **125.319** | **127.138** |
| Min / max | 124.745 / 129.981 | 126.572 / 131.794 |

### Work and result quality

| Metric | Value |
| --- | ---: |
| Particles | 546 |
| Triangles | 960 |
| Pinned particles | 26 |
| Stretch constraints | 1504 |
| Bend constraints | 1372 |
| Stitch constraints | 21 |
| Time steps x substeps x iterations | 180 x 2 x 8 |
| Simulated time | 1.50 s |
| Fabric mass | 0.045 kg (45.0 g) |
| Ground-contact particles at end (within 0.1 mm) | 260 |
| Mean drop | 0.1672 m (16.7 cm) |
| Min / max Y at end | 0.000 / 0.220 m |
| Max stretch error | 0.833% (ratio 0.008327) |
| Mean stretch error | 0.100% (ratio 0.001004) |
| Max / mean stitch gap | 0.000 mm / 0.000 mm |
| Max speed at end | 0.054 m/s |

Output sizes from the run: result JSON 95,274 bytes, OBJ 60,544 bytes, SVG 139,244 bytes.

### Determinism observed

All five result JSON files were byte-identical. SHA-256 of the result file:

```text
9fa65e664e4606b521c22913032b081bd0af90e4e82300b6ed5869b6f3c0ad30  drape.sim.json
```

SHA-256 of the OBJ from the same run:

```text
0abe8b8c9080a91b5bb11dc3eacfd3e93a1c647c90849052096414e4b9746e78  drape.obj
```

The result JSON contains no timing values, so the deterministic physics result can be checked independently of wall-clock noise. This confirms determinism on this machine and build only; cross-architecture bit equality is not claimed.

### What this does not measure

- Memory use, peak allocation, or startup time.
- Debug builds, other CPUs, other operating systems, or other Rust versions.
- Larger patterns, finer spacing, more substeps/iterations, or longer runs.
- GUI frame rate, GPU rendering, or PBR performance; there was no GUI in v0.1.0 (v0.2.0 measurements are above).
- Accuracy against real fabric tests; the solver is a PBD geometric model, not a calibrated cloth engineering model.

A different machine will produce different timings. If you add performance work, add a new dated section or document with the machine, command, raw runs, and build profile.

## v0.7.0 measurements (2026-12-17)

### Machine and build

- **Date:** 2026-12-17
- **Machine:** Freebuff cloud VM, host `w9cpnext4o`
- **CPU (as exposed):** 4 vCPUs on an AMD Ryzen 7 3800X 8-Core Processor (`/proc/cpuinfo` model name)
- **RAM:** 7.8 GiB total (`MemTotal` 8,126,620 kB)
- **OS / kernel:** Ubuntu 24.04.5 LTS, Linux 7.0.0-38-generic x86_64
- **Toolchain:** rustc 1.100.1 (20ddd0171 2026-11-25), cargo 1.100.1 (3acc79c0f 2026-11-05)
- **Build:** release profile (`cargo build --release --offline`; workspace `[profile.release] lto = "thin"`, `codegen-units = 1`, `strip = true`)
- **Graphics adapter:** llvmpipe (LLVM 17.0.6, 256 bits) (Vulkan, Cpu) via Mesa lavapipe; no hardware GPU is exposed
- **Display:** none

### Workloads and commands

All timings are wall-clock time around the whole process, measured with `date +%s%N` in bash, three runs each. The input is the T-shirt avatar result (`tshirt.muslin`, avatar, 40 steps, spacing 38 mm, 8 frames, denim body, knit-jersey sleeves; 648 vertices, 1,092 triangles).

```sh
# Simulate and write result JSON + OBJ + FBX + glTF + GLB + mesh report
./target/release/muslin simulate /tmp/v07/show/tshirt.muslin --avatar --steps 40 \
  --spacing 38 --frames 8 --fabric denim \
  --piece-fabric sleeve_right=knit_jersey --piece-fabric sleeve_left=knit_jersey \
  --save-result /tmp/v07/perf/sim.json --obj /tmp/v07/perf/sim.obj \
  --fbx /tmp/v07/perf/sim.fbx --gltf /tmp/v07/perf/sim.gltf \
  --glb /tmp/v07/perf/sim.glb --mesh-report /tmp/v07/perf/sim-report.json

# Export all four mesh formats + diagnostics from the saved result (seam-aware UVs)
./target/release/muslin export /tmp/v07/show/tshirt.sim.json \
  --obj /tmp/v07/perf/a.obj --fbx /tmp/v07/perf/a.fbx \
  --gltf /tmp/v07/perf/a.gltf --glb /tmp/v07/perf/a.glb \
  --mesh-report /tmp/v07/perf/a.json

# Same with QEM decimation to 250 triangles
./target/release/muslin export /tmp/v07/show/tshirt.sim.json --decimate 250 \
  --obj /tmp/v07/perf/d.obj --fbx /tmp/v07/perf/d.fbx \
  --gltf /tmp/v07/perf/d.gltf --glb /tmp/v07/perf/d.glb \
  --mesh-report /tmp/v07/perf/d.json

# Same with decimation to 250 triangles and uniform remesh at 50 mm
./target/release/muslin export /tmp/v07/show/tshirt.sim.json --decimate 250 \
  --remesh uniform --remesh-edge-mm 50 \
  --obj /tmp/v07/perf/r.obj --fbx /tmp/v07/perf/r.fbx \
  --gltf /tmp/v07/perf/r.gltf --glb /tmp/v07/perf/r.glb \
  --mesh-report /tmp/v07/perf/r.json

# Import an exported OBJ and rewrite it as ASCII FBX
./target/release/muslin import-mesh /tmp/v07/perf/a.obj --output /tmp/v07/perf/rt.fbx
```

### Results

| Workload | Run 1 | Run 2 | Run 3 | Median |
| --- | ---: | ---: | ---: | ---: |
| Simulate + result JSON + OBJ/FBX/glTF/GLB + report | 131 ms | 135 ms | 132 ms | 132 ms |
| Export OBJ + FBX + glTF + GLB + report (seam-aware UVs) | 30 ms | 31 ms | 30 ms | 30 ms |
| Export all four + report, decimate to 250 triangles | 971 ms | 997 ms | 943 ms | 971 ms |
| Export all four + report, decimate 250 + uniform remesh 50 mm | 916 ms | 943 ms | 1019 ms | 943 ms |
| `import-mesh` OBJ -> ASCII FBX | 4 ms | 4 ms | 4 ms | 4 ms |

Output sizes from the unprocessed export: OBJ 93,942 bytes, FBX 156,636 bytes, glTF 126,574 bytes, GLB 96,212 bytes, diagnostics JSON 2,020 bytes. Decimated export: OBJ 25,789 bytes, FBX 45,048 bytes, glTF 20,133 bytes, GLB 15,804 bytes, diagnostics JSON 2,070 bytes. Decimated + remeshed export: OBJ 34,439 bytes, FBX 59,039 bytes, glTF 25,590 bytes, GLB 19,896 bytes, diagnostics JSON 2,072 bytes.

Measured quality from the same runs (see [EXPORT.md](EXPORT.md) for the full tables): seam-aware UVs have mean stretch 0.1464 and mean area error 0.1609 versus shelf 0.3084 and 0.2831; decimation to 250 triangles gives 250 triangles / 207 vertices, seam edges 132 kept, boundary edges 196 -> 156, mean edge 0.0425 -> 0.0871 m, area ratio 0.9658, normal deviation mean 26.64 degrees / p95 114.68 degrees.

### What this does not measure

- Memory use, peak allocation, or startup time.
- Debug builds, other CPUs, other operating systems, or other Rust versions.
- Larger patterns, finer spacing, or other decimation targets; the decimation timings are for one 1,092-triangle T-shirt result.
- Blender import or render time; the Blender check is a functional load check, not a benchmark.
- Hardware GPU rendering or windowed frame rate; the VM has no display server or hardware GPU.

A different machine will produce different timings. These numbers are local wall times on the named machine, not a benchmark or a speedup claim.

## v1.9.0 measurements (2026-12-22, host `k11fifbu5e`)

Machine: `k11fifbu5e`, 2 logical CPUs, AMD Ryzen 7 3800X 8-Core Processor, linux x86_64, release build, Muslin 1.9.0. Wall time is the process wall median of 10 runs measured from Python around the release CLI binary (includes process start); range in parentheses.

| Release CLI operation | Wall ms (median) | Range ms |
| --- | ---: | ---: |
| `grade apply` ensemble M -> XXL | 4.440 | 4.102-5.491 |
| `grade nest` ensemble, 6 sizes | 5.544 | 5.456-7.642 |
| `export-pattern` ensemble -> SVG | 4.859 | 3.143-7.485 |
| `export-pattern` ensemble -> DXF | 5.872 | 2.814-9.471 |
| `import-motion walk.bvh` | 2.652 | 2.468-9.355 |
| `import-motion wave.fbx` | 3.229 | 3.120-3.706 |
| `retime-motion` BVH 1.5x, 60 fps | 2.902 | 2.869-3.198 |
| `blend-motion` walk.bvh + wave.fbx, weight 0.5 | 4.057 | 4.028-4.636 |
| `retarget-motion` walk.bvh onto T-shirt result rig, speed 1.25 | 14.596 | 11.970-26.486 |

Fixed benchmark scenes (5 runs, wall ms median; report `docs/benchmarks/v1.9.0.json` and `.md`): `tshirt_avatar_60` 182.3, `layered_outfit_avatar_40` 142.8, `ensemble_trims_avatar_60` 606.2, `stack_three_layer_flat_60` 61.8, `pressure_layers_1` 73.5, `pressure_layers_2` 148.6, `pressure_layers_3` 223.1, `motion_still_45` 53.0, `motion_walk_45` 52.9, `motion_turn_45` 53.1. The four v1.7 reference hashes are unchanged. v1.9.0 has no solver change and claims no speedup; timings on the same VM differ from the v1.8.0 run by normal run-to-run variation. No cross-machine or competitor comparison is claimed.

Sample content: `examples/patterns/muslin_sample_tee.svg` and `.dxf` each hold 2 pieces, 1 hole, 2 grain lines, and 2 sewing relations; `examples/motion/walk.bvh` and `wave.fbx` each hold 13 joints/models and 31 frames at 30 fps. `export-pattern` of the ensemble produced 5 pieces, 6 pleats, 8 darts, and a 41,309-byte SVG.
