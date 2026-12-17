# Measured performance

This page records only measurements taken on this build machine. It is not a benchmark against other hardware and makes no cross-machine or speedup claims.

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
