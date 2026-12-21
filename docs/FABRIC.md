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
