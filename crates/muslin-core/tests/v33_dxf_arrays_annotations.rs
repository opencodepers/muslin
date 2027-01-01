//! v3.0.0 item 4: DXF associative arrays (anonymous block INSERT and the legacy rectangular
//! ARRAY entity) and DIMENSION, LEADER and MLEADER annotations on import, with a named refusal
//! list for every construct that cannot be read.

use muslin_core::pattern_import::{
    import_pattern_file, import_pattern_str, PatternFormat, PatternImportOptions,
};
use std::path::PathBuf;

fn examples_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../examples/patterns")
}

fn bounds(pattern: &muslin_core::Pattern, piece_id: &str) -> (f64, f64, f64, f64) {
    let piece = pattern
        .pieces
        .iter()
        .find(|p| p.id == piece_id)
        .unwrap_or_else(|| panic!("piece {piece_id} missing: {:?}", pattern.pieces));
    piece.outline.flatten(0.2).iter().fold(
        (
            f64::INFINITY,
            f64::INFINITY,
            f64::NEG_INFINITY,
            f64::NEG_INFINITY,
        ),
        |(min_x, min_y, max_x, max_y), p| {
            (
                min_x.min(p.x),
                min_y.min(p.y),
                max_x.max(p.x),
                max_y.max(p.y),
            )
        },
    )
}

#[test]
fn dxf_associative_and_array_fixture_expands_arrays_and_names_every_refusal() {
    let (pattern, report) = import_pattern_file(
        &examples_dir().join("cad_v30_arrays.dxf"),
        &PatternImportOptions::default(),
    )
    .expect("import associative array fixture");
    pattern.validate().expect("fixture pattern validates");

    // 2x1 anonymous *U1 INSERT = 3 rotated copies (a polar associative array), 3x2 ARRAY = 6.
    assert_eq!(report.piece_count, 9, "pieces: {:?}", pattern.pieces);
    let ids: Vec<&str> = pattern.pieces.iter().map(|p| p.id.as_str()).collect();
    for expected in [
        "polar_array",
        "polar_array_2",
        "polar_array_3",
        "rect_array",
        "rect_array_9",
    ] {
        assert!(ids.contains(&expected), "{expected} missing from {ids:?}");
    }

    // Polar associative array: first copy of TILE (10 mm square) at (100, 100) + (20, 0).
    let (min_x, min_y, max_x, max_y) = bounds(&pattern, "polar_array");
    assert!(
        (min_x - 120.0).abs() < 0.01
            && (max_x - 130.0).abs() < 0.01
            && (min_y - 100.0).abs() < 0.01
            && (max_y - 110.0).abs() < 0.01,
        "polar_array bounds {min_x}..{max_x}, {min_y}..{max_y}"
    );
    // Third copy rotated 240 degrees about its insertion point (-10, -17.3205) + (100, 100).
    let (min_x, min_y, _, _) = bounds(&pattern, "polar_array_3");
    assert!(
        min_x < 90.0 && min_y < 83.0,
        "polar_array_3 should sit below and left of the centre: {min_x}, {min_y}"
    );

    // Rectangular ARRAY: third column, second row (col 2, row 1) at (80, 30).
    let (min_x, min_y, max_x, max_y) = bounds(&pattern, "rect_array_9");
    assert!(
        (min_x - 80.0).abs() < 0.01
            && (max_x - 90.0).abs() < 0.01
            && (min_y - 30.0).abs() < 0.01
            && (max_y - 40.0).abs() < 0.01,
        "rect_array_9 bounds {min_x}..{max_x}, {min_y}..{max_y}"
    );

    assert!(
        report.approximations.iter().any(|line| line
            == "DXF ARRAY block 'TILE' on layer PIECE_rect_array: array 3x2 = 6 instances expanded (column spacing 40.00 mm, row spacing 30.00 mm)"),
        "approximations: {:?}",
        report.approximations
    );

    let refusal = |needle: &str| {
        assert!(
            report.refusals.iter().any(|line| line.contains(needle)),
            "refusal containing {needle:?} missing: {:?}",
            report.refusals
        );
    };
    refusal("array 9x9 = 81 instances exceeds the limit of 64");
    refusal(
        "DXF ARRAY block 'MISSING' on layer PIECE_no_block refused: block 'MISSING' is not defined",
    );
    refusal("no column/row counts (group codes 70/71)");
    refusal("no block name (group 2)");
    refusal("has zero spacing (column 0.00 mm, row 0.00 mm)");
    assert_eq!(report.refusals.len(), 5, "refusals: {:?}", report.refusals);
    assert!(
        !report
            .ignored_metadata
            .iter()
            .any(|line| line == "DXF entity ARRAY"),
        "ARRAY is a handled entity now: {:?}",
        report.ignored_metadata
    );
    assert!(pattern.annotations.is_empty());
    assert_eq!(report.annotation_count, 0);
}

#[test]
fn dxf_dimension_leader_mleader_fixture_imports_annotations_and_names_refusals() {
    let (pattern, report) = import_pattern_file(
        &examples_dir().join("cad_v30_annotations.dxf"),
        &PatternImportOptions::default(),
    )
    .expect("import dimension/leader/mleader fixture");
    pattern.validate().expect("fixture pattern validates");

    assert_eq!(report.piece_count, 1, "pieces: {:?}", pattern.pieces);
    assert_eq!(
        report.annotation_count, 4,
        "annotations: {:?}",
        pattern.annotations
    );
    let texts: Vec<(&str, &str, &str)> = pattern
        .annotations
        .iter()
        .map(|a| (a.name.as_str(), a.text.as_str(), a.layer.as_str()))
        .collect();
    assert_eq!(
        texts,
        vec![
            ("DIMENSION_rotated_1", "HEM 15 mm", "ANNOTATIONS"),
            ("DIMENSION_aligned_2", "40.0 mm", "ANNOTATIONS"),
            ("LEADER_3", "Cut on fold", "ANNOTATIONS"),
            (
                "MLEADER_4",
                "Grain line direction\nSew 15 mm hem",
                "ANNOTATIONS"
            ),
        ]
    );
    let position = |name: &str| {
        pattern
            .annotations
            .iter()
            .find(|a| a.name == name)
            .map(|a| (a.position_mm.x, a.position_mm.y))
            .unwrap()
    };
    // DIMENSION: text midpoint (11/21).
    assert_eq!(position("DIMENSION_rotated_1"), (30.0, 12.0));
    assert_eq!(position("DIMENSION_aligned_2"), (24.0, 34.0));
    // LEADER: last vertex (group 10/20), where the text sits.
    assert_eq!(position("LEADER_3"), (30.0, 70.0));
    // MLEADER: content base position (10/20 outside the leader line).
    assert_eq!(position("MLEADER_4"), (50.0, 80.0));
    // The TEXT entity referenced by the leader (handle 3A) is imported once, not twice.
    assert_eq!(
        pattern
            .annotations
            .iter()
            .filter(|a| a.text == "Cut on fold")
            .count(),
        1
    );

    let refusal = |needle: &str| {
        assert!(
            report.refusals.iter().any(|line| line.contains(needle)),
            "refusal containing {needle:?} missing: {:?}",
            report.refusals
        );
    };
    refusal(
        "DXF DIMENSION (rotated) on layer ANNOTATIONS refused: no text override (group 1) and no measurement (group 42 or definition points 13/14); the picture block is not read",
    );
    refusal("annotation reference handle '3B' (group 340) does not resolve to a TEXT/MTEXT entity in this file");
    refusal("DXF MLEADER on layer ANNOTATIONS refused: content is a block (group 172 = 1); block content is not read and no text content (group 304) is present");
    refusal("DXF MLEADER on layer ANNOTATIONS refused: no text location (group 12/22), content base position or leader vertex (group 10/20)");
    refusal(
        "DXF INSERT block '*D1' on layer ANNOTATIONS refused: anonymous dimension picture block",
    );
    assert_eq!(report.refusals.len(), 5, "refusals: {:?}", report.refusals);
    for ignored in [
        "DXF entity DIMENSION",
        "DXF entity LEADER",
        "DXF entity MLEADER",
    ] {
        assert!(
            !report.ignored_metadata.iter().any(|line| line == ignored),
            "{ignored} is a handled entity now: {:?}",
            report.ignored_metadata
        );
    }
}

#[test]
fn dxf_dimension_measurement_uses_source_units_and_falls_back_to_definition_points() {
    let dxf = "0\nSECTION\n2\nHEADER\n9\n$INSUNITS\n70\n5\n0\nENDSEC\n\
0\nSECTION\n2\nENTITIES\n\
0\nLWPOLYLINE\n8\nPIECE_panel\n90\n4\n70\n1\n10\n0\n20\n0\n10\n60\n20\n0\n10\n60\n20\n40\n10\n0\n20\n40\n\
0\nDIMENSION\n8\nANNOTATIONS\n1\n<>\n70\n32\n42\n4.5\n10\n0\n20\n0\n11\n10\n21\n10\n\
0\nDIMENSION\n8\nANNOTATIONS\n70\n33\n13\n0\n23\n0\n14\n30\n24\n40\n11\n15\n21\n20\n\
0\nENDSEC\n0\nEOF\n";
    let (pattern, report) = import_pattern_str(
        dxf,
        "dimension-units",
        PatternFormat::Dxf,
        &PatternImportOptions::default(),
    )
    .expect("import inline dimension DXF");
    assert_eq!(report.source_units, "cm");
    assert_eq!(report.mm_per_unit, 10.0);
    // "<>" means the measured value: 4.5 cm = 45.0 mm.
    // Without group 42 the aligned dimension measures 30 x 40 cm = 50 cm = 500.0 mm.
    let texts: Vec<&str> = pattern
        .annotations
        .iter()
        .map(|a| a.text.as_str())
        .collect();
    assert_eq!(
        texts,
        vec!["45.0 mm", "500.0 mm"],
        "annotations: {:?}",
        pattern.annotations
    );
    assert!(
        report.refusals.is_empty(),
        "refusals: {:?}",
        report.refusals
    );
}
