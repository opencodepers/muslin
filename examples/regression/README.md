# Regression scene pack

Eight scene files for the v0.5.0 solver-hardening checks. Each file is a JSON object:

- `name`: unique scene name.
- `description`: short note about what the scene exercises.
- `pattern`: pattern path relative to this folder.
- `config`: partial `SimConfig` JSON; a `fabric` string applies that preset first, then other fields override it. `body_size` uses `small`, `medium`, or `large`.

Scenes cover T-shirt cotton, layered wool T-pose, pleated skirt denim, high-wind silk, high-pressure organza with implicit pressure, stretchy knit with custom measurements and pose blend, fast/tight silk with self-collision, and layered per-piece fabric overrides.

Run from the repository root:

```sh
./target/release/muslin regression --dir examples/regression --runs 2
./target/release/muslin regression --dir examples/regression --runs 2 --json --out report.json
```

The command exits nonzero if any scene is nondeterministic or unstable. A scene is stable when all positions are finite, the largest absolute coordinate is at most 25 m, final max speed is at most 100 m/s, and mean stretch error is below 0.5. The hash is FNV-1a 64 over nanometre-quantised final positions and counts. To compare solvers, add `"solver": "xpbd"` to a scene's `config` (default is `pbd`).
