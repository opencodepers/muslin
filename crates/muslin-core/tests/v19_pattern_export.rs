use muslin_core::pattern_export::{export_pattern_dxf, export_pattern_svg, write_pattern_file};
use muslin_core::pattern_import::{
    import_pattern_file, import_pattern_str, PatternFormat, PatternImportOptions,
};
use muslin_core::{add_dart, create_pattern, InternalLineKind, TemplateKind, Vec2};

fn export_fixture() -> muslin_core::Pattern {
    let mut pattern = create_pattern(TemplateKind::Layered, Some("export-fixture"));
    let piece_id = pattern.pieces[0].id.clone();
    add_dart(
        &mut pattern,
        &piece_id,
        "dart-test",
        "Test dart",
        Vec2::new(0.0, 0.0),
        Vec2::new(-40.0, 100.0),
        Vec2::new(40.0, 100.0),
    )
    .unwrap();
    pattern.validate().unwrap();
    pattern
}

#[test]
fn svg_export_contains_darts_and_pleats_and_round_trips() {
    let pattern = export_fixture();
    assert!(!pattern.pleats.is_empty());
    let svg = export_pattern_svg(&pattern);
    assert!(svg.contains("class=\"muslin-piece\""));
    assert!(svg.contains("class=\"muslin-dart\""));
    assert!(svg.contains("class=\"muslin-pleat\""));
    assert!(svg.contains("muslin-pattern-json"));
    assert!(svg.contains("width=\"") && svg.contains("mm\""));
    assert!(svg.contains("viewBox=\""));

    let (imported, report) = import_pattern_str(
        &svg,
        "roundtrip",
        PatternFormat::Svg,
        &PatternImportOptions::default(),
    )
    .unwrap();
    assert_eq!(report.piece_count, pattern.pieces.len());
    assert_eq!(
        report.seam_count,
        pattern
            .pieces
            .iter()
            .map(|p| p.seam_lines.len())
            .sum::<usize>()
    );
    assert_eq!(imported.pieces.len(), pattern.pieces.len());
    assert_eq!(imported.pleats, pattern.pleats);
    assert_eq!(imported.sewing, pattern.sewing);
    let imported_darts: Vec<_> = imported
        .pieces
        .iter()
        .flat_map(|p| p.internal_lines.iter())
        .filter(|line| line.dart.is_some())
        .collect();
    assert_eq!(imported_darts.len(), 1);
    assert_eq!(imported_darts[0].id, "dart-test");
    let dart = imported_darts[0].dart.unwrap();
    assert!((dart.apex - Vec2::new(0.0, 0.0)).length() < 1e-9);
    assert!((dart.leg_a - Vec2::new(-40.0, 100.0)).length() < 1e-9);
    assert!((dart.leg_b - Vec2::new(40.0, 100.0)).length() < 1e-9);
    let imported_pieces: Vec<_> = imported
        .pieces
        .iter()
        .map(|p| (p.id.clone(), p.layer, p.outline.clone()))
        .collect();
    let original_pieces: Vec<_> = pattern
        .pieces
        .iter()
        .map(|p| (p.id.clone(), p.layer, p.outline.clone()))
        .collect();
    assert_eq!(imported_pieces, original_pieces);
    imported.validate().unwrap();
}

#[test]
fn dxf_export_contains_darts_and_pleats_and_round_trips() {
    let pattern = export_fixture();
    let dxf = export_pattern_dxf(&pattern);
    assert!(dxf.contains("MUSLIN_PIECE"));
    assert!(dxf.contains("MUSLIN_DART"));
    assert!(dxf.contains("MUSLIN_PLEAT"));
    assert!(dxf.contains("LWPOLYLINE"));
    assert!(dxf.contains("MUSLIN_JSON:"));
    assert!(dxf.contains("$INSUNITS"));
    assert!(dxf.trim_end().ends_with("EOF"));

    let (imported, report) = import_pattern_str(
        &dxf,
        "roundtrip",
        PatternFormat::Dxf,
        &PatternImportOptions::default(),
    )
    .unwrap();
    assert_eq!(report.piece_count, pattern.pieces.len());
    assert_eq!(imported.pleats, pattern.pleats);
    assert_eq!(imported.sewing, pattern.sewing);
    let dart_count = imported
        .pieces
        .iter()
        .flat_map(|p| p.internal_lines.iter())
        .filter(|line| line.dart.is_some() && line.kind == InternalLineKind::Dart)
        .count();
    assert_eq!(dart_count, 1);
    imported.validate().unwrap();
}

#[test]
fn files_written_by_write_pattern_file_reload() {
    let pattern = export_fixture();
    let dir =
        std::env::temp_dir().join(format!("muslin-v19-pattern-export-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let options = PatternImportOptions::default();
    for (name, format) in [
        ("pattern.svg", PatternFormat::Svg),
        ("pattern.dxf", PatternFormat::Dxf),
    ] {
        let path = dir.join(name);
        let bytes = write_pattern_file(&path, &pattern).unwrap();
        assert_eq!(bytes, std::fs::read(&path).unwrap().len());
        let (imported, _) = import_pattern_file(&path, &options).unwrap();
        assert_eq!(imported.pieces.len(), pattern.pieces.len());
        assert_eq!(imported.pleats.len(), pattern.pleats.len());
        let text = std::fs::read_to_string(&path).unwrap();
        let (from_str, _) = import_pattern_str(&text, "roundtrip", format, &options).unwrap();
        assert_eq!(from_str.pieces.len(), pattern.pieces.len());
    }
    assert!(write_pattern_file(&dir.join("pattern.txt"), &pattern).is_err());
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn scale_and_layer_options_apply_to_exported_files() {
    let pattern = export_fixture();
    let svg = export_pattern_svg(&pattern);
    let options = PatternImportOptions {
        scale: 2.0,
        layer: 3,
        sew_matching_edges: false,
    };
    let (imported, report) =
        import_pattern_str(&svg, "scaled", PatternFormat::Svg, &options).unwrap();
    assert!((report.mm_per_unit - 2.0).abs() < 1e-12);
    assert!(imported.pieces.iter().all(|piece| piece.layer == 3));
    assert_eq!(imported.pieces.len(), pattern.pieces.len());
    for (original, scaled) in pattern.pieces.iter().zip(imported.pieces.iter()) {
        assert!((scaled.outline.start - original.outline.start * 2.0).length() < 1e-6);
    }
    let dart = imported
        .pieces
        .iter()
        .flat_map(|p| p.internal_lines.iter())
        .find_map(|line| line.dart)
        .unwrap();
    assert!((dart.apex.x).abs() < 1e-9);
    assert!((dart.leg_a.x + 80.0).abs() < 1e-9);
    assert!((dart.leg_a.y - 200.0).abs() < 1e-9);
}

#[test]
fn svg_without_metadata_restores_from_classes() {
    let pattern = export_fixture();
    let svg = export_pattern_svg(&pattern);
    let start = svg.find("<metadata id=\"muslin-pattern-json\">").unwrap();
    let end = svg.find("</metadata>").unwrap() + "</metadata>".len();
    let stripped = format!("{}{}", &svg[..start], &svg[end..]);
    assert!(!stripped.contains("muslin-pattern-json"));
    let (imported, _) = import_pattern_str(
        &stripped,
        "classes",
        PatternFormat::Svg,
        &PatternImportOptions::default(),
    )
    .unwrap();
    assert_eq!(imported.pieces.len(), pattern.pieces.len());
    let dart_count = imported
        .pieces
        .iter()
        .flat_map(|p| p.internal_lines.iter())
        .filter(|line| line.dart.is_some())
        .count();
    assert_eq!(dart_count, 1);
    assert_eq!(imported.pleats.len(), pattern.pleats.len());
    imported.validate().unwrap();
}

#[test]
fn existing_sample_patterns_still_import() {
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/patterns");
    let options = PatternImportOptions::default();
    for name in ["muslin_sample_tee.svg", "muslin_sample_tee.dxf"] {
        let path = dir.join(name);
        if !path.exists() {
            continue;
        }
        let (pattern, report) = import_pattern_file(&path, &options).unwrap();
        assert_eq!(report.piece_count, 2, "{name}");
        assert_eq!(report.hole_count, 1, "{name}");
        assert_eq!(report.grainline_count, 2, "{name}");
        assert_eq!(report.sewing_relation_count, 2, "{name}");
        assert_eq!(pattern.pieces.len(), 2, "{name}");
    }
}
