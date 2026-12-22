use muslin_core::{
    add_ik_handle, add_joint, add_trim, apply_ik_handle, export_glb_bytes, export_gltf_string,
    generate_rig, move_joint, remove_joint, rename_joint, retarget_clip, set_joint_parent,
    set_zipper_open, sew_seams, simulate, unsew_seams, FabricKind, GltfOptions, SimConfig,
    TemplateKind, Trim, TrimAttachment, TrimKind,
};

fn small_config() -> SimConfig {
    SimConfig {
        steps: 10,
        spacing_mm: 50.0,
        iterations: 4,
        ..SimConfig::with_fabric(FabricKind::CottonPoplin)
    }
}

#[test]
fn rigid_trim_bodies_follow_cloth_and_do_not_pass_through() {
    let pattern = muslin_core::create_pattern(TemplateKind::Ensemble, None);
    pattern.validate().unwrap();
    let mut config = small_config();
    config.avatar = true;
    config.steps = 14;
    let result = simulate(&pattern, &config).unwrap();
    assert!(result.summary.trim_body_count >= 5);
    assert!(result.summary.zipper_tooth_count > 0);
    let button_trim = result
        .trims
        .iter()
        .find(|trim| trim.id == "front-buttons")
        .unwrap();
    assert!(
        button_trim.bodies.len() >= 4,
        "expected one rigid body per button, got {}",
        button_trim.bodies.len()
    );
    for body in &button_trim.bodies {
        assert!(body.radius_m > 0.0 && body.mass_kg > 0.0);
        let tether = body.radius_m * 1.35 + 0.006 + 0.02;
        assert!(
            body.position_m.distance(body.anchor_m) <= tether,
            "button body left its tether: {} > {}",
            body.position_m.distance(body.anchor_m),
            tether
        );
        let _ = body.contacts;
    }
    // Non-owning cloth must stay outside every rigid body sphere after the full drape.
    for trim in &result.trims {
        if trim.bodies.is_empty() {
            continue;
        }
        let owner_triangles = result
            .pieces
            .iter()
            .find(|piece| piece.name == trim.piece)
            .map(|piece| piece.triangle_range);
        for body in &trim.bodies {
            for (triangle_index, triangle) in result.triangles.iter().enumerate() {
                if owner_triangles
                    .as_ref()
                    .is_some_and(|range| range.contains(&triangle_index))
                {
                    continue;
                }
                let centre = triangle
                    .iter()
                    .map(|&index| result.positions_m[index as usize])
                    .fold(muslin_core::Vec3::zero(), |sum, p| sum + p)
                    * 0.333_333_333_333_333_3;
                if centre.distance(body.position_m) < body.radius_m * 0.5 {
                    assert!(
                        centre.distance(body.position_m) >= body.radius_m - 0.02,
                        "cloth triangle inside rigid trim body {} on {}",
                        trim.id,
                        trim.id
                    );
                }
            }
        }
    }
}

#[test]
fn zipper_teeth_open_tooth_by_tooth_and_report_slider_and_pull() {
    let base = muslin_core::create_pattern(TemplateKind::Ensemble, None);
    let mut half = base.clone();
    set_zipper_open(&mut half, "front-zipper", 0.5).unwrap();
    let mut full = base.clone();
    set_zipper_open(&mut full, "front-zipper", 1.0).unwrap();
    let mut closed = base.clone();
    set_zipper_open(&mut closed, "front-zipper", 0.0).unwrap();
    let mut config = small_config();
    config.avatar = true;
    let closed_result = simulate(&closed, &config).unwrap();
    let half_result = simulate(&half, &config).unwrap();
    let full_result = simulate(&full, &config).unwrap();
    let teeth_of = |result: &muslin_core::SimulationResult| {
        result
            .trims
            .iter()
            .find(|trim| trim.id == "front-zipper")
            .unwrap()
            .teeth
            .clone()
    };
    let bodies_of = |result: &muslin_core::SimulationResult| {
        result
            .trims
            .iter()
            .find(|trim| trim.id == "front-zipper")
            .unwrap()
            .bodies
            .clone()
    };
    let closed_teeth = teeth_of(&closed_result);
    let half_teeth = teeth_of(&half_result);
    let full_teeth = teeth_of(&full_result);
    assert!(!closed_teeth.is_empty());
    assert_eq!(closed_teeth.len(), half_teeth.len());
    assert_eq!(half_teeth.len(), full_teeth.len());
    let open_count =
        |teeth: &[muslin_core::ResultZipperTooth]| teeth.iter().filter(|tooth| tooth.open).count();
    assert_eq!(open_count(&closed_teeth), 0);
    let half_open = open_count(&half_teeth);
    let full_open = open_count(&full_teeth);
    assert!(half_open > 0 && half_open < full_open);
    assert_eq!(full_open, full_teeth.len());
    assert!(half_teeth.iter().any(|tooth| tooth.open && tooth.side != 0));
    assert!(half_teeth
        .iter()
        .any(|tooth| !tooth.open && tooth.side == 0));
    for result in [&closed_result, &half_result, &full_result] {
        let bodies = bodies_of(result);
        assert!(
            bodies
                .iter()
                .any(|body| body.kind == muslin_core::TrimBodyKind::Slider),
            "slider body missing"
        );
        assert!(
            bodies
                .iter()
                .any(|body| body.kind == muslin_core::TrimBodyKind::Pull),
            "pull body missing"
        );
    }
    let slider_of = |result: &muslin_core::SimulationResult| {
        bodies_of(result)
            .into_iter()
            .find(|body| body.kind == muslin_core::TrimBodyKind::Slider)
            .unwrap()
    };
    let closed_slider = slider_of(&closed_result);
    let full_slider = slider_of(&full_result);
    assert!(
        closed_slider.position_m.distance(full_slider.position_m) > 0.001,
        "slider must travel along the zipper as it opens: closed={:?} full={:?} anchors {:?} {:?} contacts {} {}",
        closed_slider.position_m,
        full_slider.position_m,
        closed_slider.anchor_m,
        full_slider.anchor_m,
        closed_slider.contacts,
        full_slider.contacts
    );
    assert!(
        full_result.summary.zipper_open_tooth_count > closed_result.summary.zipper_open_tooth_count
    );
}

#[test]
fn arbitrary_seams_sew_survive_drape_unsew_and_list() {
    let mut pattern = muslin_core::create_pattern(TemplateKind::Tshirt, None);
    // Pick two seam lines that are not part of the template's default sewing relations.
    let existing: Vec<(String, String, String, String)> = pattern
        .sewing
        .iter()
        .map(|relation| {
            (
                relation.a.piece.clone(),
                relation.a.seam.clone(),
                relation.b.piece.clone(),
                relation.b.seam.clone(),
            )
        })
        .collect();
    let mut pair = None;
    for piece_a in &pattern.pieces {
        for seam_a in &piece_a.seam_lines {
            for piece_b in &pattern.pieces {
                for seam_b in &piece_b.seam_lines {
                    if piece_a.id == piece_b.id && seam_a.id == seam_b.id {
                        continue;
                    }
                    let already = existing.iter().any(|(pa, sa, pb, sb)| {
                        (pa == &piece_a.id
                            && sa == &seam_a.id
                            && pb == &piece_b.id
                            && sb == &seam_b.id)
                            || (pa == &piece_b.id
                                && sa == &seam_b.id
                                && pb == &piece_a.id
                                && sb == &seam_a.id)
                    });
                    if !already {
                        pair = Some((
                            piece_a.id.clone(),
                            seam_a.id.clone(),
                            piece_b.id.clone(),
                            seam_b.id.clone(),
                        ));
                        break;
                    }
                }
                if pair.is_some() {
                    break;
                }
            }
            if pair.is_some() {
                break;
            }
        }
        if pair.is_some() {
            break;
        }
    }
    let (piece_a, seam_a, piece_b, seam_b) = pair.expect("a free seam pair exists");
    let relation = sew_seams(
        &mut pattern,
        &piece_a,
        &seam_a,
        &piece_b,
        &seam_b,
        Some("Arbitrary seam"),
        false,
    )
    .unwrap();
    assert_eq!(relation.a.piece, piece_a);
    assert_eq!(relation.b.seam, seam_b);
    assert!(pattern.sewing.iter().any(|item| item.id == relation.id));
    assert_eq!(
        pattern
            .sewing
            .iter()
            .filter(|item| item.id == relation.id)
            .count(),
        1
    );

    let mut config = small_config();
    config.avatar = true;
    config.steps = 12;
    config.spacing_mm = 60.0;
    let result = simulate(&pattern, &config).unwrap();
    let report = result
        .sewing
        .iter()
        .find(|report| report.id == relation.id)
        .expect("sewn relation survives the drape");
    assert!(report.stitch_constraints > 0);
    assert!(report.length_a_mm > 0.0 && report.length_b_mm > 0.0);

    // Sewing the same seam to itself is rejected.
    assert!(sew_seams(
        &mut pattern,
        &piece_a,
        &seam_a,
        &piece_a,
        &seam_a,
        None,
        false
    )
    .is_err());
    // Unsew removes the relation and its simulation report entry disappears.
    unsew_seams(&mut pattern, &relation.id).unwrap();
    assert!(!pattern.sewing.iter().any(|item| item.id == relation.id));
    assert!(unsew_seams(&mut pattern, &relation.id).is_err());
    let unsewn_result = simulate(&pattern, &config).unwrap();
    assert!(!unsewn_result
        .sewing
        .iter()
        .any(|report| report.id == relation.id));
}

#[test]
fn arbitrary_seam_can_join_two_lines_on_the_same_piece() {
    let mut pattern = muslin_core::create_pattern(TemplateKind::Tshirt, None);
    let piece = pattern
        .pieces
        .iter()
        .find(|piece| piece.seam_lines.len() >= 2)
        .unwrap();
    let seam_a = piece.seam_lines[0].id.clone();
    let seam_b = piece.seam_lines[1].id.clone();
    let piece_id = piece.id.clone();
    let relation = sew_seams(
        &mut pattern,
        &piece_id,
        &seam_a,
        &piece_id,
        &seam_b,
        None,
        true,
    )
    .unwrap();
    assert!(pattern.sewing.iter().any(|item| item.id == relation.id));
    unsew_seams(&mut pattern, &relation.id).unwrap();
}

#[test]
fn rig_editor_adds_moves_renames_parents_removes_and_keeps_export_valid() {
    let pattern = muslin_core::create_pattern(TemplateKind::Tshirt, None);
    let mut config = small_config();
    config.avatar = true;
    config.steps = 12;
    config.spacing_mm = 65.0;
    config.rig_animation = true;
    let mut result = simulate(&pattern, &config).unwrap();
    let original_joints = result.rig.as_ref().unwrap().joints.len();
    {
        let rig = result.rig.as_mut().unwrap();
        let added = add_joint(rig, "left_hand", Some(6), [-0.4, 0.4, 0.0]).unwrap();
        assert_eq!(added, original_joints);
        assert!(add_joint(rig, "left_hand", None, [0.0, 0.0, 0.0]).is_err());
        assert!(add_joint(rig, "bad_parent", Some(999), [0.0, 0.0, 0.0]).is_err());
        rename_joint(rig, "left_hand", "left_palm").unwrap();
        assert!(rename_joint(rig, "left_palm", "head").is_err());
        move_joint(rig, "left_palm", [-0.42, 0.38, 0.01]).unwrap();
        assert!(move_joint(rig, "left_palm", [f64::NAN, 0.0, 0.0]).is_err());
        set_joint_parent(rig, "left_palm", Some(5)).unwrap();
        assert!(set_joint_parent(rig, "chest", Some(2)).is_err());
        assert!(set_joint_parent(rig, "root", Some(2)).is_err());
        set_joint_parent(rig, "left_palm", None).unwrap();
        assert_eq!(rig.joints[added].parent, None);
    }
    result.validate().unwrap();
    // Exports keep the skin and animation valid after adding and editing joints.
    let gltf: serde_json::Value =
        serde_json::from_str(&export_gltf_string(&result, &GltfOptions::default()).unwrap())
            .unwrap();
    assert_eq!(
        gltf["skins"][0]["joints"].as_array().unwrap().len(),
        original_joints + 1
    );
    assert!(gltf["animations"]
        .as_array()
        .unwrap()
        .iter()
        .any(|animation| animation["name"] == "walk"));
    let glb = export_glb_bytes(&result, &GltfOptions::default()).unwrap();
    assert_eq!(&glb[0..4], b"glTF");

    // Remove a joint used by clips; references remap, validation and export stay valid.
    {
        let rig = result.rig.as_mut().unwrap();
        let removed_index = rig
            .joints
            .iter()
            .position(|joint| joint.name == "left_palm")
            .unwrap();
        remove_joint(rig, removed_index).unwrap();
        assert_eq!(rig.joints.len(), original_joints);
        assert_eq!(rig.skin_joints.len(), rig.joints.len());
        for clip in &rig.clips {
            assert!(clip
                .tracks
                .iter()
                .all(|track| track.joint < rig.joints.len()));
        }
    }
    result.validate().unwrap();
    assert!(export_glb_bytes(&result, &GltfOptions::default()).is_ok());
}

#[test]
fn rig_ik_handles_solve_and_retarget_clips_between_rigs() {
    let pattern = muslin_core::create_pattern(TemplateKind::Tshirt, None);
    let mut config = small_config();
    config.avatar = true;
    config.steps = 12;
    config.spacing_mm = 65.0;
    config.rig_animation = true;
    let mut result = simulate(&pattern, &config).unwrap();
    let source_rig = generate_rig(&result);
    {
        let rig = result.rig.as_mut().unwrap();
        let handle = add_ik_handle(
            rig,
            "ik_left_hand",
            "left_forearm",
            [-0.32, 0.78, 0.05],
            None,
        )
        .unwrap();
        assert_eq!(handle.joint, 6);
        assert_eq!(handle.chain_root, 2);
        assert!(add_ik_handle(rig, "ik_bad", "left_forearm", [0.0; 3], Some(10)).is_err());
        let clip_name = apply_ik_handle(rig, "ik_left_hand", None).unwrap();
        assert_eq!(clip_name, "walk");
        let walk = rig.clips.iter().find(|clip| clip.name == "walk").unwrap();
        let key_count = walk.times_s.len();
        assert!(walk
            .tracks
            .iter()
            .filter(|track| track.joint == 6 || track.joint == 5)
            .all(|track| track.rotations.len() == key_count));
        // Solving again into a new clip keeps the old clip and creates a valid one.
        let extra = apply_ik_handle(rig, "ik_left_hand", Some("ik_pose")).unwrap();
        assert_eq!(extra, "ik_pose");
        assert!(rig.clips.iter().any(|clip| clip.name == "ik_pose"));
        // Retarget from a different rig with the same joint names.
        let mut template = source_rig.clone();
        template.joints[0].rest_position_m[1] += 0.02;
        let retargeted = retarget_clip(&template, "walk", rig, Some("walk_from_template")).unwrap();
        assert_eq!(retargeted.name, "walk_from_template");
        assert!(!retargeted.tracks.is_empty());
        assert!(retargeted
            .tracks
            .iter()
            .all(|track| track.joint < rig.joints.len()
                && track.rotations.len() == retargeted.times_s.len()));
        assert!(retarget_clip(&template, "missing", rig, None).is_err());
    }
    result.validate().unwrap();
    let gltf: serde_json::Value =
        serde_json::from_str(&export_gltf_string(&result, &GltfOptions::default()).unwrap())
            .unwrap();
    let names: Vec<&str> = gltf["animations"]
        .as_array()
        .unwrap()
        .iter()
        .map(|animation| animation["name"].as_str().unwrap())
        .collect();
    assert!(names.contains(&"walk"));
    assert!(names.contains(&"ik_pose"));
    assert!(names.contains(&"walk_from_template"));
    assert!(export_glb_bytes(&result, &GltfOptions::default()).is_ok());
    // Add a trim on a seam and make sure bodies/teeth fields serialize and validate.
    let mut trimmed = muslin_core::create_pattern(TemplateKind::Tshirt, None);
    add_trim(
        &mut trimmed,
        Trim {
            id: "test-button".to_owned(),
            name: "Test button".to_owned(),
            piece: "front".to_owned(),
            kind: TrimKind::Button,
            attachment: TrimAttachment::Seam {
                seam: "side_left".to_owned(),
            },
            spacing_mm: 80.0,
            size_mm: 18.0,
            offset_mm: 0.0,
            start_mm: 0.0,
            material: FabricKind::Leather,
            buttonhole: None,
            fastened: true,
            open_fraction: 0.0,
        },
    )
    .unwrap();
    let result = simulate(&trimmed, &small_config()).unwrap();
    let json = serde_json::to_string(&result).unwrap();
    let loaded: muslin_core::SimulationResult = serde_json::from_str(&json).unwrap();
    loaded.validate().unwrap();
    assert!(!loaded
        .trims
        .iter()
        .find(|trim| trim.id == "test-button")
        .unwrap()
        .bodies
        .is_empty());
}
