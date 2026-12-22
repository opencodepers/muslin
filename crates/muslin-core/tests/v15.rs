use muslin_core::mesh::{build_topology, MeshConfig};
use muslin_core::templates::create_pattern;
use muslin_core::{
    add_pleat, add_trim, export_gltf_string, export_obj_with_options, get_block, insert_block,
    list_blocks, rename_piece, set_outline_point, set_trim, simulate, BlockKind, BlockSize,
    FabricKind, GltfOptions, ObjOptions, Pattern, PatternSummary, Pleat, PleatKind, PointField,
    SimConfig, TemplateKind, Trim, TrimAttachment, TrimKind, Vec2, Vec3,
};

fn persist_round_trip(pattern: &Pattern) -> Pattern {
    let json = serde_json::to_string_pretty(pattern).expect("serialize pattern");
    let loaded: Pattern = serde_json::from_str(&json).expect("deserialize pattern");
    assert_eq!(&loaded, pattern);
    loaded
}

#[test]
fn ensemble_template_has_blocks_pleats_trims_and_round_trips() {
    let pattern = create_pattern(TemplateKind::Ensemble, Some("Test ensemble"));
    pattern.validate().expect("ensemble validates");
    assert_eq!(pattern.pieces.len(), 5);
    let ids: Vec<&str> = pattern.pieces.iter().map(|p| p.id.as_str()).collect();
    assert_eq!(
        ids,
        [
            "shirt_front",
            "shirt_back",
            "skirt_front",
            "skirt_back",
            "sleeve"
        ]
    );
    assert_eq!(pattern.sewing.len(), 9);
    assert_eq!(pattern.trims.len(), 3);
    let kinds: Vec<TrimKind> = pattern.trims.iter().map(|t| t.kind).collect();
    assert!(kinds.contains(&TrimKind::Zipper));
    assert!(kinds.contains(&TrimKind::Button));
    assert!(kinds.contains(&TrimKind::Piping));
    let zipper = pattern
        .trims
        .iter()
        .find(|t| t.kind == TrimKind::Zipper)
        .unwrap();
    assert!(matches!(
        zipper.attachment,
        TrimAttachment::InternalLine { .. }
    ));
    let piping = pattern
        .trims
        .iter()
        .find(|t| t.kind == TrimKind::Piping)
        .unwrap();
    assert!(matches!(piping.attachment, TrimAttachment::Seam { .. }));
    let box_pleats: Vec<&Pleat> = pattern
        .pleats
        .iter()
        .filter(|p| p.kind == PleatKind::Box)
        .collect();
    assert_eq!(box_pleats.len(), 2);
    assert!(pattern
        .pleats
        .iter()
        .any(|p| p.kind == PleatKind::Knife && p.count == 2));

    let loaded = persist_round_trip(&pattern);
    assert_eq!(loaded.trims, pattern.trims);
    assert_eq!(loaded.pleats, pattern.pleats);
    assert_eq!(loaded.schema_version, 1);
    SummaryCheck::check(&loaded);
}

struct SummaryCheck;

impl SummaryCheck {
    fn check(pattern: &Pattern) {
        let summary: PatternSummary = pattern.summary().expect("summary");
        assert_eq!(summary.trim_count, 3);
        assert_eq!(summary.pleat_count, 6);
    }
}

#[test]
fn trim_edit_commands_validate_and_round_trip() {
    let mut pattern = create_pattern(TemplateKind::Tshirt, None);
    let trim = Trim {
        id: "hem-piping".to_owned(),
        name: "Hem piping".to_owned(),
        piece: "front".to_owned(),
        kind: TrimKind::Piping,
        attachment: TrimAttachment::Seam {
            seam: "side_left".to_owned(),
        },
        spacing_mm: 8.0,
        size_mm: 7.0,
        offset_mm: 2.0,
        start_mm: 0.0,
        material: FabricKind::Silk,
        buttonhole: None,
        fastened: true,
        open_fraction: 0.0,
    };
    add_trim(&mut pattern, trim.clone()).expect("add trim");
    assert_eq!(pattern.trims.len(), 1);
    assert!(
        add_trim(&mut pattern, trim.clone()).is_err(),
        "duplicate id rejected"
    );
    let mut moved = trim.clone();
    moved.offset_mm = 12.0;
    moved.start_mm = 25.0;
    moved.spacing_mm = 5.0;
    moved.size_mm = 9.0;
    moved.material = FabricKind::Satin;
    set_trim(&mut pattern, moved).expect("move trim");
    let loaded = persist_round_trip(&pattern);
    let saved = &loaded.trims[0];
    assert_eq!(saved.offset_mm, 12.0);
    assert_eq!(saved.start_mm, 25.0);
    assert_eq!(saved.spacing_mm, 5.0);
    assert_eq!(saved.size_mm, 9.0);
    assert_eq!(saved.material, FabricKind::Satin);
    assert!(matches!(saved.attachment, TrimAttachment::Seam { .. }));

    let bad = Trim {
        id: "bad".to_owned(),
        piece: "front".to_owned(),
        kind: TrimKind::Button,
        attachment: TrimAttachment::Seam {
            seam: "missing".to_owned(),
        },
        spacing_mm: 60.0,
        size_mm: 18.0,
        offset_mm: 0.0,
        start_mm: 0.0,
        material: FabricKind::CottonPoplin,
        buttonhole: None,
        fastened: true,
        open_fraction: 0.0,
        name: "Bad".to_owned(),
    };
    assert!(
        add_trim(&mut pattern, bad).is_err(),
        "unknown seam rejected"
    );
}

#[test]
fn trims_follow_cloth_and_export_in_obj_and_gltf() {
    let pattern = create_pattern(TemplateKind::Ensemble, None);
    let config = SimConfig {
        avatar: true,
        steps: 6,
        substeps: 1,
        iterations: 4,
        spacing_mm: 70.0,
        ..SimConfig::default()
    };
    let result = simulate(&pattern, &config).expect("simulate ensemble");
    assert_eq!(result.summary.trim_count, 3);
    assert_eq!(result.trims.len(), 3);
    let zipper = result
        .trims
        .iter()
        .find(|t| t.id == "front-zipper")
        .unwrap();
    let buttons = result
        .trims
        .iter()
        .find(|t| t.id == "front-buttons")
        .unwrap();
    let piping = result.trims.iter().find(|t| t.id == "neck-piping").unwrap();
    assert!(!zipper.thread_triangles.is_empty());
    assert!(!buttons.thread_triangles.is_empty());
    assert!(!piping.triangles.is_empty());
    for trim in &result.trims {
        assert!(!trim.vertices.is_empty());
        assert!(!trim.triangles.is_empty());
        assert_eq!(trim.bindings.len(), trim.vertices.len());
        for binding in &trim.bindings {
            assert!((binding.triangle as usize) < result.triangles.len());
            let sum: f64 = binding.weights.iter().sum();
            assert!((sum - 1.0).abs() < 1e-6);
        }
        // Bound vertices follow the cloth triangles: translating every cloth particle
        // translates the evaluated trim by the same vector.
        let shift = Vec3::new(0.3, -0.2, 0.7);
        let shifted: Vec<Vec3> = result
            .positions_m
            .iter()
            .map(|p| Vec3::new(p.x + shift.x, p.y + shift.y, p.z + shift.z))
            .collect();
        let evaluated = trim.evaluated_vertices(&shifted, &result.triangles);
        let error = evaluated
            .iter()
            .zip(&trim.vertices)
            .map(|(fin, saved)| {
                (fin.x - shift.x - saved.x).powi(2)
                    + (fin.y - shift.y - saved.y).powi(2)
                    + (fin.z - shift.z - saved.z).powi(2)
            })
            .fold(0.0_f64, f64::max);
        assert!(error < 1e-9, "trim '{}' did not follow the cloth", trim.id);
        // The draped cloth moves trim vertices out of the flat pattern plane.
        let z_range = trim
            .vertices
            .iter()
            .map(|v| v.z)
            .fold(f64::NEG_INFINITY, f64::max)
            - trim
                .vertices
                .iter()
                .map(|v| v.z)
                .fold(f64::INFINITY, f64::min);
        assert!(z_range > 1e-4, "trim '{}' is flat", trim.id);
    }
    // Piping tube lies on the cloth surface with a positive radius.
    let max_z = piping
        .vertices
        .iter()
        .map(|v| v.z)
        .fold(f64::NEG_INFINITY, f64::max);
    assert!(max_z > 0.0);

    let obj = export_obj_with_options(&result, &ObjOptions::default()).expect("obj export");
    for needle in [
        "g trim_front-zipper\n",
        "g trim_front-buttons\n",
        "g trim_neck-piping\n",
        "usemtl trim_thread\n",
        "usemtl fabric_denim\n",
    ] {
        assert!(obj.contains(needle), "OBJ missing {needle:?}");
    }
    let gltf = export_gltf_string(&result, &GltfOptions::default()).expect("gltf export");
    let parsed: serde_json::Value = serde_json::from_str(&gltf).expect("gltf json");
    let names: Vec<String> = parsed["nodes"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|node| node["name"].as_str().map(str::to_owned))
        .collect();
    assert!(
        names.iter().any(|name| name.contains("trim_front-zipper")),
        "{names:?}"
    );
    assert!(
        names.iter().any(|name| name.contains("trim_front-buttons")),
        "{names:?}"
    );
    assert!(
        names.iter().any(|name| name.contains("trim_neck-piping")),
        "{names:?}"
    );
    // Result JSON round trip keeps every trim and its bindings.
    let json = serde_json::to_string(&result).unwrap();
    let loaded: muslin_core::SimulationResult = serde_json::from_str(&json).unwrap();
    assert_eq!(loaded.trims, result.trims);
}

#[test]
fn blocks_insert_as_editable_pieces_with_darts_and_seams() {
    assert_eq!(list_blocks(None, None).len(), 15);
    assert_eq!(
        list_blocks(Some(BlockKind::Skirt), Some(BlockSize::M)).len(),
        1
    );
    let info = get_block(BlockKind::Bodice, BlockSize::M);
    assert_eq!(info.pieces, ["front", "back"]);
    assert!(info.width_mm > 900.0, "full front and back panels");

    let mut pattern = create_pattern(TemplateKind::Stack, None);
    let before = pattern.pieces.len();
    let ids = insert_block(
        &mut pattern,
        BlockKind::Bodice,
        BlockSize::L,
        2000.0,
        0.0,
        Some("custom"),
    )
    .expect("insert bodice");
    assert_eq!(ids, ["custom_front", "custom_back"]);
    assert_eq!(pattern.pieces.len(), before + 2);
    assert!(insert_block(
        &mut pattern,
        BlockKind::Bodice,
        BlockSize::L,
        0.0,
        0.0,
        Some("custom")
    )
    .is_err());
    let inserted = pattern
        .pieces
        .iter()
        .find(|p| p.id == "custom_front")
        .unwrap();
    assert!(inserted.seam_lines.iter().any(|s| s.id == "neckline"));
    assert!(
        inserted
            .internal_lines
            .iter()
            .filter(|line| line.kind == muslin_core::InternalLineKind::Dart)
            .count()
            >= 2
    );

    // Normal edit commands work on the inserted block pieces.
    rename_piece(&mut pattern, "custom_front", "Bodice front edited").expect("rename block piece");
    set_outline_point(
        &mut pattern,
        "custom_front",
        Some("hem"),
        PointField::To,
        Vec2::new(2515.0, 8.0),
    )
    .expect("move block outline point");
    let edited = pattern
        .pieces
        .iter()
        .find(|p| p.id == "custom_front")
        .unwrap();
    assert_eq!(edited.name, "Bodice front edited");
    pattern
        .validate()
        .expect("pattern with edited block validates");
    persist_round_trip(&pattern);
}

#[test]
fn pleat_kind_and_count_change_fold_geometry() {
    let base = create_pattern(TemplateKind::Drape, None);
    let piece_id = base.pieces[0].id.clone();
    let make = |count: u32, kind: PleatKind| {
        let mut pattern = base.clone();
        add_pleat(
            &mut pattern,
            Pleat {
                id: "test-pleat".to_owned(),
                name: "Test pleat".to_owned(),
                piece: piece_id.clone(),
                start: Vec2::new(-150.0, 420.0),
                end: Vec2::new(-150.0, 180.0),
                width_mm: 50.0,
                depth_mm: 18.0,
                kind,
                count,
                spacing_mm: 0.0,
                fold_direction: 1,
            },
        )
        .expect("add pleat");
        pattern.validate().expect("pleat pattern validates");
        pattern
    };
    let config = MeshConfig {
        spacing_mm: 40.0,
        ..MeshConfig::default()
    };
    let shifted = |pattern: &Pattern| {
        let topology = build_topology(pattern, &config).expect("topology");
        let moved = topology
            .pleat_offsets_mm
            .iter()
            .filter(|offset| offset.x.abs() + offset.y.abs() > 1e-6)
            .count();
        let max_lift = topology
            .pleat_lifts_mm
            .iter()
            .fold(0.0_f64, |a, b| a.max(b.abs()));
        assert!(max_lift > 0.0);
        moved
    };
    let knife_one = shifted(&make(1, PleatKind::Knife));
    let knife_three = shifted(&make(3, PleatKind::Knife));
    let box_one = shifted(&make(1, PleatKind::Box));
    assert!(knife_one > 0);
    assert!(knife_three > knife_one, "{knife_three} vs {knife_one}");
    assert!(box_one > 0);

    let mut invalid = base.clone();
    let err = add_pleat(
        &mut invalid,
        Pleat {
            id: "zero".to_owned(),
            name: "Zero".to_owned(),
            piece: piece_id,
            start: Vec2::new(-150.0, 420.0),
            end: Vec2::new(-150.0, 180.0),
            width_mm: 50.0,
            depth_mm: 18.0,
            kind: PleatKind::Box,
            count: 0,
            spacing_mm: 0.0,
            fold_direction: 1,
        },
    );
    assert!(err.is_err(), "pleat count 0 is rejected");
}
