//! CAD-grade DXF import/export: bulge arcs, SPLINE tolerance, nested INSERT blocks,
//! TEXT annotations, HATCH refusals, and layer-name round trips through CAD tools.

use muslin_core::pattern_import::{
    import_pattern_file, import_pattern_str, PatternFormat, PatternImportOptions,
};
use muslin_core::{export_pattern_dxf, InternalLineKind};
use std::path::PathBuf;

fn examples_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../examples/patterns")
}

/// Remove the embedded Muslin JSON comment lines and all XDATA (group 1000) the way a
/// CAD application such as LibreCAD or Inkscape may rewrite the drawing.
fn strip_json_and_xdata(dxf: &str) -> String {
    let lines: Vec<&str> = dxf.lines().collect();
    let mut out = String::new();
    let mut i = 0usize;
    while i < lines.len() {
        if i + 1 < lines.len() {
            let code = lines[i].trim();
            let value = lines[i + 1].trim();
            if code == "999" && (value == "MUSLIN_JSON:" || value.starts_with("MUSLIN_JSON+:")) {
                i += 2;
                continue;
            }
            if code == "1000" {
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
fn cad_dxf_fixture_imports_bulges_splines_nested_blocks_text_and_reports_refusals() {
    let (pattern, report) = import_pattern_file(
        &examples_dir().join("cad_sample.dxf"),
        &PatternImportOptions::default(),
    )
    .expect("import CAD fixture");
    pattern.validate().expect("CAD pattern validates");

    // Two pieces: the bulged LWPOLYLINE and the nested, scaled and rotated INSERT block.
    assert_eq!(
        report.piece_count,
        2,
        "pieces: {:?}",
        pattern
            .pieces
            .iter()
            .map(|p| (&p.id, p.id.clone()))
            .collect::<Vec<_>>()
    );
    assert_eq!(report.annotation_count, 1);
    assert_eq!(pattern.annotations.len(), 1);
    assert_eq!(pattern.annotations[0].text, "CAD grade note");
    assert_eq!(pattern.annotations[0].name, "NOTES");
    assert!(pattern.annotations[0]
        .text
        .to_lowercase()
        .contains("cad grade"));

    // Bulge arc and SPLINE each report an approximation with a stated tolerance.
    assert!(
        report
            .approximations
            .iter()
            .any(|line| line.contains("bulge arcs") && line.contains("0.10 mm")),
        "approximations: {:?}",
        report.approximations
    );
    assert!(
        report
            .approximations
            .iter()
            .any(|line| line.contains("SPLINE") && line.contains("0.25 mm")),
        "approximations: {:?}",
        report.approximations
    );

    // HATCH is named as ignored and refused, and the missing block is refused.
    assert!(
        report
            .refusals
            .iter()
            .any(|line| line.contains("HATCH") && line.contains("ANSI31")),
        "refusals: {:?}",
        report.refusals
    );
    assert!(
        report
            .refusals
            .iter()
            .any(|line| line.contains("NOPE") && line.contains("not defined")),
        "refusals: {:?}",
        report.refusals
    );
    assert!(
        report
            .ignored_metadata
            .iter()
            .any(|line| line == "DXF entity HATCH"),
        "ignored: {:?}",
        report.ignored_metadata
    );

    // The bulge piece has more outline points than its four vertices because of the arc.
    let bulge = pattern
        .pieces
        .iter()
        .find(|piece| piece.id.to_lowercase().contains("bulge"))
        .expect("bulge piece");
    assert!(
        bulge.outline.segments.len() > 6,
        "bulge outline segments: {}",
        bulge.outline.segments.len()
    );

    // Nested INSERT (inner 10 mm, outer scale 0.5 then 4) is a 20 x 20 mm piece near (400, 100).
    let nested = pattern
        .pieces
        .iter()
        .find(|piece| piece.id.to_lowercase().contains("nested"))
        .expect("nested piece");
    let points = nested.outline.flatten(0.2);
    let min_x = points.iter().map(|p| p.x).fold(f64::INFINITY, f64::min);
    let max_x = points.iter().map(|p| p.x).fold(f64::NEG_INFINITY, f64::max);
    let min_y = points.iter().map(|p| p.y).fold(f64::INFINITY, f64::min);
    let max_y = points.iter().map(|p| p.y).fold(f64::NEG_INFINITY, f64::max);
    assert!(
        (max_x - min_x - 20.0).abs() < 0.05,
        "nested width {}",
        max_x - min_x
    );
    assert!(
        (max_y - min_y - 20.0).abs() < 0.05,
        "nested height {}",
        max_y - min_y
    );
    assert!(min_x > 350.0 && max_x < 410.0, "nested x {min_x}..{max_x}");
    assert!(min_y > 90.0 && max_y < 130.0, "nested y {min_y}..{max_y}");

    // The SPLINE became a grain line with more than its four control points.
    let grain = pattern
        .pieces
        .iter()
        .flat_map(|piece| piece.internal_lines.iter())
        .find(|line| line.kind == InternalLineKind::Grainline)
        .expect("spline grain line");
    assert!(
        grain.path.flatten(0.1).len() > 4,
        "spline grain points: {}",
        grain.path.flatten(0.1).len()
    );
}

#[test]
fn dxf_export_keeps_notches_layers_and_annotations_without_json_or_xdata() {
    let options = PatternImportOptions::default();
    let (pattern, _) =
        import_pattern_file(&examples_dir().join("metadata_sample.dxf"), &options).unwrap();
    let exported = export_pattern_dxf(&pattern);
    assert!(
        exported.contains("PIECE_front") && exported.contains("PIECE_back"),
        "piece layer names missing from DXF"
    );
    assert!(
        exported.contains("MUSLIN_NOTCH_I"),
        "notch metadata layer name missing from DXF"
    );
    let stripped = strip_json_and_xdata(&exported);
    let (plain, report) = import_pattern_str(&stripped, "stripped", PatternFormat::Dxf, &options)
        .expect("import stripped DXF");
    plain.validate().expect("stripped DXF validates");
    assert_eq!(plain.pieces.len(), pattern.pieces.len());
    assert_eq!(plain.notches, pattern.notches, "notches kept by layer name");
    assert_eq!(report.notch_count, pattern.notches.len());
    assert_eq!(plain.pieces[0].id, "front");
    assert_eq!(plain.pieces[1].id, "back");

    // Annotations also survive export -> JSON/XDATA stripping -> import via TEXT layers.
    let (annotated, _) =
        import_pattern_file(&examples_dir().join("cad_sample.dxf"), &options).unwrap();
    let exported = export_pattern_dxf(&annotated);
    let stripped = strip_json_and_xdata(&exported);
    let (round, report) = import_pattern_str(&stripped, "annotated", PatternFormat::Dxf, &options)
        .expect("import annotated stripped DXF");
    assert_eq!(report.annotation_count, 1);
    assert_eq!(round.annotations.len(), annotated.annotations.len());
    assert_eq!(round.annotations[0].name, annotated.annotations[0].name);
    assert_eq!(round.annotations[0].text, annotated.annotations[0].text);
    assert_eq!(
        round.annotations[0].position_mm,
        annotated.annotations[0].position_mm
    );
    assert_eq!(round.annotations[0].layer, "MUSLIN_ANNOTATION_NOTES");
    assert_eq!(round.pieces.len(), annotated.pieces.len());
    assert_eq!(round.notches, annotated.notches);
    let (embedded, _) = import_pattern_str(&exported, "embedded", PatternFormat::Dxf, &options)
        .expect("import embedded DXF");
    assert_eq!(embedded.annotations, annotated.annotations);
    assert_eq!(embedded.pieces.len(), annotated.pieces.len());
}

#[test]
fn dxf_refusals_name_array_inserts_and_unsupported_entities() {
    let dxf = "0\nSECTION\n2\nENTITIES\n\
0\nLWPOLYLINE\n8\nPIECE_a\n70\n1\n10\n0\n20\n0\n10\n10\n20\n0\n10\n10\n20\n10\n10\n0\n20\n10\n\
0\nINSERT\n8\nPIECE_arr\n2\nB\n70\n2\n71\n2\n10\n0\n20\n0\n\
0\nXLINE\n8\nCONSTRUCTION\n10\n0\n20\n0\n11\n1\n21\n0\n\
0\nENDSEC\n0\nEOF\n";
    let (pattern, report) = import_pattern_str(
        dxf,
        "refusals",
        PatternFormat::Dxf,
        &PatternImportOptions::default(),
    )
    .expect("import refusal DXF");
    assert_eq!(pattern.pieces.len(), 1);
    assert!(
        report
            .refusals
            .iter()
            .any(|line| line.contains("array insert") && line.contains("2x2")),
        "refusals: {:?}",
        report.refusals
    );
    assert!(
        report
            .refusals
            .iter()
            .any(|line| line.contains("XLINE") && line.contains("not supported")),
        "refusals: {:?}",
        report.refusals
    );
}
