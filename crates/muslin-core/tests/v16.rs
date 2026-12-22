use muslin_core::{
    add_buttonhole, add_trim, export_glb_bytes, export_gltf_string, fasten_button, generate_rig,
    insert_block, remove_buttonhole, set_zipper_open, sew_block, simulate, unsew_block, BlockKind,
    BlockSize, Buttonhole, FabricKind, GltfOptions, SimConfig, TemplateKind, Trim, TrimAttachment,
    TrimKind, Vec2,
};

fn small_config() -> SimConfig {
    SimConfig {
        steps: 8,
        spacing_mm: 45.0,
        iterations: 4,
        ..SimConfig::with_fabric(FabricKind::CottonPoplin)
    }
}

#[test]
fn ensemble_buttonholes_fasten_and_unfasten_and_report_in_result() {
    let pattern = muslin_core::create_pattern(TemplateKind::Ensemble, None);
    pattern.validate().unwrap();
    assert_eq!(pattern.buttonholes.len(), 5);
    assert_eq!(pattern.summary().unwrap().buttonhole_count, 5);
    let button = pattern
        .trims
        .iter()
        .find(|trim| trim.kind == TrimKind::Button)
        .unwrap();
    assert_eq!(button.buttonhole.as_deref(), Some("placket-hole-1"));
    assert!(button.fastened);

    let mut config = small_config();
    config.avatar = true;
    let result = simulate(&pattern, &config).unwrap();
    assert_eq!(result.buttonholes.len(), 5);
    assert_eq!(result.summary.buttonhole_count, 5);
    assert_eq!(result.summary.fastened_button_count, 1);
    assert!(result.summary.trim_collider_count > 0);
    let result_button = result
        .trims
        .iter()
        .find(|trim| trim.id == "front-buttons")
        .unwrap();
    assert_eq!(result_button.buttonhole.as_deref(), Some("placket-hole-1"));
    assert!(result_button.fastened);
    assert!(result_button.collides);
    for hole in &result.buttonholes {
        assert!(!hole.vertices.is_empty());
        assert_eq!(hole.vertices.len(), hole.bindings.len());
        let evaluated = hole.evaluated_vertices(&result.positions_m, &result.triangles);
        for (a, b) in evaluated.iter().zip(&hole.vertices) {
            assert!(a.distance(*b) < 1e-9);
        }
    }
    let linked = result
        .buttonholes
        .iter()
        .find(|hole| hole.id == "placket-hole-1")
        .unwrap();
    assert_eq!(linked.button.as_deref(), Some("front-buttons"));
    assert!(linked.fastened);

    // Unfasten: closure becomes inactive, summaries and result flags follow.
    let mut loose = pattern.clone();
    fasten_button(&mut loose, "front-buttons", None, false).unwrap();
    let loose_result = simulate(&loose, &config).unwrap();
    assert_eq!(loose_result.summary.fastened_button_count, 0);
    let loose_trim = loose_result
        .trims
        .iter()
        .find(|trim| trim.id == "front-buttons")
        .unwrap();
    assert!(!loose_trim.fastened);
    let loose_hole = loose_result
        .buttonholes
        .iter()
        .find(|hole| hole.id == "placket-hole-1")
        .unwrap();
    assert_eq!(loose_hole.button.as_deref(), Some("front-buttons"));
    assert!(!loose_hole.fastened);

    // Fasten again succeeds and re-links.
    let mut again = loose.clone();
    let updated = fasten_button(&mut again, "front-buttons", Some("placket-hole-2"), true).unwrap();
    assert!(updated.fastened);
    assert_eq!(updated.buttonhole.as_deref(), Some("placket-hole-2"));
}

#[test]
fn buttonhole_edit_commands_validate_and_clear_links() {
    let mut pattern = muslin_core::create_pattern(TemplateKind::Tshirt, None);
    let hole = Buttonhole {
        id: "front-hole".to_owned(),
        name: "Front hole".to_owned(),
        piece: "front".to_owned(),
        at: Vec2::new(200.0, 400.0),
        angle_deg: 0.0,
        length_mm: 22.0,
    };
    add_buttonhole(&mut pattern, hole.clone()).unwrap();
    assert_eq!(pattern.buttonholes.len(), 1);
    assert!(
        add_buttonhole(&mut pattern, hole).is_err(),
        "duplicate rejected"
    );
    let trim = Trim {
        id: "front-button".to_owned(),
        name: "Front button".to_owned(),
        piece: "front".to_owned(),
        kind: TrimKind::Button,
        attachment: TrimAttachment::Seam {
            seam: "side_left".to_owned(),
        },
        spacing_mm: 60.0,
        size_mm: 16.0,
        offset_mm: 0.0,
        start_mm: 0.0,
        material: FabricKind::Leather,
        buttonhole: None,
        fastened: true,
        open_fraction: 0.0,
    };
    add_trim(&mut pattern, trim).unwrap();
    fasten_button(&mut pattern, "front-button", Some("front-hole"), true).unwrap();
    assert!(fasten_button(&mut pattern, "front-button", Some("missing"), true).is_err());
    remove_buttonhole(&mut pattern, "front-hole").unwrap();
    assert!(pattern.buttonholes.is_empty());
    assert_eq!(pattern.trims[0].buttonhole, None);
}

#[test]
fn zipper_open_fraction_changes_simulation_shape_and_reports() {
    let base = muslin_core::create_pattern(TemplateKind::Ensemble, None);
    let mut closed = base.clone();
    set_zipper_open(&mut closed, "front-zipper", 0.0).unwrap();
    let mut open = base.clone();
    set_zipper_open(&mut open, "front-zipper", 1.0).unwrap();
    assert!(set_zipper_open(&mut open, "front-zipper", 1.5).is_err());
    assert!(set_zipper_open(&mut open, "front-buttons", 0.5).is_err());

    let mut config = small_config();
    config.avatar = true;
    let closed_result = simulate(&closed, &config).unwrap();
    let open_result = simulate(&open, &config).unwrap();
    assert_eq!(
        closed_result.summary.zipper_constraint_count,
        open_result.summary.zipper_constraint_count
    );
    assert!(closed_result.summary.zipper_constraint_count > 0);
    assert_eq!(closed_result.summary.zipper_open_count, 0);
    assert_eq!(
        open_result.summary.zipper_open_count,
        open_result.summary.zipper_constraint_count
    );
    assert_eq!(closed_result.summary.zipper_open_count, 0);
    let closed_zip = closed_result
        .trims
        .iter()
        .find(|t| t.id == "front-zipper")
        .unwrap();
    let open_zip = open_result
        .trims
        .iter()
        .find(|t| t.id == "front-zipper")
        .unwrap();
    assert!(closed_zip.collides);
    assert_eq!(closed_zip.open_fraction, 0.0);
    assert_eq!(open_zip.open_fraction, 1.0);
    assert!(closed_zip.collides && open_zip.collides);
    let mut max_delta = 0.0_f64;
    for (a, b) in closed_result
        .positions_m
        .iter()
        .zip(&open_result.positions_m)
    {
        max_delta = max_delta.max(a.distance(*b));
    }
    assert!(
        max_delta > 0.0005,
        "open zipper must change the simulated garment shape, delta={max_delta}"
    );
    // Open zipper geometry: every tooth is listed and the open fraction opens teeth tooth by tooth.
    assert!(!closed_zip.teeth.is_empty());
    assert_eq!(closed_zip.teeth.len(), open_zip.teeth.len());
    assert!(closed_zip.teeth.iter().all(|tooth| !tooth.open));
    assert!(open_zip.teeth.iter().all(|tooth| tooth.open));
}

#[test]
fn sew_and_unsew_block_keeps_darts_editable_and_stitches_through_drape() {
    let mut pattern = muslin_core::create_pattern(TemplateKind::Drape, None);
    let pieces = insert_block(
        &mut pattern,
        BlockKind::Bodice,
        BlockSize::M,
        0.0,
        0.0,
        Some("blouse"),
    )
    .unwrap();
    assert!(pieces.contains(&"blouse_front".to_owned()));
    let sleeve_pieces = insert_block(
        &mut pattern,
        BlockKind::Sleeve,
        BlockSize::M,
        600.0,
        0.0,
        None,
    )
    .unwrap();
    assert_eq!(sleeve_pieces, vec!["sleeve".to_owned()]);
    let dart_before = pattern
        .pieces
        .iter()
        .find(|p| p.id == "blouse_front")
        .unwrap()
        .internal_lines
        .iter()
        .filter(|line| line.dart.is_some())
        .count();
    assert!(dart_before > 0, "bodice has darts");
    let created = sew_block(&mut pattern, "sleeve", None).unwrap();
    assert_eq!(created.len(), 3);
    let rels: Vec<_> = pattern
        .sewing
        .iter()
        .filter(|r| r.a.piece == "sleeve" || r.b.piece == "sleeve")
        .collect();
    assert!(rels
        .iter()
        .any(|r| r.a.seam == "cap_front" || r.b.seam == "cap_front"));
    assert!(rels
        .iter()
        .any(|r| r.a.seam == "cap_back" || r.b.seam == "cap_back"));
    assert!(rels
        .iter()
        .any(|r| r.a.seam == "underarm_left" || r.b.seam == "underarm_left"));
    // Darts and seam lines stay editable after sewing.
    let dart_after = pattern
        .pieces
        .iter()
        .find(|p| p.id == "blouse_front")
        .unwrap()
        .internal_lines
        .iter()
        .filter(|line| line.dart.is_some())
        .count();
    assert_eq!(dart_before, dart_after);
    muslin_core::rotate_dart(&mut pattern, "blouse_front", "waist_dart_front", 5.0)
        .or_else(|_| {
            let id = pattern
                .pieces
                .iter()
                .find(|p| p.id == "blouse_front")
                .unwrap()
                .internal_lines
                .iter()
                .find(|l| l.dart.is_some())
                .map(|l| l.id.clone())
                .unwrap();
            muslin_core::rotate_dart(&mut pattern, "blouse_front", &id, 5.0)
        })
        .expect("dart still editable after sewing");

    // Simulate a short draped sleeve sewn to the bodice; the sleeve relations stay present
    // and the stitches pull the sleeve toward the armhole.
    let mut config = small_config();
    config.steps = 10;
    config.spacing_mm = 55.0;
    config.avatar = false;
    let result = simulate(&pattern, &config).unwrap();
    assert_eq!(result.sewing.len(), pattern.sewing.len());
    assert!(result.summary.stitch_constraint_count > 0);
    let seam_ok: Vec<_> = result
        .sewing
        .iter()
        .filter(|r| r.id.contains("sleeve"))
        .collect();
    assert_eq!(seam_ok.len(), 3);
    for relation in &seam_ok {
        assert!(
            relation.stitch_constraints > 0,
            "relation {:?} has no stitch constraints",
            relation.id
        );
        assert!(relation.length_a_mm > 0.0 && relation.length_b_mm > 0.0);
    }

    let mut unsewn = pattern.clone();
    let removed = unsew_block(&mut unsewn, "sleeve").unwrap();
    assert_eq!(removed.len(), 3);
    assert!(unsewn
        .sewing
        .iter()
        .all(|r| r.a.piece != "sleeve" && r.b.piece != "sleeve"));
    assert!(unsew_block(&mut unsewn, "missing").is_err());
}

#[test]
fn rig_and_clips_export_to_gltf_and_glb_with_skin_and_animations() {
    let pattern = muslin_core::create_pattern(TemplateKind::Tshirt, None);
    let mut config = small_config();
    config.avatar = true;
    config.steps = 12;
    config.spacing_mm = 65.0;
    config.rig_animation = true;
    let result = simulate(&pattern, &config).unwrap();
    let rig = result.rig.as_ref().expect("rig generated");
    assert_eq!(rig.joints.len(), 13);
    assert_eq!(rig.vertex_joints.len(), result.positions_m.len());
    assert_eq!(rig.clips.len(), 2);
    assert_eq!(rig.clips[0].name, "walk");
    assert_eq!(rig.clips[1].name, "turn");
    assert!(rig.source_frame_count >= 2);
    for clip in &rig.clips {
        assert!(clip.times_s.len() >= 2);
        for track in &clip.tracks {
            assert_eq!(track.rotations.len(), clip.times_s.len());
        }
    }
    let generated = generate_rig(&result);
    assert_eq!(generated.joints.len(), 13);
    let gltf: serde_json::Value =
        serde_json::from_str(&export_gltf_string(&result, &GltfOptions::default()).unwrap())
            .unwrap();
    assert_eq!(gltf["skins"][0]["joints"].as_array().unwrap().len(), 13);
    assert!(gltf["meshes"][0]["primitives"][0]["attributes"]
        .get("JOINTS_0")
        .is_some());
    assert!(gltf["meshes"][0]["primitives"][0]["attributes"]
        .get("WEIGHTS_0")
        .is_some());
    let names: Vec<&str> = gltf["animations"]
        .as_array()
        .unwrap()
        .iter()
        .map(|a| a["name"].as_str().unwrap())
        .collect();
    assert!(names.contains(&"cloth_baked"));
    assert!(names.contains(&"walk"));
    assert!(names.contains(&"turn"));
    let walk = gltf["animations"]
        .as_array()
        .unwrap()
        .iter()
        .find(|a| a["name"] == "walk")
        .unwrap();
    assert!(walk["channels"]
        .as_array()
        .unwrap()
        .iter()
        .any(|c| c["target"]["path"] == "rotation"));
    let glb = export_glb_bytes(&result, &GltfOptions::default()).unwrap();
    assert_eq!(&glb[0..4], b"glTF");
    assert!(glb.len() > 1000);
    // Result JSON round-trip preserves the rig.
    let json = serde_json::to_string(&result).unwrap();
    let loaded: muslin_core::SimulationResult = serde_json::from_str(&json).unwrap();
    assert_eq!(loaded.rig, result.rig);
    loaded.validate().unwrap();
}
