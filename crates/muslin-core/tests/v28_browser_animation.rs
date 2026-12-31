//! Shared core pieces used by the browser animation/rig/body-motion feature.
//!
//! The solver animates collision primitives with `avatar::animate_body_primitives`; the browser
//! timeline meshes the visible mannequin with `mannequin_mesh_animated` at the same
//! `body_motion_phase`. Imported glTF clips are listed by `body::gltf_animation_names` and posed
//! with the same importer the desktop uses.

use muslin_core::body::gltf_animation_names;
use muslin_core::{
    body_motion_phase, import_avatar_gltf_bytes, mannequin_mesh_animated, mannequin_mesh_custom,
    BodyMotion, BodyPose, BodySize,
};

#[test]
fn animated_mannequin_mesh_matches_solver_phase_and_changes_pose() {
    let base = mannequin_mesh_custom(BodySize::Medium, BodyPose::APose, None, None);
    let still = mannequin_mesh_animated(
        BodySize::Medium,
        BodyPose::APose,
        None,
        None,
        BodyMotion::None,
        0.0,
    );
    assert_eq!(base.positions_m.len(), still.positions_m.len());
    assert_eq!(base.triangles, still.triangles);
    for (a, b) in base.positions_m.iter().zip(&still.positions_m) {
        assert!((*a - *b).length() < 1e-12);
    }
    // Phase 0 is the rest pose; a quarter cycle of Walk moves limb vertices observably.
    let start = mannequin_mesh_animated(
        BodySize::Medium,
        BodyPose::APose,
        None,
        None,
        BodyMotion::Walk,
        0.0,
    );
    let quarter = mannequin_mesh_animated(
        BodySize::Medium,
        BodyPose::APose,
        None,
        None,
        BodyMotion::Walk,
        std::f64::consts::FRAC_PI_2,
    );
    assert_eq!(start.positions_m.len(), base.positions_m.len());
    assert_eq!(quarter.triangles, base.triangles);
    let max_delta = quarter
        .positions_m
        .iter()
        .zip(&base.positions_m)
        .map(|(a, b)| (*a - *b).length())
        .fold(0.0_f64, f64::max);
    assert!(
        max_delta > 0.05,
        "walk quarter cycle should move limb vertices, max delta {max_delta}"
    );
    // The phase helper is the solver formula: step 1 is 0, last step is full cycles.
    assert!((body_motion_phase(1, 60, 1) - 0.0).abs() < 1e-12);
    assert!((body_motion_phase(1, 60, 60) - std::f64::consts::TAU).abs() < 1e-12);
    assert!((body_motion_phase(2, 60, 60) - 2.0 * std::f64::consts::TAU).abs() < 1e-12);
    assert!((body_motion_phase(1, 1, 1) - 0.0).abs() < 1e-12);
}

#[test]
fn gltf_animation_names_lists_demo_clip_and_poses_differ_over_time() {
    let bytes = include_bytes!("../../../examples/avatar-rigged.glb");
    assert_eq!(
        gltf_animation_names(bytes).unwrap(),
        vec!["sway".to_owned()]
    );
    let avatar = import_avatar_gltf_bytes(bytes, "avatar", 1.78, Some("sway"), None).unwrap();
    avatar.validate().unwrap();
    assert_eq!(avatar.animation_name(), Some("sway"));
    assert!((avatar.duration_s() - 2.0).abs() < 1e-9);
    let t0 = avatar.posed_vertices_at(0.0).unwrap();
    let t1 = avatar.posed_vertices_at(0.5).unwrap();
    assert_eq!(t0.len(), t1.len());
    let max_delta = t0
        .iter()
        .zip(&t1)
        .map(|(a, b)| (*a - *b).length())
        .fold(0.0_f64, f64::max);
    assert!(
        max_delta > 0.005,
        "sway clip should move vertices between 0.0 s and 0.5 s, max delta {max_delta}"
    );
    let missing = import_avatar_gltf_bytes(bytes, "avatar", 1.78, Some("missing"), None);
    assert!(missing.is_err());
}
