# Seam ease and gather: stitch distribution before and after

Test: `cargo test -p muslin-core --test seam_ease_distribution -- --nocapture`

Scene: built-in T-shirt template, first sewing relation. One outline point on the B seam is
moved by (+60, +60) mm so the pair has a real length difference (A 390.0 mm, B 454.0 mm).
Mesh spacing 20 mm, flatten tolerance 0.2 mm. "Before" is the old behaviour (`None`,
equal-fraction sampling). "After" is the new absorber mapping in
`muslin-core/src/mesh.rs` (`SewingRelation.ease`). Spacing is the arc-length gap along a
seam between consecutive matched particles, in millimetres.

| Choice | Stitches | Seam A spacing min / mean / max (mm) | Seam B spacing min / mean / max (mm) |
| --- | ---: | --- | --- |
| none (legacy equal fractions) | 21 | 19.50 / 19.50 / 19.50 | 19.74 / 22.70 / 39.48 |
| A ease | 24 | 19.50 / 19.50 / 19.50 | 19.74 / 19.74 / 19.74 |
| A gather | 24 | 19.50 / 22.94 / 39.00 | 19.74 / 19.74 / 19.74 |
| B ease | 21 | 19.50 / 19.50 / 19.50 | 19.74 / 23.89 / 39.48 |
| B gather | 21 | 19.50 / 19.50 / 19.50 | 19.74 / 28.37 / 39.48 |

What the numbers show:

- **Legacy vs A ease:** all particles of seam B are stitched, so the stitch count rises
  from 21 to 24 and seam B spacing becomes even (19.74 mm everywhere, no 39.48 mm gap).
- **A gather vs A ease:** the same 24 stitches, but seam A spacing now varies from 19.50 to
  39.00 mm (mean 22.94) because the extra material bunches into two gather bands; ease keeps
  seam A at 19.50 mm.
- **B gather vs B ease (and legacy):** seam B spacing varies more (mean 28.37 mm, 19.74 to
  39.48 mm) than ease (mean 23.89 mm) and legacy (mean 22.70 mm): the fullness is
  concentrated instead of spread.
- **Simulation proof:** 16 steps with the avatar on, 40 mm spacing, 6 iterations, 6
  substeps: easiest-vs-gather final particle positions differ by up to 39.179187 mm. The
  seam choice moves the cloth, not only the report.
- **Save/open stability:** the same test serialises the pattern with `a_gather`, reads it
  back with `Pattern::from_str`, remeshes it and asserts identical `stitch_pairs`, stitch
  counts and spacing reports.

Both clients call the same `muslin_core` mesher and solver, so the desktop editor and the
browser build get the same pairs and spacing for the same pattern. The browser host test
`seam_ease_and_gather_change_web_stitch_distribution` in `crates/muslin-web/src/lib.rs`
checks the A-ease vs A-gather distribution and different final positions through the wasm
ABI (`tm_pattern_json`, `tm_load_pattern`, `tm_simulate`).

Limit: the mapping works on mesh particles of the two seam boundaries. Ease uses one smooth
monotonic band (slope 0.75..1.25), gather uses two periodic bands (slope above 0.15) so the
ends still meet exactly; it is a deterministic stitch-distribution model, not a cloth
buckling model for gathers.
