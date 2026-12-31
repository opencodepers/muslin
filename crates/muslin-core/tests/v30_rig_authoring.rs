use muslin_core::gltf::{export_gltf_string, GltfOptions};
use muslin_core::sim::{simulate, SimConfig};
use muslin_core::templates::{create_pattern, TemplateKind};
use muslin_core::{
    add_joint, create_clip, delete_clip, generate_rig, set_bind_pose_joint, set_clip_key,
    set_joint_parent,
};

fn rigged_result() -> muslin_core::sim::SimulationResult {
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
fn rig_joint_bind_pose_and_clip_authoring_change_core_state() {
    let result = rigged_result();
    let mut rig = result.rig.clone().unwrap_or_else(|| generate_rig(&result));
    let base = rig.joints[1].rest_position_m;
    assert_eq!(rig.joints.len(), 13);
    set_bind_pose_joint(&mut rig, "spine", [base[0] + 0.03, base[1], base[2]]).unwrap();
    assert!((rig.joints[1].rest_position_m[0] - (base[0] + 0.03)).abs() < 1e-12);
    // Child local translation is recomputed from the bind pose.
    let child = rig.joints[2].local_translation_m;
    let expected = rig.joints[2].rest_position_m[0] - rig.joints[1].rest_position_m[0];
    assert!((child[0] - expected).abs() < 1e-12);
    let added = add_joint(&mut rig, "prop_joint", None, [0.1, 0.6, 0.1]).unwrap();
    assert_eq!(added, 13);
    assert_eq!(rig.joints.len(), 14);
    set_joint_parent(&mut rig, "prop_joint", Some(2)).unwrap();
    assert_eq!(rig.joints[13].parent, Some(2));
    let index = create_clip(&mut rig, "authored", &[0.0, 0.5]).unwrap();
    assert_eq!(rig.clips[index].name, "authored");
    // Insert a key out of order; times stay sorted and tracks stay aligned with the time list.
    set_clip_key(
        &mut rig,
        "authored",
        "spine",
        0.25,
        [0.0, 0.0, 0.3826834323650898, 0.9238795325112867],
        None,
    )
    .unwrap();
    set_clip_key(
        &mut rig,
        "authored",
        "spine",
        0.1,
        [0.0, 0.0, 0.0, 2.0],
        None,
    )
    .unwrap();
    let clip = rig.clips.iter().find(|c| c.name == "authored").unwrap();
    assert_eq!(clip.times_s, vec![0.0, 0.1, 0.25, 0.5]);
    let track = clip.tracks.iter().find(|t| t.joint == 1).unwrap();
    assert_eq!(track.rotations.len(), 4);
    let norm = track.rotations[1].iter().map(|v| v * v).sum::<f64>().sqrt();
    assert!((norm - 1.0).abs() < 1e-12, "quaternion is normalized");
    assert!((track.rotations[2][2] - 0.3826834323650898).abs() < 1e-12);
    assert!(set_clip_key(&mut rig, "authored", "spine", 0.3, [0.0; 4], None).is_err());
    delete_clip(&mut rig, "authored").unwrap();
    assert!(!rig.clips.iter().any(|c| c.name == "authored"));
}

#[test]
fn gltf_export_carries_rig_skin_bind_pose_and_every_authored_clip() {
    let mut result = rigged_result();
    let mut rig = result.rig.clone().unwrap();
    let mut head_pos = rig.joints[4].rest_position_m;
    head_pos[1] += 0.02;
    set_bind_pose_joint(&mut rig, "head", head_pos).unwrap();
    create_clip(&mut rig, "authored", &[0.0, 0.5]).unwrap();
    set_clip_key(
        &mut rig,
        "authored",
        "left_upper_arm",
        0.25,
        [0.0, 0.0, 0.25881904510252074, 0.9659258262890683],
        None,
    )
    .unwrap();
    result.rig = Some(rig);
    let text = export_gltf_string(&result, &GltfOptions::default()).unwrap();
    let doc: serde_json::Value = serde_json::from_str(&text).unwrap();
    assert_eq!(doc["asset"]["version"], "2.0");
    let skins = doc["skins"].as_array().unwrap();
    assert_eq!(skins.len(), 1);
    assert_eq!(skins[0]["joints"].as_array().unwrap().len(), 13);
    assert!(skins[0]["inverseBindMatrices"].is_number());
    let animations = doc["animations"].as_array().unwrap();
    let names: Vec<&str> = animations
        .iter()
        .filter_map(|a| a["name"].as_str())
        .collect();
    assert!(names.contains(&"walk"));
    assert!(names.contains(&"turn"));
    assert!(names.contains(&"authored"));
    let authored = animations.iter().find(|a| a["name"] == "authored").unwrap();
    // The authored clip has one joint track, so one channel.
    assert_eq!(authored["channels"].as_array().unwrap().len(), 1);
    // Bind pose node translation is the edited head rest position (Y raised by 0.02 m).
    let nodes = doc["nodes"].as_array().unwrap();
    let head = nodes.iter().find(|n| n["name"] == "joint_head").unwrap();
    let head_y = head["translation"][1].as_f64().unwrap();
    let rest = &result.rig.as_ref().unwrap().joints[4];
    assert!((head_y - rest.local_translation_m[1]).abs() < 1e-6);
}
