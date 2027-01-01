//! v2.9.0 item 5: SVG `<text>` annotation export and round-trip, DXF ATTRIB import and
//! INSERT/MINSERT arrays on import with a clear refusal list.

use muslin_core::pattern_import::{
    import_pattern_file, import_pattern_str, PatternFormat, PatternImportOptions,
};
use muslin_core::{export_pattern_dxf, export_pattern_svg, Pattern, PatternAnnotation};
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
fn svg_export_writes_real_text_annotations_and_round_trips_them() {
    let options = PatternImportOptions::default();
    let (mut pattern, _) =
        import_pattern_file(&examples_dir().join("metadata_sample.dxf"), &options).unwrap();
    pattern.annotations = vec![
        PatternAnnotation {
            id: "note-1".to_owned(),
            name: "Front & back".to_owned(),
            text: "Cut 2 <mirror> & sew \"inside\"".to_owned(),
            position_mm: muslin_core::Vec2::new(120.0, 180.0),
            layer: "MUSLIN_ANNOTATION_NOTES".to_owned(),
        },
        PatternAnnotation {
            id: "note-2".to_owned(),
            name: "Outside".to_owned(),
            text: "Far right label".to_owned(),
            position_mm: muslin_core::Vec2::new(760.0, 410.0),
            layer: "NOTES".to_owned(),
        },
    ];
    let svg = export_pattern_svg(&pattern);
    // Real <text> elements, not converted paths, inside the annotations group.
    assert!(
        svg.contains("<g id=\"annotations\""),
        "annotations group missing"
    );
    assert_eq!(
        svg.matches("<text class=\"muslin-annotation\"").count(),
        2,
        "one <text> per annotation"
    );
    assert!(svg.contains("data-annotation-id=\"note-1\""));
    assert!(svg.contains("data-annotation-name=\"Front &amp; back\""));
    assert!(svg.contains("data-layer=\"MUSLIN_ANNOTATION_NOTES\""));
    assert!(svg.contains("x=\"120\" y=\"180\""));
    assert!(
        svg.contains("Cut 2 &lt;mirror&gt; &amp; sew &quot;inside&quot;</text>"),
        "text content must be XML-escaped and readable as a text node"
    );
    // The viewBox grows to include an annotation outside the piece bounds.
    let view_box_line = svg
        .lines()
        .find(|line| line.starts_with("<svg "))
        .expect("svg root");
    let view_box: Vec<f64> = view_box_line
        .split("viewBox=\"")
        .nth(1)
        .and_then(|rest| rest.split('"').next())
        .unwrap_or("")
        .split_whitespace()
        .filter_map(|token| token.parse::<f64>().ok())
        .collect();
    assert_eq!(view_box.len(), 4, "viewBox parse: {view_box_line}");
    assert!(
        view_box[0] <= 760.0
            && 410.0 <= view_box[1] + view_box[3]
            && view_box[0] + view_box[2] >= 760.0,
        "viewBox must include the far-right annotation: {view_box_line}"
    );

    // Stripped export (no embedded JSON) still restores annotations from the <text> elements.
    let stripped = strip_svg_metadata(&svg);
    let (round, report) =
        import_pattern_str(&stripped, "stripped-svg", PatternFormat::Svg, &options)
            .expect("import stripped SVG annotations");
    round.validate().expect("round-trip pattern validates");
    assert_eq!(report.annotation_count, 2);
    assert_eq!(round.annotations, pattern.annotations);
    assert!(
        !report
            .ignored_metadata
            .iter()
            .any(|line| line == "SVG element text"),
        "muslin-annotation <text> must not be reported as ignored: {:?}",
        report.ignored_metadata
    );

    // Embedded metadata restores annotations as well.
    let (embedded, report) =
        import_pattern_str(&svg, "embedded-svg", PatternFormat::Svg, &options).unwrap();
    assert_eq!(embedded.annotations, pattern.annotations);
    assert_eq!(report.annotation_count, 2);
}

#[test]
fn dxf_attrib_array_fixture_imports_annotations_and_grid_pieces() {
    let (pattern, report) = import_pattern_file(
        &examples_dir().join("cad_attrib_array.dxf"),
        &PatternImportOptions::default(),
    )
    .expect("import ATTRIB and array fixture");
    pattern.validate().expect("fixture pattern validates");

    // 3x2 TILE array = 6 pieces, one LABEL piece, rotated 2x1 TILE array = 2 pieces.
    assert_eq!(report.piece_count, 9, "pieces: {:?}", pattern.pieces);
    let ids: Vec<&str> = pattern.pieces.iter().map(|p| p.id.as_str()).collect();
    assert!(ids.contains(&"array"), "{ids:?}");
    assert!(ids.contains(&"array_2"), "{ids:?}");
    assert!(ids.contains(&"array_6"), "{ids:?}");
    assert!(ids.contains(&"single"), "{ids:?}");
    assert!(ids.contains(&"rotated"), "{ids:?}");
    assert!(ids.contains(&"rotated_9"), "{ids:?}");

    // Grid positions: TILE is a 10 x 10 mm square at each instance origin.
    let bounds = |index: usize| -> (f64, f64, f64, f64) {
        let points = pattern.pieces[index].outline.flatten(0.2);
        points.iter().fold(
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
    };
    let array_piece = pattern
        .pieces
        .iter()
        .position(|p| p.id == "array")
        .expect("first array piece");
    let (min_x, min_y, max_x, max_y) = bounds(array_piece);
    assert!(
        (min_x - 100.0).abs() < 0.01 && (max_x - 110.0).abs() < 0.01,
        "{min_x}..{max_x}"
    );
    assert!(
        (min_y - 100.0).abs() < 0.01 && (max_y - 110.0).abs() < 0.01,
        "{min_y}..{max_y}"
    );
    // Sixth instance (col 2, row 1) at (180, 130).
    let last_array = pattern
        .pieces
        .iter()
        .position(|p| p.id == "array_6")
        .expect("sixth array piece");
    let (min_x, min_y, max_x, max_y) = bounds(last_array);
    assert!(
        (min_x - 180.0).abs() < 0.01 && (max_x - 190.0).abs() < 0.01,
        "{min_x}..{max_x}"
    );
    assert!(
        (min_y - 130.0).abs() < 0.01 && (max_y - 140.0).abs() < 0.01,
        "{min_y}..{max_y}"
    );
    // Rotated 2x1 array: second instance is rotated 90 degrees into +Y at (400, 70).
    let rotated_second = pattern
        .pieces
        .iter()
        .position(|p| p.id == "rotated_9")
        .expect("second rotated array piece");
    let (min_x, min_y, max_x, max_y) = bounds(rotated_second);
    assert!(
        (min_y - 70.0).abs() < 0.01 && (max_y - 80.0).abs() < 0.01,
        "{min_y}..{max_y}"
    );
    assert!(
        (min_x - 390.0).abs() < 0.01 && (max_x - 400.0).abs() < 0.01,
        "{min_x}..{max_x}"
    );

    // Both array expansions are reported as approximations with counts and spacing.
    assert!(
        report
            .approximations
            .iter()
            .any(|line| line.contains("array 3x2")
                && line.contains("6 instance")
                && line.contains("column spacing 40.00 mm")
                && line.contains("row spacing 30.00 mm")),
        "approximations: {:?}",
        report.approximations
    );
    assert!(
        report
            .approximations
            .iter()
            .any(|line| line.contains("array 2x1") && line.contains("column spacing 20.00 mm")),
        "approximations: {:?}",
        report.approximations
    );

    // ATTRIB entities attached to INSERTs become named annotations: tag -> name, value -> text.
    assert_eq!(
        report.annotation_count, 4,
        "annotations: {:?}",
        pattern.annotations
    );
    let attrib = |name: &str| {
        pattern
            .annotations
            .iter()
            .find(|a| a.name == name)
            .unwrap_or_else(|| panic!("annotation {name} missing: {:?}", pattern.annotations))
    };
    let part = attrib("PART");
    assert_eq!(part.text, "front & back panel");
    assert_eq!(part.layer, "NOTES");
    assert!((part.position_mm.x - 110.0).abs() < 1e-6 && (part.position_mm.y - 110.0).abs() < 1e-6);
    assert_eq!(attrib("QTY").text, "2");
    assert_eq!(attrib("SIZE").text, "M");
    assert!(pattern
        .annotations
        .iter()
        .any(|a| a.text == "Array note" && a.name == "NOTES"));
    assert!(
        report.refusals.is_empty(),
        "refusals: {:?}",
        report.refusals
    );

    // DXF export keeps every annotation as TEXT and a stripped re-import keeps them too.
    let exported = export_pattern_dxf(&pattern);
    let stripped = strip_dxf_metadata(&exported);
    let (round, report) = import_pattern_str(
        &stripped,
        "stripped-dxf",
        PatternFormat::Dxf,
        &PatternImportOptions::default(),
    )
    .expect("import stripped DXF with annotations");
    assert_eq!(round.annotations.len(), 4);
    assert_eq!(report.annotation_count, 4);
    assert!(round
        .annotations
        .iter()
        .any(|a| a.name == "PART" && a.text == "front & back panel"));
}

#[test]
fn dxf_array_minsert_variants_and_refusal_list_are_explicit() {
    let dxf = "0\nSECTION\n2\nBLOCKS\n\
0\nBLOCK\n8\n0\n2\nTILE\n70\n0\n10\n0\n20\n0\n30\n0\n\
0\nLWPOLYLINE\n8\n0\n90\n4\n70\n1\n10\n0\n20\n0\n10\n10\n20\n0\n10\n10\n20\n10\n10\n0\n20\n10\n\
0\nENDBLK\n0\nENDSEC\n0\nSECTION\n2\nENTITIES\n\
0\nMINSERT\n8\nPIECE_m\n2\nTILE\n10\n0\n20\n0\n70\n2\n71\n1\n44\n25\n45\n0\n\
0\nINSERT\n8\nPIECE_big\n2\nTILE\n10\n0\n20\n100\n70\n9\n71\n9\n44\n15\n45\n15\n\
0\nINSERT\n8\nPIECE_single\n2\nTILE\n10\n200\n20\n0\n\
0\nATTRIB\n8\nNOTES\n10\n201\n20\n1\n2\nTAG\n70\n1\n1\nHidden value\n\
0\nATTRIB\n8\nNOTES\n10\n201\n20\n2\n70\n0\n1\nNo tag\n\
0\nATTRIB\n8\nNOTES\n10\n201\n20\n3\n2\nEMPTY\n1\n   \n\
0\nSEQEND\n\
0\nATTRIB\n8\nNOTES\n10\n201\n20\n4\n2\nORPHAN\n1\nOrphan value\n\
0\nARRAY\n8\nPIECE_arr\n2\nTILE\n\
0\nENDSEC\n0\nEOF\n";
    let (pattern, report) = import_pattern_str(
        dxf,
        "array-refusals",
        PatternFormat::Dxf,
        &PatternImportOptions::default(),
    )
    .expect("import array/refusal DXF");
    pattern.validate().expect("pattern validates");
    // MINSERT 2x1 expands to 2 pieces, over-limit INSERT 9x9 is refused, single INSERT = 1.
    assert_eq!(pattern.pieces.len(), 3, "pieces: {:?}", pattern.pieces);
    assert!(
        report
            .approximations
            .iter()
            .any(|line| line.contains("MINSERT")
                && line.contains("array 2x1")
                && line.contains("column spacing 25.00 mm")),
        "approximations: {:?}",
        report.approximations
    );
    assert!(
        report
            .refusals
            .iter()
            .any(|line| line.contains("array 9x9 = 81 instances exceeds the limit of 64")),
        "refusals: {:?}",
        report.refusals
    );
    assert!(
        report
            .refusals
            .iter()
            .any(|line| line.contains("TAG") && line.contains("invisible attribute (flag 1)")),
        "refusals: {:?}",
        report.refusals
    );
    assert!(
        report.refusals.iter().any(|line| line.contains("no tag")),
        "refusals: {:?}",
        report.refusals
    );
    assert!(
        report
            .refusals
            .iter()
            .any(|line| line.contains("EMPTY") && line.contains("empty attribute text")),
        "refusals: {:?}",
        report.refusals
    );
    assert!(
        report
            .refusals
            .iter()
            .any(|line| line.contains("ORPHAN") || line.contains("not attached to an INSERT")),
        "refusals: {:?}",
        report.refusals
    );
    // Since v3.0.0 the ARRAY entity is handled: a bare ARRAY with no column/row counts is
    // refused by name instead of the old blanket associative-ARRAY refusal.
    assert!(
        report.refusals.iter().any(|line| line.contains("ARRAY")
            && !line.contains("associative ARRAY")
            && line.contains("no column/row counts")),
        "refusals: {:?}",
        report.refusals
    );
    // None of the refused ATTRIB values leak into annotations; only none here (the single INSERT's
    // ATTRIB variants were all refused).
    assert_eq!(
        pattern.annotations.len(),
        0,
        "annotations: {:?}",
        pattern.annotations
    );
    assert!(
        !report
            .ignored_metadata
            .iter()
            .any(|line| line == "DXF entity ATTRIB"),
        "ATTRIB is a handled entity, not ignored metadata: {:?}",
        report.ignored_metadata
    );
    assert!(
        !report
            .ignored_metadata
            .iter()
            .any(|line| line == "DXF entity ARRAY"),
        "ARRAY is a handled entity now, not unknown metadata: {:?}",
        report.ignored_metadata
    );
}

#[test]
fn svg_plain_text_outside_muslin_export_stays_ignored_metadata() {
    // Plain SVG <text> is not a Muslin annotation; the existing ignored report is unchanged.
    let svg = "<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"100mm\" height=\"100mm\" viewBox=\"0 0 100 100\"><text x=\"5\" y=\"5\">plain</text><path id=\"p\" data-role=\"piece\" d=\"M 0 0 L 50 0 L 50 50 Z\"/></svg>";
    let (pattern, report) = import_pattern_str(
        svg,
        "plain-text",
        PatternFormat::Svg,
        &PatternImportOptions::default(),
    )
    .expect("plain SVG imports");
    assert_eq!(pattern.annotations.len(), 0);
    assert!(report
        .ignored_metadata
        .iter()
        .any(|line| line == "SVG element text"));
}

#[test]
fn pattern_annotation_serde_default_keeps_old_files() {
    // Older patterns without the annotations field still parse.
    let json = r#"{"schema_version":1,"name":"old","units":"mm","pieces":[]}"#;
    let parsed: Pattern = serde_json::from_str(json).expect("old pattern JSON loads");
    assert!(parsed.annotations.is_empty());
}
