use muslin_core::gltf::{export_gltf_string, GltfOptions};
use muslin_core::sim::{simulate, SimConfig, SimulationResult};
use muslin_core::templates::{create_pattern, TemplateKind};
use muslin_core::{
    add_ik_handle, apply_ik_handle_report, bake_clip_for_export, create_clip, delete_clip_key,
    generate_rig, retarget_clip, second_rig, set_clip_easing, set_clip_key, solve_ik_handle_report,
    update_ik_handle, ClipEasing, RigData,
};

fn rigged_result() -> SimulationResult {
    let pattern = create_pattern(TemplateKind::Tshirt, None);
    let config = SimConfig {
        steps: 6,
        spacing_mm: 80.0,
        iterations: 2,
        rig_animation: true,
        avatar: true,
        ..SimConfig::default()
    };
    let result = simulate(&pattern, &config).expect("simulate");
    assert!(result.rig.is_some(), "rig animation run creates a rig");
    result
}

#[test]
fn ik_handle_create_update_solve_and_remove_measure_before_and_after() {
    let result = rigged_result();
    let mut rig = result.rig.clone().unwrap_or_else(|| generate_rig(&result));
    let forearm = rig
        .joints
        .iter()
        .position(|j| j.name == "left_forearm")
        .expect("left_forearm joint");
    let rest = rig.joints[forearm].rest_position_m;
    let target = [rest[0] + 0.05, rest[1] + 0.06, rest[2] + 0.02];
    let handle = add_ik_handle(&mut rig, "ik_arm", "left_forearm", target, None).unwrap();
    assert_eq!(handle.joint, forearm);
    assert_eq!(rig.joints[handle.chain_root].name, "chest");
    assert_eq!(rig.ik_handles.len(), 1);
    // Update target and iterations through the shared core function.
    let moved = update_ik_handle(
        &mut rig,
        "ik_arm",
        Some([rest[0] + 0.02, rest[1] + 0.08, rest[2]]),
        Some(32),
    )
    .unwrap();
    assert_eq!(moved.iterations, 32);
    assert!((moved.target_position_m[1] - (rest[1] + 0.08)).abs() < 1e-12);
    // Solve + measure before/after.
    let (solved, report) = solve_ik_handle_report(&rig, "ik_arm").unwrap();
    assert_eq!(
        report.chain_joints, 3,
        "chain chest -> left_upper_arm -> left_forearm"
    );
    assert_eq!(report.iterations, 32);
    let expected_before = ((moved.target_position_m[0] - rest[0]).powi(2)
        + (moved.target_position_m[1] - rest[1]).powi(2)
        + (moved.target_position_m[2] - rest[2]).powi(2))
    .sqrt();
    assert!((report.before_error_m - expected_before).abs() < 1e-9);
    assert!(
        report.after_error_m < report.before_error_m * 0.25,
        "after {} should be much smaller than before {}",
        report.after_error_m,
        report.before_error_m
    );
    assert!(
        report.after_error_m < 0.01,
        "solved error {} m",
        report.after_error_m
    );
    let upper = rig.joints[forearm].parent.unwrap();
    assert!(
        solved
            .iter()
            .any(|(j, q)| *j == upper && (q[2].abs() > 1e-4 || q[0].abs() > 1e-4)),
        "upper arm gets a solved rotation, solved={solved:?}"
    );
    // Apply into a clip and return the same measured report.
    let (name, applied) = apply_ik_handle_report(&mut rig, "ik_arm", Some("arm_ik")).unwrap();
    assert_eq!(name, "arm_ik");
    assert!((applied.after_error_m - report.after_error_m).abs() < 1e-12);
    let clip = rig.clips.iter().find(|c| c.name == "arm_ik").unwrap();
    assert!(clip.tracks.iter().any(|t| t.joint == forearm));
    assert!(rig.validate(result.positions_m.len()).is_ok());
    // Remove the handle.
    let removed = muslin_core::remove_ik_handle(&mut rig, "ik_arm").unwrap();
    assert_eq!(removed.id, "ik_arm");
    assert!(rig.ik_handles.is_empty());
    assert!(update_ik_handle(&mut rig, "ik_arm", Some(target), None).is_err());
}

#[test]
fn clip_translation_easing_delete_retarget_roundtrip_and_gltf_export() {
    let result = rigged_result();
    let mut rig = result.rig.clone().unwrap();
    let spine = rig.joints.iter().position(|j| j.name == "spine").unwrap();
    let local = rig.joints[spine].local_translation_m;
    create_clip(&mut rig, "authored", &[0.0, 0.25, 0.5]).unwrap();
    // Keys with rotation and explicit translation.
    set_clip_key(
        &mut rig,
        "authored",
        "spine",
        0.0,
        [0.0, 0.0, 0.0, 1.0],
        Some(local),
    )
    .unwrap();
    set_clip_key(
        &mut rig,
        "authored",
        "spine",
        0.25,
        [0.0, 0.0, 0.3826834323650898, 0.9238795325112867],
        Some([local[0], local[1] + 0.02, local[2]]),
    )
    .unwrap();
    set_clip_key(
        &mut rig,
        "authored",
        "spine",
        0.5,
        [0.0, 0.0, 0.0, 1.0],
        Some([local[0], local[1] + 0.04, local[2]]),
    )
    .unwrap();
    // Easing on the first segment, step on the second.
    assert_eq!(
        set_clip_easing(&mut rig, "authored", 0.0, ClipEasing::EaseInOut).unwrap(),
        0
    );
    assert_eq!(
        set_clip_easing(&mut rig, "authored", 0.25, ClipEasing::Step).unwrap(),
        1
    );
    assert!(set_clip_easing(&mut rig, "authored", 0.9, ClipEasing::Linear).is_err());
    // Delete the middle key: times, rotations, translations and easings all stay aligned.
    assert_eq!(delete_clip_key(&mut rig, "authored", 0.25).unwrap(), 1);
    let clip = rig
        .clips
        .iter()
        .find(|c| c.name == "authored")
        .unwrap()
        .clone();
    assert_eq!(clip.times_s, vec![0.0, 0.5]);
    assert_eq!(
        clip.easings,
        vec![ClipEasing::EaseInOut, ClipEasing::Linear]
    );
    let track = clip.tracks.iter().find(|t| t.joint == spine).unwrap();
    assert_eq!(track.rotations.len(), 2);
    assert_eq!(track.translations.len(), 2);
    assert!((track.translations[1][1] - (local[1] + 0.04)).abs() < 1e-12);
    assert!(
        delete_clip_key(&mut rig, "authored", 0.0).is_err(),
        "two keys must remain"
    );
    // Eased bake expands the eased segment for glTF linear samplers.
    let baked = bake_clip_for_export(&clip);
    assert!(
        baked.times_s.len() > 2,
        "eased segment expands to {} keys",
        baked.times_s.len()
    );
    assert!(baked.times_s.windows(2).all(|p| p[1] > p[0]));
    assert!(baked.easings.is_empty());
    let baked_track = baked.tracks.iter().find(|t| t.joint == spine).unwrap();
    assert_eq!(baked_track.rotations.len(), baked.times_s.len());
    assert_eq!(baked_track.translations.len(), baked.times_s.len());
    // Rig JSON round-trip keeps keys, translations, easings, and old JSON without easings loads.
    let json = serde_json::to_string(&rig).unwrap();
    let loaded: RigData = serde_json::from_str(&json).unwrap();
    let loaded_clip = loaded.clips.iter().find(|c| c.name == "authored").unwrap();
    assert_eq!(
        loaded_clip.easings,
        vec![ClipEasing::EaseInOut, ClipEasing::Linear]
    );
    let mut old_value: serde_json::Value = serde_json::from_str(&json).unwrap();
    for clip in old_value["clips"].as_array_mut().unwrap() {
        clip.as_object_mut().unwrap().remove("easings");
    }
    let old: RigData = serde_json::from_value(old_value).unwrap();
    assert!(old.clips.iter().all(|c| c.easings.is_empty()));
    // Retarget the clip onto a second, shorter rig and keep it in the secondary form.
    let mut second = second_rig(&rig);
    assert!(second
        .joints
        .iter()
        .all(|j| j.parent.is_some() || j.name == "root"));
    let source_height = rig
        .joints
        .iter()
        .map(|j| j.rest_position_m[1])
        .fold(f64::NEG_INFINITY, f64::max)
        - rig
            .joints
            .iter()
            .map(|j| j.rest_position_m[1])
            .fold(f64::INFINITY, f64::min);
    let second_height = second
        .joints
        .iter()
        .map(|j| j.rest_position_m[1])
        .fold(f64::NEG_INFINITY, f64::max)
        - second
            .joints
            .iter()
            .map(|j| j.rest_position_m[1])
            .fold(f64::INFINITY, f64::min);
    assert!((second_height / source_height - 0.92).abs() < 0.01);
    second.clips.clear();
    let retargeted = retarget_clip(&rig, "authored", &mut second, Some("authored_short")).unwrap();
    assert_eq!(retargeted.name, "authored_short");
    assert_eq!(retargeted.times_s, vec![0.0, 0.5]);
    assert_eq!(
        retargeted.easings,
        vec![ClipEasing::EaseInOut, ClipEasing::Linear]
    );
    assert_eq!(retargeted.tracks.len(), 1);
    rig.secondary_rig = Some(Box::new(second));
    assert!(rig.validate(result.positions_m.len()).is_ok());
    let mut result2 = result.clone();
    result2.rig = Some(rig.clone());
    let text = export_gltf_string(&result2, &GltfOptions::default()).unwrap();
    let doc: serde_json::Value = serde_json::from_str(&text).unwrap();
    let nodes = doc["nodes"].as_array().unwrap();
    assert!(
        nodes.iter().any(|n| n["name"] == "secondary_joint_spine"),
        "secondary skeleton nodes exported"
    );
    let animations = doc["animations"].as_array().unwrap();
    let authored = animations.iter().find(|a| a["name"] == "authored").unwrap();
    let sampler = &authored["samplers"][0];
    let accessors = doc["accessors"].as_array().unwrap();
    let input_count = accessors[sampler["input"].as_u64().unwrap() as usize]["count"]
        .as_u64()
        .unwrap();
    let output_count = accessors[sampler["output"].as_u64().unwrap() as usize]["count"]
        .as_u64()
        .unwrap();
    assert!(
        input_count > 2,
        "eased sampler has {input_count} input keys"
    );
    assert_eq!(input_count, output_count);
    assert!(
        animations.iter().any(|a| a["name"] == "authored_short"),
        "retargeted clip exported"
    );
    // Secondary JSON round-trip keeps the secondary rig and its clip.
    let json2 = serde_json::to_string(&rig).unwrap();
    let loaded2: RigData = serde_json::from_str(&json2).unwrap();
    let sec = loaded2.secondary_rig.expect("secondary rig survives JSON");
    assert_eq!(sec.clips.len(), 1);
    assert_eq!(sec.clips[0].name, "authored_short");
    assert_eq!(
        sec.clips[0].easings,
        vec![ClipEasing::EaseInOut, ClipEasing::Linear]
    );
}
