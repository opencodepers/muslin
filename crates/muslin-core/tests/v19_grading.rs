use muslin_core::blocks::{block_pieces, BlockKind, BlockSize};
use muslin_core::grading::{
    grade_nest, grade_pattern, grading_rule, grading_rules, measurement_table, measurements_for,
    GradeSize,
};
use muslin_core::math::Vec2;
use muslin_core::pattern::{Pattern, PinGroup, PinTarget};
use muslin_core::templates::{create_pattern, TemplateKind};

fn piece_width_height(pattern: &Pattern, piece_id: &str) -> (f64, f64) {
    let piece = pattern
        .pieces
        .iter()
        .find(|piece| piece.id == piece_id)
        .expect("piece exists");
    let mut min_x = f64::INFINITY;
    let mut max_x = f64::NEG_INFINITY;
    let mut min_y = f64::INFINITY;
    let mut max_y = f64::NEG_INFINITY;
    for p in piece.outline.flatten(0.5) {
        min_x = min_x.min(p.x);
        max_x = max_x.max(p.x);
        min_y = min_y.min(p.y);
        max_y = max_y.max(p.y);
    }
    (max_x - min_x, max_y - min_y)
}

fn piece_center(pattern: &Pattern, piece_id: &str) -> Vec2 {
    let piece = pattern
        .pieces
        .iter()
        .find(|piece| piece.id == piece_id)
        .expect("piece exists");
    let mut min_x = f64::INFINITY;
    let mut max_x = f64::NEG_INFINITY;
    let mut min_y = f64::INFINITY;
    let mut max_y = f64::NEG_INFINITY;
    for p in piece.outline.flatten(0.5) {
        min_x = min_x.min(p.x);
        max_x = max_x.max(p.x);
        min_y = min_y.min(p.y);
        max_y = max_y.max(p.y);
    }
    Vec2::new((min_x + max_x) * 0.5, (min_y + max_y) * 0.5)
}

#[test]
fn size_table_has_all_sizes_in_order_with_real_measurements() {
    let table = measurement_table();
    assert_eq!(table.len(), 6);
    let sizes: Vec<GradeSize> = table.iter().map(|row| row.size).collect();
    assert_eq!(sizes, GradeSize::ALL.to_vec());
    let labels: Vec<&str> = table.iter().map(|row| row.label.as_str()).collect();
    assert_eq!(labels, vec!["XS", "S", "M", "L", "XL", "XXL"]);

    let xs = measurements_for(GradeSize::Xs);
    assert_eq!(
        (
            xs.bust_cm,
            xs.waist_cm,
            xs.hip_cm,
            xs.shoulder_cm,
            xs.back_length_cm
        ),
        (82.0, 64.0, 88.0, 38.0, 39.0)
    );
    let xxl = measurements_for(GradeSize::Xxl);
    assert_eq!(
        (
            xxl.bust_cm,
            xxl.waist_cm,
            xxl.hip_cm,
            xxl.shoulder_cm,
            xxl.back_length_cm
        ),
        (118.0, 100.0, 124.0, 47.0, 44.0)
    );
    // Every column grows from XS to XXL.
    for pair in table.windows(2) {
        assert!(pair[1].bust_cm > pair[0].bust_cm);
        assert!(pair[1].waist_cm > pair[0].waist_cm);
        assert!(pair[1].hip_cm > pair[0].hip_cm);
        assert!(pair[1].shoulder_cm > pair[0].shoulder_cm);
        assert!(pair[1].back_length_cm > pair[0].back_length_cm);
    }
}

#[test]
fn grading_rules_report_deltas_and_scales_per_size() {
    let rules = grading_rules(GradeSize::M);
    assert_eq!(rules.len(), 6);
    let ml = grading_rule(GradeSize::M, GradeSize::L).unwrap();
    assert_eq!(ml.from, GradeSize::M);
    assert_eq!(ml.to, GradeSize::L);
    assert!((ml.bust_delta_cm - 8.0).abs() < 1e-9);
    assert!((ml.waist_delta_cm - 8.0).abs() < 1e-9);
    assert!((ml.hip_delta_cm - 8.0).abs() < 1e-9);
    assert!((ml.shoulder_delta_cm - 2.0).abs() < 1e-9);
    assert!((ml.back_length_delta_cm - 1.0).abs() < 1e-9);
    assert!((ml.scale_x - 102.0 / 94.0).abs() < 1e-12);
    assert!((ml.scale_y - 42.0 / 41.0).abs() < 1e-12);

    let identity = grading_rule(GradeSize::M, GradeSize::M).unwrap();
    assert_eq!(identity.bust_delta_cm, 0.0);
    assert_eq!(identity.scale_x, 1.0);
    assert_eq!(identity.scale_y, 1.0);

    let xs_xxl = grading_rule(GradeSize::Xs, GradeSize::Xxl).unwrap();
    assert!((xs_xxl.bust_delta_cm - 36.0).abs() < 1e-9);
    assert!((xs_xxl.shoulder_delta_cm - 9.0).abs() < 1e-9);
    assert!((xs_xxl.back_length_delta_cm - 5.0).abs() < 1e-9);

    assert_eq!("xxl".parse::<GradeSize>().unwrap(), GradeSize::Xxl);
    assert_eq!("XS".parse::<GradeSize>().unwrap(), GradeSize::Xs);
    assert!("3xl".parse::<GradeSize>().is_err());
}

#[test]
fn bodice_grades_to_every_size_monotonically() {
    let pieces = block_pieces(BlockKind::Bodice, BlockSize::M);
    let base = Pattern {
        schema_version: muslin_core::pattern::SCHEMA_VERSION,
        name: "Base bodice".to_owned(),
        units: muslin_core::pattern::UNITS_MM.to_owned(),
        pieces,
        sewing: Vec::new(),
        pins: Vec::new(),
        tacks: Vec::new(),
        pleats: Vec::new(),
        trims: Vec::new(),
        buttonholes: Vec::new(),

        notches: Vec::new(),
        seam_allowances: Vec::new(),
        uv_edit: None,
        annotations: Vec::new(),
    };
    base.validate().unwrap();
    let base_summary = base.summary().unwrap();
    let mut prev_area = 0.0;
    for size in GradeSize::ALL {
        let graded = grade_pattern(&base, GradeSize::M, size).unwrap();
        assert_eq!(graded.pieces.len(), base.pieces.len());
        let summary = graded.summary().unwrap();
        assert!(summary.total_area_m2 > prev_area);
        prev_area = summary.total_area_m2;
        assert!(summary.piece_count >= 1);
        assert!(base_summary.piece_count >= 1);
    }
    let base_identity = grade_pattern(&base, GradeSize::M, GradeSize::M).unwrap();
    assert_eq!(base_identity, base);
}

#[test]
fn piece_width_and_height_scale_by_rule_about_centre() {
    let base = create_pattern(TemplateKind::Ensemble, Some("Ensemble base"));
    let piece_id = base.pieces[0].id.clone();
    let (w0, h0) = piece_width_height(&base, &piece_id);
    let center = piece_center(&base, &piece_id);
    let rule = grading_rule(GradeSize::M, GradeSize::Xxl).unwrap();
    let graded = grade_pattern(&base, GradeSize::M, GradeSize::Xxl).unwrap();
    let (w1, h1) = piece_width_height(&graded, &piece_id);
    assert!((w1 - w0 * rule.scale_x).abs() < 1e-6);
    assert!((h1 - h0 * rule.scale_y).abs() < 1e-6);
    let center1 = piece_center(&graded, &piece_id);
    assert!((center1.x - center.x).abs() < 1e-9);
    assert!((center1.y - center.y).abs() < 1e-9);

    // Graded piece outline start point follows the same affine transform.
    let p0 = base.pieces[0].outline.start;
    let p1 = graded.pieces[0].outline.start;
    assert!((p1.x - (center.x + (p0.x - center.x) * rule.scale_x)).abs() < 1e-9);
    assert!((p1.y - (center.y + (p0.y - center.y) * rule.scale_y)).abs() < 1e-9);
}

#[test]
fn darts_pleats_pins_trims_and_buttonholes_scale_with_their_piece() {
    let mut base = create_pattern(TemplateKind::Ensemble, Some("Ensemble base"));
    base.pins.push(PinGroup {
        id: "pin-front".to_owned(),
        piece: "shirt_front".to_owned(),
        target: PinTarget::Point {
            at: Vec2::new(-90.0, 120.0),
        },
        release_step: None,
    });
    base.validate().unwrap();
    assert!(base
        .pieces
        .iter()
        .flat_map(|piece| piece.internal_lines.iter())
        .any(|line| line.dart.is_some()));
    assert!(!base.pleats.is_empty());
    assert!(!base.trims.is_empty());
    assert!(!base.buttonholes.is_empty());

    let rule = grading_rule(GradeSize::M, GradeSize::Xl).unwrap();
    let graded = grade_pattern(&base, GradeSize::M, GradeSize::Xl).unwrap();
    graded.validate().unwrap();

    // Dart geometry scaled about its piece centre.
    let base_dart_piece = base
        .pieces
        .iter()
        .find(|piece| piece.internal_lines.iter().any(|line| line.dart.is_some()))
        .unwrap();
    let center = piece_center(&base, &base_dart_piece.id);
    let base_dart = base_dart_piece
        .internal_lines
        .iter()
        .find_map(|line| line.dart)
        .unwrap();
    let graded_piece = graded
        .pieces
        .iter()
        .find(|piece| piece.id == base_dart_piece.id)
        .unwrap();
    let graded_dart = graded_piece
        .internal_lines
        .iter()
        .find_map(|line| line.dart)
        .unwrap();
    assert!(
        (graded_dart.apex.x - (center.x + (base_dart.apex.x - center.x) * rule.scale_x)).abs()
            < 1e-9
    );
    assert!(
        (graded_dart.leg_a.y - (center.y + (base_dart.leg_a.y - center.y) * rule.scale_y)).abs()
            < 1e-9
    );

    // Pleats scaled about their piece centre; width uses X scale, depth uses Y scale.
    let base_pleat = &base.pleats[0];
    let graded_pleat = &graded.pleats[0];
    let pleat_center = piece_center(&base, &base_pleat.piece);
    assert!(
        (graded_pleat.start.x
            - (pleat_center.x + (base_pleat.start.x - pleat_center.x) * rule.scale_x))
            .abs()
            < 1e-9
    );
    assert!((graded_pleat.width_mm - base_pleat.width_mm * rule.scale_x).abs() < 1e-9);
    assert!((graded_pleat.depth_mm - base_pleat.depth_mm * rule.scale_y).abs() < 1e-9);

    // Pin point scaled about its piece centre.
    let pin_center = piece_center(&base, "shirt_front");
    let PinTarget::Point { at: base_at } = base.pins[0].target else {
        panic!("point pin");
    };
    let PinTarget::Point { at: graded_at } = graded.pins[0].target else {
        panic!("point pin");
    };
    assert!(
        (graded_at.x - (pin_center.x + (base_at.x - pin_center.x) * rule.scale_x)).abs() < 1e-9
    );
    assert!(
        (graded_at.y - (pin_center.y + (base_at.y - pin_center.y) * rule.scale_y)).abs() < 1e-9
    );

    // Trims and buttonholes scale their sizes and positions.
    let mean = (rule.scale_x * rule.scale_y).sqrt();
    assert!((graded.trims[0].spacing_mm - base.trims[0].spacing_mm * mean).abs() < 1e-9);
    assert!((graded.trims[0].size_mm - base.trims[0].size_mm * mean).abs() < 1e-9);
    let hole_center = piece_center(&base, &base.buttonholes[0].piece);
    assert!(
        (graded.buttonholes[0].at.x
            - (hole_center.x + (base.buttonholes[0].at.x - hole_center.x) * rule.scale_x))
            .abs()
            < 1e-9
    );
    assert!(
        (graded.buttonholes[0].length_mm - base.buttonholes[0].length_mm * rule.scale_x).abs()
            < 1e-9
    );
}

#[test]
fn grade_nest_places_six_sizes_side_by_side_without_overlap() {
    let base = create_pattern(TemplateKind::Ensemble, Some("Ensemble base"));
    let spacing = 40.0;
    let nest = grade_nest(&base, GradeSize::M, &GradeSize::ALL, spacing).unwrap();
    nest.validate().unwrap();
    assert_eq!(nest.pieces.len(), base.pieces.len() * 6);
    assert_eq!(nest.pleats.len(), base.pleats.len() * 6);
    assert_eq!(nest.trims.len(), base.trims.len() * 6);
    assert_eq!(nest.buttonholes.len(), base.buttonholes.len() * 6);
    assert_eq!(nest.tacks.len(), base.tacks.len() * 6);
    for size in GradeSize::ALL {
        let suffix = format!("@{}", size.as_str());
        assert!(nest.pieces.iter().all(|p| p.id.ends_with(&suffix)
            || nest.pieces.iter().any(|other| other.id.ends_with(&suffix))));
        assert!(nest.pieces.iter().any(|piece| piece.id.ends_with(&suffix)));
        assert!(nest
            .sewing
            .iter()
            .any(|relation| relation.a.piece.ends_with(&suffix)
                && relation.b.piece.ends_with(&suffix)));
        assert!(nest.pleats.iter().any(|pleat| pleat.id.ends_with(&suffix)));
        assert!(nest.trims.iter().any(|trim| trim.id.ends_with(&suffix)));
        assert!(nest
            .buttonholes
            .iter()
            .any(|hole| hole.id.ends_with(&suffix)));
    }
    // Each size copy occupies its own horizontal band with at least spacing between bands.
    let mut bands = Vec::new();
    for size in GradeSize::ALL {
        let suffix = format!("@{}", size.as_str());
        let mut min_x = f64::INFINITY;
        let mut max_x = f64::NEG_INFINITY;
        for piece in nest.pieces.iter().filter(|p| p.id.ends_with(&suffix)) {
            for p in piece.outline.flatten(0.5) {
                min_x = min_x.min(p.x);
                max_x = max_x.max(p.x);
            }
        }
        bands.push((min_x, max_x));
    }
    for pair in bands.windows(2) {
        assert!(pair[1].0 >= pair[0].1 + spacing - 1e-6);
    }
    assert!(grade_nest(&base, GradeSize::M, &[], spacing).is_err());
    assert!(grade_nest(&base, GradeSize::M, &GradeSize::ALL, -1.0).is_err());
}

#[test]
fn graded_pattern_survives_save_and_load() {
    let base = create_pattern(TemplateKind::Ensemble, Some("Ensemble base"));
    let graded = grade_pattern(&base, GradeSize::M, GradeSize::S).unwrap();
    let mut path = std::env::temp_dir();
    path.push(format!(
        "muslin-v19-grading-{}-{}.muslin",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    graded.save(&path).unwrap();
    let loaded = Pattern::load(&path).unwrap();
    let _ = std::fs::remove_file(&path);
    assert_eq!(loaded, graded);
    let nest = grade_nest(&base, GradeSize::M, &GradeSize::ALL, 30.0).unwrap();
    assert_eq!(nest.summary().unwrap().piece_count, base.pieces.len() * 6);
}
