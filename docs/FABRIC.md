# Fabric presets

Muslin v0.3.0 ships eight fabric presets. A preset sets the material values the position-based solver uses for one simulation. You can override `--thickness` and `--shear-stiffness` on the CLI/MCP; all other values come from the preset.

**Honesty note:** no value in this table was measured in a laboratory or against a tensile-test machine. Density and thickness are typical commercial reference values chosen to be plausible. Stretch, bend, shear, friction, and drag are **tuned by eye** against the repository's drape, T-shirt, and layered scenes so the presets look and behave distinctly. Treat them as practical starting points, not certifiable material data. The "Source" column marks each group.

## Values

| Preset | CLI / MCP id | Density (g/m²) | Thickness (mm) | Stretch stiffness | Bend stiffness | Shear stiffness | Friction | Drag (1/s) |
| --- | --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| Cotton poplin | `cotton-poplin` (alias `cotton_poplin`) | 150 — typical commercial reference | 0.25 — typical commercial reference | 1.00 — tuned by eye | 0.15 — tuned by eye | 0.35 — tuned by eye | 0.35 — tuned by eye | 0.80 — tuned by eye |
| Denim | `denim` | 380 — typical commercial reference | 0.85 — typical commercial reference | 0.98 — tuned by eye | 0.72 — tuned by eye | 0.80 — tuned by eye | 0.55 — tuned by eye | 0.60 — tuned by eye |
| Silk | `silk` | 65 — typical commercial reference | 0.12 — typical commercial reference | 0.88 — tuned by eye | 0.04 — tuned by eye | 0.22 — tuned by eye | 0.18 — tuned by eye | 1.00 — tuned by eye |
| Knit jersey | `knit-jersey` (alias `knit_jersey`) | 180 — typical commercial reference | 0.45 — typical commercial reference | 0.62 — tuned by eye | 0.06 — tuned by eye | 0.18 — tuned by eye | 0.42 — tuned by eye | 0.80 — tuned by eye |
| Wool | `wool` | 300 — typical commercial reference | 0.70 — typical commercial reference | 0.92 — tuned by eye | 0.42 — tuned by eye | 0.50 — tuned by eye | 0.50 — tuned by eye | 0.70 — tuned by eye |
| Leather | `leather` | 650 — typical commercial reference | 1.10 — typical commercial reference | 0.96 — tuned by eye | 0.85 — tuned by eye | 0.80 — tuned by eye | 0.60 — tuned by eye | 0.50 — tuned by eye |
| Organza | `organza` | 35 — typical commercial reference | 0.08 — typical commercial reference | 0.90 — tuned by eye | 0.12 — tuned by eye | 0.70 — tuned by eye | 0.25 — tuned by eye | 1.10 — tuned by eye |
| Neoprene | `neoprene` | 420 — typical commercial reference | 2.00 — typical commercial reference | 0.82 — tuned by eye | 0.60 — tuned by eye | 0.65 — tuned by eye | 0.65 — tuned by eye | 0.60 — tuned by eye |

JSON stores the preset id with underscores: `cotton_poplin`, `knit_jersey`. The CLI value parser accepts hyphenated and underscored forms; MCP `fabric` accepts the same aliases through `FabricKind::from_str`.

Source of truth: [`crates/muslin-core/src/fabric.rs`](../crates/muslin-core/src/fabric.rs). If the code and this table disagree, the code wins and this table is a bug.

## What each value does in the solver

- **Density (g/m²):** areal mass. Each particle's mass is `piece_area * density / particle_count`. Heavier fabric resists wind and pressure acceleration more, because both divide by mass.
- **Thickness (mm):** added to the self-collision separation target (`margin + thickness + layer_gap * layer_difference`) and to the initial layer spacing.
- **Stretch stiffness (0..1):** projection factor for structural stretch edges. 1.0 means near-inextensible; lower values allow stretch.
- **Bend stiffness (0..1):** projection factor for opposite-vertex bend pairs. Crease constraints use `0.30 + 0.70 * bend_stiffness`, so folds and darts stay crisper on stiff fabric.
- **Darts:** a full two-leg dart closes the wedge between its legs in the rest shape (particles inside the wedge map onto the dart axis with a small lift, and the legs get crease pairs). Crease stiffness uses the same `0.30 + 0.70 * bend_stiffness` rule, so stiff fabrics hold a sharper dart crease. A legacy straight `dart` internal line has no legs and adds only the old fold constraint. **Sewing timing:** stitch constraints from sewing relations use a zero-rest distance; explicit `start_step`/`release_step` timing changes when a stitch is enforced and released, not its rest length.
- **Shear stiffness (0..1):** extra projection on bias-oriented triangle edges (edges at roughly 45° to the grainline).
- **Friction (0..1):** used for ground contact, body contact, and tangential damping between cloth layers in self-collision contact. It is a velocity damping factor, not a calibrated Coulomb coefficient.
- **Drag (1/s):** linear air drag factor applied every substep (`v *= 1 / (1 + drag * dt)`). Wind drag itself uses `0.5 * 1.225 * wind_drag_coefficient * area * |v_rel| * v_rel / mass`, with `wind_drag_coefficient = 1.2` by default.

Density and thickness are deliberately reasonable order-of-magnitude values, not measured swatches. Stiffness, friction, and drag were adjusted by comparing renders and metrics of the drape, T-shirt, and layered showcase scenes; see [PERFORMANCE.md](PERFORMANCE.md) for the measured solver results on the showcase configurations.

## Qualitative expectations

These are qualitative behaviours from the tuned presets, checked by the test suite (`fabric_presets_parameterize_material_and_affect_simulation`) and the showcase scenes:

- **Silk and knit jersey** bend and fold much more easily than denim or leather. Knit jersey has the lowest stretch stiffness, so it stretches most under load.
- **Denim and leather** hold shape and resist shear; leather is the heaviest and thickest woven-like preset.
- **Organza** is very light with high shear stiffness, so it is crisp but easily moved by wind.
- **Neoprene** is thick, heavy, and moderately stiff; it is a reasonable starting point for padded or insulated pieces under pressure.
- **Cotton poplin** is the default preset.

These are not claims of physical accuracy. For a real material you would need measured swatch data, a calibrated constitutive model, and validation against physical tests; Muslin's PBD solver is a deterministic geometric drape model.

## v1.4.0 built-in preset library

Muslin ships 20 fabric presets in seven categories. Each preset carries density, thickness, stretch, bend, shear, colour, a one-line description, tags, and search aliases. Search matches name, category, tags, description, and aliases.

| Preset | Category | Density | Thickness |
| --- | --- | ---: | ---: |
| Cotton poplin | Woven basics | 150 g/m2 | 0.25 mm |
| Linen | Woven basics | 170 g/m2 | 0.35 mm |
| Crepe | Woven basics | 130 g/m2 | 0.30 mm |
| Denim | Heavy woven | 380 g/m2 | 0.85 mm |
| Corduroy | Heavy woven | 340 g/m2 | 0.80 mm |
| Canvas | Heavy woven | 400 g/m2 | 0.90 mm |
| Tweed | Heavy woven | 360 g/m2 | 0.85 mm |
| Silk | Sheer and drape | 65 g/m2 | 0.12 mm |
| Organza | Sheer and drape | 35 g/m2 | 0.08 mm |
| Chiffon | Sheer and drape | 30 g/m2 | 0.08 mm |
| Satin | Sheer and drape | 110 g/m2 | 0.18 mm |
| Tulle | Sheer and drape | 25 g/m2 | 0.10 mm |
| Knit jersey | Knit | 180 g/m2 | 0.45 mm |
| Fleece | Knit | 280 g/m2 | 1.60 mm |
| Wool | Wool and pile | 300 g/m2 | 0.70 mm |
| Flannel | Wool and pile | 260 g/m2 | 0.60 mm |
| Velvet | Wool and pile | 320 g/m2 | 0.90 mm |
| Leather | Coated and rubber | 650 g/m2 | 1.10 mm |
| Neoprene | Coated and rubber | 420 g/m2 | 2.00 mm |
| Nylon | Synthetic | 70 g/m2 | 0.15 mm |

Use `muslin fabric list`, `muslin fabric show NAME`, MCP `search_fabrics`, or the editor Physics panel Fabric library. The library is built in and read-only. Pieces on different layers use their own thickness in cross-layer collision.

## v1.5.0 trim materials

Trim `material` (CLI `--material`, MCP `material`, editor Material combo) accepts any of the 20 fabric presets. The preset supplies the rendered body material for that trim; it does not change the cloth solver. The ensemble template uses Denim for the zipper, Leather for the buttons, and Silk for the neckline piping. Thread bars, zipper teeth, slider, and pull always use the shared cream `trim_thread` material.

## v1.6.0 note

No fabric presets were added or changed in v1.6.0. Trim materials still select one of the 20 presets for rendered trim bodies; trim collision volumes and zipper opening are geometric and do not depend on the trim material. Button and zipper colliders push cloth particles out by projection with a 0.4 mm margin; fabric stretch/bend/shear drive the cloth response around them.

## v1.7.0 note

No fabric presets were added or changed in v1.7.0. Rigid trim bodies use fixed solver constants for gravity, tether spring, and collision/friction; the cloth response around them still comes from the active fabric's stretch/bend/shear/friction values. Zipper per-tooth opening is geometric and independent of trim material. The measured v1.7.0 trim cost on the `ensemble` scene is in [PERFORMANCE.md](PERFORMANCE.md#v170-measurements-2026-12-22) and does not claim fabric-lab accuracy.

## v1.8.0 note: per-layer fabric and pressure

No fabric preset values changed in v1.8.0. Layers can now override the active fabric preset independently in `SimConfig.layer_settings` (`LayerSetting { layer, fabric, pressure_scale }`), through CLI `--layer-fabric LAYER=FABRIC` / `--layer-pressure LAYER=SCALE`, MCP `run_simulation.layer_settings`, or the editor Layer stack panel. A per-piece fabric override (`piece_fabrics`) still takes precedence over its layer fabric. Layer pressure is a multiplier in 0..=2 applied to `pressure_pa` (`pressure_pa * pressure_scale`) for particles on that layer, giving padded, puffer-style inflation while the layer gap and thickness keep layers separated in collision. Layer settings live in simulation configuration, not in the `.muslin` pattern schema. The fixed layered benchmark `pressure_layers_1/2/3` uses cotton poplin 1.0x, wool 1.5x, and denim 2.0x at 12 Pa; measured cost is in [PERFORMANCE.md](PERFORMANCE.md#v180-measurements-2026-12-22).
