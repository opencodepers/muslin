//! Pattern import of notch, seam-allowance and grainline metadata in SVG and DXF.
//!
//! Fixtures `examples/patterns/metadata_sample.svg` and `.dxf` carry the same two-piece
//! pattern without embedded Muslin JSON, so the metadata parser itself is exercised.

use muslin_core::pattern_import::{
    import_pattern_file, import_pattern_str, PatternFormat, PatternImportOptions,
};
use muslin_core::{export_pattern_dxf, export_pattern_svg, InternalLineKind, NotchKind};
use std::path::PathBuf;

fn examples_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../examples/patterns")
}

fn strip_svg_metadata(svg: &str) -> String {
    let start = svg.find("<metadata id=\"muslin-pattern-json\">").unwrap();
    let end = svg.find("</metadata>").unwrap() + "</metadata>".len();
    format!("{}{}", &svg[..start], &svg[end..])
}

fn strip_dxf_metadata(dxf: &str) -> String {
    let lines: Vec<&str> = dxf.lines().collect();
    let mut out = String::new();
    let mut i = 0usize;
    while i < lines.len() {
        if i + 1 < lines.len() && lines[i].trim() == "999" {
            let value = lines[i + 1].trim();
            if value == "MUSLIN_JSON:" || value.starts_with("MUSLIN_JSON+:") {
                i += 2;
                continue;
            }
        }
        out.push_str(lines[i]);
        out.push('\n');
        i += 1;
    }
    out
}

#[test]
fn svg_and_dxf_metadata_fixtures_import_outlines_notches_allowances_and_grainlines() {
    let options = PatternImportOptions::default();
    for name in ["metadata_sample.svg", "metadata_sample.dxf"] {
        let (pattern, report) =
            import_pattern_file(&examples_dir().join(name), &options).expect("import fixture");
        pattern.validate().expect("imported fixture validates");
        assert_eq!(report.piece_count, 2, "{name}");
        assert_eq!(report.grainline_count, 1, "{name}");
        assert_eq!(report.notch_count, 1, "{name}");
        assert_eq!(report.seam_allowance_count, 3, "{name}");
        assert_eq!(pattern.notches.len(), 1, "{name}");
        if name.ends_with(".dxf") {
            assert_eq!(report.annotation_count, 1, "{name}");
            assert_eq!(pattern.annotations[0].text, "ignored label", "{name}");
        } else {
            assert_eq!(report.annotation_count, 0, "{name}");
        }
        let notch = &pattern.notches[0];
        assert_eq!(notch.id, "notch-1", "{name}");
        assert_eq!(notch.piece, "front", "{name}");
        assert_eq!(notch.segment, "p0", "{name}");
        assert_eq!(notch.kind, NotchKind::V, "{name}");
        assert!((notch.t - 0.4).abs() < 1e-9, "{name}");
        assert!((notch.depth_mm - 9.5).abs() < 1e-9, "{name}");
        assert_eq!(notch.label.as_deref(), Some("center"), "{name}");
        let front_default = pattern
            .seam_allowances
            .iter()
            .find(|rule| rule.piece == "front" && rule.segment.is_none())
            .expect("front default allowance");
        assert!((front_default.allow_mm - 12.0).abs() < 1e-9, "{name}");
        let front_edge = pattern
            .seam_allowances
            .iter()
            .find(|rule| rule.piece == "front" && rule.segment.as_deref() == Some("p1"))
            .expect("front edge allowance");
        assert!((front_edge.allow_mm - 8.0).abs() < 1e-9, "{name}");
        let back_default = pattern
            .seam_allowances
            .iter()
            .find(|rule| rule.piece == "back" && rule.segment.is_none())
            .expect("back default allowance");
        assert!((back_default.allow_mm - 10.0).abs() < 1e-9, "{name}");
        let grain_count = pattern
            .pieces
            .iter()
            .flat_map(|piece| piece.internal_lines.iter())
            .filter(|line| line.kind == InternalLineKind::Grainline)
            .count();
        assert_eq!(grain_count, 1, "{name}");
        if name.ends_with(".svg") {
            assert_eq!(
                report.ignored_metadata,
                vec![
                    "SVG attribute data-ignored",
                    "SVG element text",
                    "SVG element title",
                    "SVG presentation attribute fill",
                ],
                "{name}"
            );
        } else {
            assert_eq!(
                report.ignored_metadata,
                vec!["DXF group code 62", "DXF header $ACADVER"],
                "{name}"
            );
        }
    }
}

#[test]
fn exported_pattern_round_trips_and_stripped_exports_keep_markings() {
    let options = PatternImportOptions::default();
    for fixture in ["metadata_sample.svg", "metadata_sample.dxf"] {
        let (pattern, _) = import_pattern_file(&examples_dir().join(fixture), &options).unwrap();
        let (svg, dxf) = (export_pattern_svg(&pattern), export_pattern_dxf(&pattern));
        for (text, fmt, stripped) in [
            (svg.clone(), PatternFormat::Svg, strip_svg_metadata(&svg)),
            (dxf.clone(), PatternFormat::Dxf, strip_dxf_metadata(&dxf)),
        ] {
            // Embedded metadata restores the whole pattern document.
            let (embedded, report) = import_pattern_str(&text, "embedded", fmt, &options).unwrap();
            assert_eq!(
                embedded.pieces.len(),
                pattern.pieces.len(),
                "{fixture} {fmt:?}"
            );
            assert_eq!(embedded.notches, pattern.notches, "{fixture} {fmt:?}");
            assert_eq!(
                embedded.seam_allowances, pattern.seam_allowances,
                "{fixture} {fmt:?}"
            );
            assert_eq!(embedded.sewing, pattern.sewing, "{fixture} {fmt:?}");
            assert_eq!(
                report.notch_count,
                pattern.notches.len(),
                "{fixture} {fmt:?}"
            );
            assert_eq!(
                report.seam_allowance_count,
                pattern.seam_allowances.len(),
                "{fixture} {fmt:?}"
            );

            // Drawings whose embedded JSON was stripped still carry the markings as
            // ordinary SVG data attributes / DXF layer and XDATA metadata.
            let (plain, plain_report) =
                import_pattern_str(&stripped, "stripped", fmt, &options).unwrap();
            plain.validate().expect("stripped import validates");
            assert_eq!(
                plain.pieces.len(),
                pattern.pieces.len(),
                "{fixture} {fmt:?}"
            );
            assert_eq!(plain.notches, pattern.notches, "{fixture} {fmt:?}");
            let mut expected = pattern.seam_allowances.clone();
            let mut actual = plain.seam_allowances.clone();
            let sort = |list: &mut Vec<muslin_core::SeamAllowanceRule>| {
                list.sort_by(|a, b| {
                    (&a.piece, &a.segment, a.allow_mm.to_bits()).cmp(&(
                        &b.piece,
                        &b.segment,
                        b.allow_mm.to_bits(),
                    ))
                });
            };
            sort(&mut expected);
            sort(&mut actual);
            assert_eq!(actual, expected, "{fixture} {fmt:?}");
            assert_eq!(plain_report.notch_count, 1, "{fixture} {fmt:?}");
            assert_eq!(plain_report.seam_allowance_count, 3, "{fixture} {fmt:?}");
            let grain_count = plain
                .pieces
                .iter()
                .flat_map(|piece| piece.internal_lines.iter())
                .filter(|line| line.kind == InternalLineKind::Grainline)
                .count();
            assert_eq!(grain_count, 1, "{fixture} {fmt:?}");
        }
    }
}
