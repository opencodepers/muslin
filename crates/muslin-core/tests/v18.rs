//! v1.8.0: SVG/DXF pattern import, layered pressure garments, and body motion cycles.

use muslin_core::bench::pressure_layer_pattern;
use muslin_core::templates::create_pattern;
use muslin_core::{
    import_pattern_file, simulate, BodyMotion, FabricKind, InternalLineKind, LayerSetting, Pattern,
    PatternImportOptions, SimConfig, TemplateKind,
};
use std::path::PathBuf;

fn examples_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../examples/patterns")
}

fn temp_path(name: &str) -> PathBuf {
    let mut path = std::env::temp_dir();
    path.push(format!(
        "muslin-v18-{}-{}-{name}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    path
}

#[test]
fn svg_and_dxf_patterns_round_trip_and_sew_through_a_drape() {
    for file_name in ["muslin_sample_tee.svg", "muslin_sample_tee.dxf"] {
        let path = examples_dir().join(file_name);
        let options = PatternImportOptions::default();
        let (pattern, report) = import_pattern_file(&path, &options).expect("import sample");
        assert_eq!(report.piece_count, 2, "{file_name}");
        assert_eq!(report.hole_count, 1, "{file_name}");
        assert_eq!(report.grainline_count, 2, "{file_name}");
        assert_eq!(report.sewing_relation_count, 2, "{file_name}");
        assert_eq!(pattern.pieces.len(), 2);
        assert_eq!(pattern.sewing.len(), 2);
        assert!(report.mm_per_unit > 0.0 && report.elapsed_ms >= 0.0);
        for piece in &pattern.pieces {
            assert!(!piece.seam_lines.is_empty(), "{file_name} {}", piece.id);
            assert!(piece
                .internal_lines
                .iter()
                .any(|line| line.kind == InternalLineKind::Grainline));
        }
        let holes: usize = pattern
            .pieces
            .iter()
            .flat_map(|piece| piece.internal_lines.iter())
            .filter(|line| line.kind == InternalLineKind::Hole)
            .count();
        assert_eq!(holes, 1);

        // Round trip through the .muslin JSON format.
        let out = temp_path(&format!("{file_name}.muslin"));
        pattern.save(&out).expect("save imported pattern");
        let loaded = Pattern::load(&out).expect("load imported pattern");
        loaded.validate().expect("validate loaded pattern");
        assert_eq!(loaded, pattern);
        let _ = std::fs::remove_file(&out);

        // Sewn pieces survive a full flat drape with finite geometry and closed stitches.
        let config = SimConfig {
            steps: 35,
            spacing_mm: 50.0,
            substeps: 1,
            iterations: 6,
            ..SimConfig::default()
        };
        let result = simulate(&pattern, &config).expect("imported pattern drapes");
        result.validate().expect("result validates");
        assert_eq!(result.summary.sewing_relation_count, 2);
        assert!(
            result.summary.stitch_constraint_count > 0,
            "{file_name}: imported seams must create stitches"
        );
        assert!(result.summary.stitch_gap_max_mm < 1.0, "{file_name}");
        assert!(result.positions_m.iter().all(|p| p.is_finite()));
    }
}

#[test]
fn pattern_import_scale_and_mm_units_are_honoured() {
    let path = examples_dir().join("muslin_sample_tee.svg");
    let options = PatternImportOptions {
        scale: 2.0,
        layer: 2,
        sew_matching_edges: false,
    };
    let (pattern, report) = import_pattern_file(&path, &options).expect("scaled import");
    assert_eq!(report.piece_count, 2);
    assert_eq!(report.sewing_relation_count, 0);
    assert!(pattern.pieces.iter().all(|piece| piece.layer == 2));
    let bounds = pattern.pieces[0].outline.flatten(0.1);
    let min_x = bounds.iter().map(|p| p.x).fold(f64::INFINITY, f64::min);
    let max_x = bounds.iter().map(|p| p.x).fold(f64::NEG_INFINITY, f64::max);
    // The sample front piece is 250 mm wide; at 2x it must be 500 mm wide.
    assert!(
        (max_x - min_x - 500.0).abs() < 0.01,
        "width {}",
        max_x - min_x
    );
}

#[test]
fn layered_pressure_garments_keep_inner_and_outer_layers_separated() {
    let pattern = pressure_layer_pattern(2);
    pattern.validate().expect("layered pattern valid");
    assert_eq!(pattern.pieces.len(), 8);
    let mut config = SimConfig {
        avatar: true,
        steps: 35,
        spacing_mm: 45.0,
        substeps: 1,
        iterations: 8,
        pressure_pa: 12.0,
        ..SimConfig::with_fabric(FabricKind::CottonPoplin)
    };
    config.layer_settings = vec![
        LayerSetting {
            layer: 0,
            fabric: Some(FabricKind::CottonPoplin),
            pressure_scale: 1.0,
        },
        LayerSetting {
            layer: 1,
            fabric: Some(FabricKind::Wool),
            pressure_scale: 2.0,
        },
    ];
    config.validate().expect("layer settings valid");
    let result = simulate(&pattern, &config).expect("layered pressure drape");
    result.validate().expect("result validates");
    assert_eq!(result.summary.layer_settings.len(), 2);
    assert!(result.positions_m.iter().all(|p| p.is_finite()));
    let half = pattern.pieces.len() / 2;
    let radial_mean = |piece_range: std::ops::Range<usize>| -> (usize, f64) {
        let mut sum = 0.0;
        let mut count = 0usize;
        for piece in &result.pieces[piece_range] {
            for p in &result.positions_m[piece.particle_range[0]..piece.particle_range[1]] {
                sum += (p.x * p.x + p.z * p.z).sqrt();
                count += 1;
            }
        }
        (count, sum / count.max(1) as f64)
    };
    let (inner_count, inner_radius) = radial_mean(0..half);
    let (outer_count, outer_radius) = radial_mean(half..pattern.pieces.len());
    assert!(inner_count > 0 && outer_count > 0);
    assert!(
        outer_radius > inner_radius + 0.001,
        "outer layer radius {outer_radius:.4} must stay outside inner {inner_radius:.4}"
    );

    // A 3-layer stack with scales 0..2 also validates and runs.
    let pattern3 = pressure_layer_pattern(3);
    let mut config3 = config.clone();
    config3.steps = 15;
    config3.spacing_mm = 55.0;
    config3.layer_settings.push(LayerSetting {
        layer: 2,
        fabric: Some(FabricKind::Denim),
        pressure_scale: 2.0,
    });
    let result3 = simulate(&pattern3, &config3).expect("three-layer drape");
    assert_eq!(result3.summary.layer_settings.len(), 3);
    assert!(result3.positions_m.iter().all(|p| p.is_finite()));

    // Pressure scales outside 0..=2 and duplicate layers are rejected.
    let mut bad = config.clone();
    bad.layer_settings[0].pressure_scale = 2.5;
    assert!(bad.validate().is_err());
    let mut bad = config;
    bad.layer_settings.push(LayerSetting {
        layer: 1,
        fabric: None,
        pressure_scale: 1.0,
    });
    assert!(bad.validate().is_err());
}

#[test]
fn walk_and_turn_cycles_move_the_body_while_cloth_stays_sewn() {
    let pattern = create_pattern(TemplateKind::Tshirt, None);
    for (motion, min_displacement, max_gap_mm) in [
        (BodyMotion::Walk, 0.0005, 5.0),
        (BodyMotion::Turn, 0.003, 8.0),
    ] {
        let config = SimConfig {
            avatar: true,
            steps: 40,
            spacing_mm: 40.0,
            substeps: 1,
            iterations: 8,
            body_motion: motion,
            body_motion_cycles: 1,
            ..SimConfig::with_fabric(FabricKind::CottonPoplin)
        };
        config.validate().expect("motion config valid");
        let result = simulate(&pattern, &config).expect("motion run");
        result.validate().expect("result validates");
        assert_eq!(result.summary.body_motion, motion);
        assert_eq!(result.summary.body_motion_start_step, 1);
        assert_eq!(result.summary.body_motion_end_step, 40);
        assert_eq!(result.summary.body_motion_cycles, 1);
        assert!(
            result.summary.body_motion_peak_displacement_m > min_displacement,
            "{motion}: cloth did not follow body (peak {})",
            result.summary.body_motion_peak_displacement_m
        );
        assert!(
            result.summary.stitch_gap_max_mm < max_gap_mm,
            "{motion}: stitch gap {} mm",
            result.summary.stitch_gap_max_mm
        );
        assert!(result.positions_m.iter().all(|p| p.is_finite()));
    }
    let mut invalid = SimConfig {
        body_motion: BodyMotion::Walk,
        ..SimConfig::default()
    };
    assert!(invalid.validate().is_err());
    invalid.avatar = true;
    invalid.body_motion_cycles = 0;
    assert!(invalid.validate().is_err());
}
