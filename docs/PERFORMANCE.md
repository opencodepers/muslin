# Performance log

This file records measurements only for the machine and workload named. Nothing here is a benchmark suite or a promise for other hardware. Update it only with a fresh measurement and keep the raw runs.

## Measurement: 2026-12-17, two-panel drape

**Machine:** Freebuff cloud VM, host `w9cpnext4o`. Ubuntu 24.04.5 LTS, Linux 7.0.0-38-generic x86_64. CPU exposed as AMD Ryzen 7 3800X, 2 vCPUs. 3.8 GiB RAM. Rust `rustc 1.100.1`, `cargo 1.100.1`.

**Build:** `cargo build --release --locked -p muslin-cli`, release profile with `lto = "thin"`, `codegen-units = 1`, `strip = "symbols"`. No CPU pinning, no environment tuning.

**Workload:** `examples/two-panel-drape.muslin` (two 300 x 500 mm panels, one centre seam, both top edges pinned), default simulation settings: 180 steps, dt 1/120 s, 2 substeps, 8 iterations, 25 mm spacing, 0.2 mm flatten tolerance, 0.22 m drop height, 9.81 m/s2 gravity, 0.35 friction, 0.8 /s drag, 150 g/m2 density, stretch 1.0, bend 0.15.

**Command per run:**

```sh
/usr/bin/time -f "wall %e s, user %U s, sys %S s" \
  ./target/release/muslin simulate examples/two-panel-drape.muslin \
  --steps 180 --spacing 25 \
  --save-result "$OUT/drape.sim.json" \
  --summary "$OUT/drape.summary.json" \
  --obj "$OUT/drape.obj" \
  --preview "$OUT/drape.svg"
```

The CLI measures solver time with `std::time::Instant` around `simulate_pattern`. The per-run timings below are copied from its summary JSON (`timings_ms.simulation` and `timings_ms.total`). `total` includes solver, result serialization and writing, OBJ, SVG preview, and writing the preview; the summary file is written after `total` is measured, so its own write is excluded.

**Mesh and constraints:** 546 particles, 960 triangles, 26 pinned particles, 1504 stretch constraints, 1372 bend constraints, 21 stitch constraints, 1 sewing relation. Total piece area 0.3000 m2, fabric mass 0.045 kg.

### Timings from the CLI summary, five sequential runs

| Run | Solver `timings_ms.simulation` (ms) | Whole command `timings_ms.total` (ms) |
| --- | ---: | ---: |
| 1 | 125.570 | 126.572 |
| 2 | 124.745 | 131.794 |
| 3 | 129.981 | 129.661 |
| 4 | 125.319 | 127.138 |
| 5 | 125.168 | 126.723 |
| **Median** | **125.319** | **127.138** |
| **Range** | 124.745-129.981 | 126.572-131.794 |

Whole-command wall time from `/usr/bin/time` is in the same range; the summary timing is the more precise source and is the one quoted in the README.

### Determinism

All five runs produced byte-identical `drape.sim.json` files (95,274 bytes), SHA-256 `9fa65e664e4606b521c22913032b081bd0af90e4e82300b6ed5869b6f3c0ad30`. All five OBJ files matched (60,544 bytes, SHA-256 `0abe8b8c9080a91b5bb11dc3eacfd3e93a1c647c90849052096414e4b9746e78`). The SVG preview is 139,244 bytes.

### Final quality metrics from the result summary

| Metric | Value |
| --- | ---: |
| Ground-contact particles | 260 |
| Mean drop | 0.167229 m |
| Final bounds min | reported in result JSON |
| Max stretch error | 0.833% |
| Mean stretch error | 0.100% |
| Max stitch gap | 0.000 mm |
| Mean stitch gap | 0.000 mm |
| Final max speed | 0.054075 m/s |
| Kinetic energy | reported in result JSON |

### What this does and does not show

- It shows one small drape on a shared cloud VM: about 0.125 s for 180 steps at 546 particles, with all outputs written in about 0.002 s more.
- It does not show performance for large garments, higher resolution, self-collision, body collision, or the GUI. It is not comparable to production garment tools.
- Timings can vary with host load. Re-run on the target machine before using these numbers for decisions.
- The measured binary was built from the same source as the release tag; source-only documentation and asset changes do not affect solver timings.

## Reproduce

```sh
cargo build --release --locked -p muslin-cli
mkdir -p /tmp/muslin-perf
for i in 1 2 3 4 5; do
  ./target/release/muslin simulate examples/two-panel-drape.muslin \
    --steps 180 --spacing 25 \
    --save-result /tmp/muslin-perf/drape.sim.json \
    --summary /tmp/muslin-perf/drape.summary.json \
    --obj /tmp/muslin-perf/drape.obj \
    --preview /tmp/muslin-perf/drape.svg >/dev/null
  jq '.timings_ms' /tmp/muslin-perf/drape.summary.json
  sha256sum /tmp/muslin-perf/drape.sim.json /tmp/muslin-perf/drape.obj
  cp /tmp/muslin-perf/drape.sim.json "/tmp/muslin-perf/run$i.sim.json"
done
cmp /tmp/muslin-perf/run1.sim.json /tmp/muslin-perf/run2.sim.json
```

## Previous measurements

None. This is the first recorded measurement.
