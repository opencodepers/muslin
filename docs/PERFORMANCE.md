# Measured performance

This page records only measurements taken on this build machine. It is not a benchmark against other hardware and makes no cross-machine or speedup claims.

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
