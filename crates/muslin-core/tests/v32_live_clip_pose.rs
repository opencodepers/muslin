use muslin_core::sim::SimConfig;
use muslin_core::templates::{create_pattern, TemplateKind};
use muslin_core::{
    create_clip, generate_rig, pose_rig_clip, set_clip_easing, set_clip_key, simulate, ClipEasing,
    RigData,
};
use std::time::Instant;

fn rigged_result() -> muslin_core::SimulationResult {
    let pattern = create_pattern(TemplateKind::Tshirt, None);
    let config = SimConfig {
        steps: 20,
        spacing_mm: 40.0,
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
fn pose_clip_samples_keys_clamps_time_and_skins_the_cloth() {
    let result = rigged_result();
    let rig = result.rig.clone().unwrap_or_else(|| generate_rig(&result));
    let base = &result.positions_m;
    assert_eq!(rig.vertex_joints.len(), base.len());
    assert!(base.len() > 100, "default t-shirt size has real cloth");

    // An identity pose leaves every vertex exactly at its source position.
    let mut identity_rig = rig.clone();
    identity_rig.clips.clear();
    create_clip(&mut identity_rig, "rest", &[0.0, 1.0]).unwrap();
    let rest = pose_rig_clip(&identity_rig, base, "rest", 0.5).unwrap();
    assert_eq!(rest.vertices_m.len(), base.len());
    assert_eq!(rest.moved_vertices, 0);
    assert!(rest.max_displacement_m < 1e-12);
    assert_eq!(rest.joint_world_positions_m.len(), rig.joints.len());

    // A spine half-turn at 1 s and identity at 0 s: halfway is slerped to 45 degrees.
    let mut rig = rig.clone();
    create_clip(&mut rig, "bend", &[0.0, 1.0]).unwrap();
    let spine = rig.joints.iter().position(|j| j.name == "spine").unwrap();
    let head = rig.joints.iter().position(|j| j.name == "head").unwrap();
    set_clip_key(&mut rig, "bend", "spine", 0.0, [0.0, 0.0, 0.0, 1.0], None).unwrap();
    let half_turn = [0.0, 0.0, 1.0, 0.0];
    set_clip_key(&mut rig, "bend", "spine", 1.0, half_turn, None).unwrap();
    let start = pose_rig_clip(&rig, base, "bend", -5.0).unwrap();
    assert_eq!(
        start.sampled_time_s, 0.0,
        "time is clamped to the first key"
    );
    let mid = pose_rig_clip(&rig, base, "bend", 0.5).unwrap();
    assert_eq!(mid.sampled_time_s, 0.5);
    assert_eq!(mid.duration_s, 1.0);
    let mid_q = mid.joint_world_rotations[spine];
    // 90 degrees about Z: qz = sin(45 deg) = 0.70710678, qw = cos(45 deg).
    assert!(
        (mid_q[2] - std::f64::consts::FRAC_1_SQRT_2).abs() < 1e-9,
        "{mid_q:?}"
    );
    assert!(
        (mid_q[3] - std::f64::consts::FRAC_1_SQRT_2).abs() < 1e-9,
        "{mid_q:?}"
    );
    // Per-segment easing changes the live sample the same way the baked export does.
    let mut eased = rig.clone();
    set_clip_easing(&mut eased, "bend", 0.0, ClipEasing::EaseIn).unwrap();
    let eased_mid = pose_rig_clip(&eased, base, "bend", 0.5).unwrap();
    let eased_q = eased_mid.joint_world_rotations[spine];
    assert!(
        (eased_q[2] - 22.5_f64.to_radians().sin()).abs() < 1e-9,
        "ease_in mid qz {} should match 45 deg total rotation",
        eased_q[2]
    );
    let mut stepped = rig.clone();
    set_clip_easing(&mut stepped, "bend", 0.0, ClipEasing::Step).unwrap();
    let stepped_mid = pose_rig_clip(&stepped, base, "bend", 0.5).unwrap();
    let stepped_q = stepped_mid.joint_world_rotations[spine];
    assert!(
        stepped_q[2].abs() < 1e-9 && (stepped_q[3] - 1.0).abs() < 1e-9,
        "step holds the first key at mid segment: {stepped_q:?}"
    );
    let end = pose_rig_clip(&rig, base, "bend", 99.0).unwrap();
    assert_eq!(end.sampled_time_s, 1.0, "time is clamped to the last key");
    // Children follow the hierarchy: the head moves further than the spine (which is the pivot).
    let head_rest = rig.joints[head].rest_position_m;
    let head_mid = mid.joint_world_positions_m[head];
    let head_move = ((head_mid[0] - head_rest[0]).powi(2)
        + (head_mid[1] - head_rest[1]).powi(2)
        + (head_mid[2] - head_rest[2]).powi(2))
    .sqrt();
    assert!(
        head_move > 0.01,
        "head follows spine rotation: {head_move} m"
    );
    assert!(mid.moved_vertices > 0, "skinned cloth vertices move");
    assert!(
        mid.max_displacement_m > 0.001,
        "max move {}",
        mid.max_displacement_m
    );
    assert!(end.moved_vertices > 0);

    // Translation keys move the subtree: lift the root by 0.10 m.
    let mut lift_rig = rig.clone();
    create_clip(&mut lift_rig, "lift", &[0.0, 1.0]).unwrap();
    let root = lift_rig
        .joints
        .iter()
        .position(|j| j.name == "root")
        .unwrap();
    let root_base = lift_rig.joints[root].local_translation_m;
    set_clip_key(
        &mut lift_rig,
        "lift",
        "root",
        0.0,
        [0.0, 0.0, 0.0, 1.0],
        Some(root_base),
    )
    .unwrap();
    set_clip_key(
        &mut lift_rig,
        "lift",
        "root",
        1.0,
        [0.0, 0.0, 0.0, 1.0],
        Some([root_base[0], root_base[1] + 0.10, root_base[2]]),
    )
    .unwrap();
    let lifted = pose_rig_clip(&lift_rig, base, "lift", 0.5).unwrap();
    assert!(
        (lifted.joint_world_positions_m[root][1] - (root_base[1] + 0.05)).abs() < 1e-9,
        "root lifts by half of the translation key"
    );
    assert!(lifted.moved_vertices > 0);

    // Unknown clips and non-finite times are clean errors.
    assert!(pose_rig_clip(&rig, base, "missing", 0.0).is_err());
    assert!(pose_rig_clip(&rig, base, "bend", f64::NAN).is_err());
}

#[test]
fn live_clip_pose_cost_at_default_tshirt_size() {
    let result = rigged_result();
    let rig: RigData = result.rig.clone().unwrap();
    let base = &result.positions_m;
    let clip = "walk";
    let duration = rig
        .clips
        .iter()
        .find(|c| c.name == clip)
        .map(|c| *c.times_s.last().unwrap_or(&0.5))
        .unwrap();
    // Warm up, then time 50 poses across the clip.
    let _ = pose_rig_clip(&rig, base, clip, 0.0).unwrap();
    let samples = 50usize;
    let mut min_ms = f64::INFINITY;
    let mut max_ms = 0.0_f64;
    let mut sum_ms = 0.0_f64;
    let mut last = None;
    let wall = Instant::now();
    for index in 0..samples {
        let t = duration * (index as f64 / samples as f64);
        let started = Instant::now();
        let pose = pose_rig_clip(&rig, base, clip, t).unwrap();
        let ms = started.elapsed().as_secs_f64() * 1000.0;
        min_ms = min_ms.min(ms);
        max_ms = max_ms.max(ms);
        sum_ms += ms;
        last = Some(pose);
    }
    let _wall = wall.elapsed().as_secs_f64() * 1000.0;
    let pose = last.unwrap();
    assert_eq!(pose.vertices_m.len(), base.len());
    println!(
        "live clip pose cost: {} vertices, {} triangles, {} joints, {} clip keys; mean {:.4} ms, min {:.4} ms, max {:.4} ms per pose over {} samples; max displacement {:.4} m, moved vertices {}",
        base.len(),
        result.triangles.len(),
        rig.joints.len(),
        rig.clips.iter().find(|c| c.name == clip).map(|c| c.times_s.len()).unwrap_or(0),
        sum_ms / samples as f64,
        min_ms,
        max_ms,
        samples,
        pose.max_displacement_m,
        pose.moved_vertices
    );
    assert!(pose.moved_vertices > 0, "walk clip moves the default cloth");
}
