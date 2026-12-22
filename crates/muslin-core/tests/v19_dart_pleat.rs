use muslin_core::edit::{
    add_dart, add_pleat, move_dart, move_pleat, remove_dart, resize_dart, resize_pleat,
    rotate_dart, set_dart_intake, set_pleat, set_pleat_fold, set_pleat_spacing, update_dart,
};
use muslin_core::math::Vec2;
use muslin_core::mesh::{build_topology, MeshConfig};
use muslin_core::pattern::{Pattern, Pleat, PleatKind};
use muslin_core::templates::{create_pattern, TemplateKind};

fn canvas_pattern() -> Pattern {
    create_pattern(TemplateKind::Panel, None)
}

fn total_offset(topology: &muslin_core::mesh::ClothTopology) -> f64 {
    topology
        .pleat_offsets_mm
        .iter()
        .map(|offset| offset.length())
        .sum()
}

fn pleat(id: &str, start: Vec2, end: Vec2, kind: PleatKind, count: u32) -> Pleat {
    Pleat {
        id: id.to_owned(),
        name: id.to_owned(),
        piece: "panel".to_owned(),
        start,
        end,
        width_mm: 20.0,
        depth_mm: 10.0,
        kind,
        count,
        spacing_mm: 0.0,
        fold_direction: 1,
    }
}

#[test]
fn dart_place_move_rotate_resize_and_delete() {
    let mut pattern = canvas_pattern();
    add_dart(
        &mut pattern,
        "panel",
        "dart-1",
        "Bust dart",
        Vec2::new(100.0, 300.0),
        Vec2::new(80.0, 180.0),
        Vec2::new(120.0, 180.0),
    )
    .unwrap();
    let line = |p: &Pattern| {
        p.pieces[0]
            .internal_lines
            .iter()
            .find(|line| line.id == "dart-1")
            .unwrap()
            .dart
            .unwrap()
    };
    let original = line(&pattern);
    assert!((original.intake_mm() - 40.0).abs() < 1e-6);

    // Move translates apex and both legs by the same offset.
    move_dart(&mut pattern, "panel", "dart-1", 15.0, -10.0).unwrap();
    let moved = line(&pattern);
    assert!((moved.apex.x - 115.0).abs() < 1e-6);
    assert!((moved.apex.y - 290.0).abs() < 1e-6);
    assert!((moved.leg_a.x - 95.0).abs() < 1e-6);
    assert!((moved.leg_b.x - 135.0).abs() < 1e-6);
    assert!((moved.intake_mm() - original.intake_mm()).abs() < 1e-6);

    // A rejected move leaves the dart unchanged.
    let before = pattern.clone();
    assert!(move_dart(&mut pattern, "panel", "dart-1", f64::NAN, 1.0).is_err());
    assert_eq!(pattern, before);
    assert!(move_dart(&mut pattern, "panel", "missing", 1.0, 1.0).is_err());
    assert_eq!(pattern, before);

    // Rotate preserves intake and length.
    rotate_dart(&mut pattern, "panel", "dart-1", 30.0).unwrap();
    let rotated = line(&pattern);
    assert!((rotated.intake_mm() - original.intake_mm()).abs() < 1e-6);
    assert!((rotated.length_mm() - original.length_mm()).abs() < 1e-6);

    // Resize intake and length together.
    resize_dart(&mut pattern, "panel", "dart-1", Some(24.0), Some(150.0)).unwrap();
    let resized = line(&pattern);
    assert!((resized.intake_mm() - 24.0).abs() < 1e-6);
    assert!((resized.length_mm() - 150.0).abs() < 1e-6);

    // Resize length alone keeps the intake; the old set_dart_intake still works.
    resize_dart(&mut pattern, "panel", "dart-1", None, Some(90.0)).unwrap();
    assert!((line(&pattern).length_mm() - 90.0).abs() < 1e-6);
    assert!((line(&pattern).intake_mm() - 24.0).abs() < 1e-6);
    set_dart_intake(&mut pattern, "panel", "dart-1", 14.0).unwrap();
    assert!((line(&pattern).intake_mm() - 14.0).abs() < 1e-6);

    // update_dart still edits individual points.
    update_dart(
        &mut pattern,
        "panel",
        "dart-1",
        Some(Vec2::new(120.0, 290.0)),
        None,
        None,
    )
    .unwrap();
    assert!((line(&pattern).apex.x - 120.0).abs() < 1e-6);

    // Invalid resize values are rejected atomically.
    let before = pattern.clone();
    assert!(resize_dart(&mut pattern, "panel", "dart-1", Some(0.5), None).is_err());
    assert!(resize_dart(&mut pattern, "panel", "dart-1", None, Some(-3.0)).is_err());
    assert_eq!(pattern, before);

    // Delete removes the full dart.
    remove_dart(&mut pattern, "panel", "dart-1").unwrap();
    assert!(pattern.pieces[0].internal_lines.is_empty());
    assert!(remove_dart(&mut pattern, "panel", "dart-1").is_err());
}

#[test]
fn remove_dart_rejects_non_dart_lines() {
    let mut pattern = canvas_pattern();
    muslin_core::edit::add_internal_line(
        &mut pattern,
        "panel",
        "guide-1",
        "Guide",
        muslin_core::pattern::InternalLineKind::Guide,
        Vec2::new(0.0, 50.0),
        Vec2::new(0.0, 200.0),
    )
    .unwrap();
    let before = pattern.clone();
    let err = remove_dart(&mut pattern, "panel", "guide-1").unwrap_err();
    assert!(err.to_string().contains("not a dart"), "{err}");
    assert_eq!(pattern, before);
}

#[test]
fn pleat_add_move_resize_spacing_and_fold() {
    let mut pattern = canvas_pattern();
    let base = pleat(
        "pleat-1",
        Vec2::new(-100.0, 40.0),
        Vec2::new(-100.0, 360.0),
        PleatKind::Knife,
        3,
    );
    add_pleat(&mut pattern, base).unwrap();
    assert_eq!(pattern.pleats[0].pitch_mm(), 20.0);

    // Move translates both endpoints.
    move_pleat(&mut pattern, "pleat-1", 12.0, -8.0).unwrap();
    assert!((pattern.pleats[0].start.x + 88.0).abs() < 1e-6);
    assert!((pattern.pleats[0].end.y - 352.0).abs() < 1e-6);

    // Resize width and depth.
    resize_pleat(&mut pattern, "pleat-1", Some(26.0), Some(14.0)).unwrap();
    assert_eq!(pattern.pleats[0].width_mm, 26.0);
    assert_eq!(pattern.pleats[0].depth_mm, 14.0);
    assert_eq!(pattern.pleats[0].pitch_mm(), 26.0);
    assert!(resize_pleat(&mut pattern, "pleat-1", Some(0.0), None).is_err());

    // Spacing changes the mesh offsets of repeated pleats.
    let config = MeshConfig {
        spacing_mm: 20.0,
        flatten_tolerance_mm: 0.5,
    };
    let default_topology = build_topology(&pattern, &config).unwrap();
    let default_total = total_offset(&default_topology);
    assert!(
        default_total > 0.0,
        "default knife pleat should offset cloth"
    );
    set_pleat_spacing(&mut pattern, "pleat-1", 42.0).unwrap();
    assert_eq!(pattern.pleats[0].pitch_mm(), 42.0);
    let spaced_topology = build_topology(&pattern, &config).unwrap();
    let spaced_total = total_offset(&spaced_topology);
    assert!(
        (spaced_total - default_total).abs() > 1.0,
        "spacing should move repeated pleat bands ({default_total} vs {spaced_total})"
    );

    // Reset spacing to the band width.
    set_pleat_spacing(&mut pattern, "pleat-1", 0.0).unwrap();
    assert_eq!(pattern.pleats[0].pitch_mm(), pattern.pleats[0].width_mm);
    let reset_total = total_offset(&build_topology(&pattern, &config).unwrap());
    assert!((reset_total - default_total).abs() < 1e-9);

    // Fold direction mirrors the knife fold to the other side of the fold line.
    set_pleat_fold(&mut pattern, "pleat-1", PleatKind::Knife, -1).unwrap();
    assert_eq!(pattern.pleats[0].fold_direction, -1);
    let mirrored = build_topology(&pattern, &config).unwrap();
    assert!(
        (total_offset(&mirrored) - default_total).abs() > 1.0,
        "fold direction should mirror the fold side"
    );
    assert!(set_pleat_fold(&mut pattern, "pleat-1", PleatKind::Knife, 2).is_err());

    // Box pleats fold on both sides; a negative direction is stored as 0.
    set_pleat_fold(&mut pattern, "pleat-1", PleatKind::Box, -1).unwrap();
    assert_eq!(pattern.pleats[0].kind, PleatKind::Box);
    assert_eq!(pattern.pleats[0].fold_direction, 0);
    let box_topology = build_topology(&pattern, &config).unwrap();
    assert!(total_offset(&box_topology) > 0.0);

    // set_pleat replaces geometry and still validates.
    let mut updated = pattern.pleats[0].clone();
    updated.depth_mm = 12.0;
    set_pleat(&mut pattern, updated).unwrap();
    assert_eq!(pattern.pleats[0].depth_mm, 12.0);

    // Invalid edits are rejected atomically.
    let before = pattern.clone();
    assert!(set_pleat_spacing(&mut pattern, "pleat-1", -1.0).is_err());
    assert!(set_pleat_spacing(&mut pattern, "missing", 10.0).is_err());
    assert!(move_pleat(&mut pattern, "pleat-1", f64::INFINITY, 0.0).is_err());
    assert_eq!(pattern, before);
}

#[test]
fn pleat_new_fields_round_trip_and_old_json_loads() {
    let mut pattern = canvas_pattern();
    let mut p = pleat(
        "pleat-1",
        Vec2::new(-100.0, 40.0),
        Vec2::new(-100.0, 360.0),
        PleatKind::Knife,
        2,
    );
    p.spacing_mm = 32.0;
    p.fold_direction = -1;
    add_pleat(&mut pattern, p).unwrap();

    // Old pattern JSON without the new fields loads with defaults.
    let mut value = serde_json::to_value(&pattern).unwrap();
    let pleats = value["pleats"].as_array_mut().unwrap();
    pleats[0].as_object_mut().unwrap().remove("spacing_mm");
    pleats[0].as_object_mut().unwrap().remove("fold_direction");
    let legacy: Pattern = serde_json::from_value(value).unwrap();
    assert_eq!(legacy.pleats[0].spacing_mm, 0.0);
    assert_eq!(legacy.pleats[0].fold_direction, 1);
    assert_eq!(legacy.pleats[0].pitch_mm(), legacy.pleats[0].width_mm);

    // Save and load keeps the new fields.
    let path = std::env::temp_dir().join(format!(
        "muslin-v19-pleat-{}-{}.muslin",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    pattern.save(&path).unwrap();
    let loaded = Pattern::load(&path).unwrap();
    let _ = std::fs::remove_file(&path);
    assert_eq!(loaded.pleats[0].spacing_mm, 32.0);
    assert_eq!(loaded.pleats[0].fold_direction, -1);
    assert_eq!(loaded, pattern);
}

#[test]
fn validation_rejects_bad_pleat_spacing_and_fold() {
    let mut pattern = canvas_pattern();
    add_pleat(
        &mut pattern,
        pleat(
            "pleat-1",
            Vec2::new(-100.0, 40.0),
            Vec2::new(-100.0, 360.0),
            PleatKind::Knife,
            1,
        ),
    )
    .unwrap();
    pattern.pleats[0].spacing_mm = -5.0;
    let err = pattern.validate().unwrap_err().to_string();
    assert!(err.contains("spacing_mm"), "{err}");
    pattern.pleats[0].spacing_mm = 0.0;
    pattern.pleats[0].fold_direction = 3;
    let err = pattern.validate().unwrap_err().to_string();
    assert!(err.contains("fold_direction"), "{err}");
    pattern.pleats[0].fold_direction = 1;
    pattern.validate().unwrap();
}
