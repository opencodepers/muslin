//! Shared IK target drag mapping used by the desktop 3D IK target drag and the browser IK pad.
//!
//! The desktop 3D view calls `muslin_core::drag_ik_target` and `drag_ik_target_step`; the
//! browser pad (web/src/app.js `clampTarget` / `endPad`) uses the same constants and the same
//! formula. These tests pin the numbers the browser formula gives for fixed pointer deltas.

use muslin_core::sim::{simulate, SimConfig, SimulationResult};
use muslin_core::templates::{create_pattern, TemplateKind};
use muslin_core::{
    add_ik_handle, drag_ik_target, drag_ik_target_step, solve_ik_handle_report, update_ik_handle,
    IK_DEFAULT_ITERATIONS, IK_TARGET_DRAG_M_PER_PX, IK_TARGET_X_MAX_M, IK_TARGET_X_MIN_M,
    IK_TARGET_Y_MAX_M, IK_TARGET_Y_MIN_M,
};

/// The check-web.mjs v2.9.0 item 1 fixture: T-shirt template, avatar, rig animation, 20 steps,
/// with the browser app defaults substeps 1, iterations 4, spacing 45 mm, flatten 0.5 mm
/// and cotton poplin fabric.
fn rigged_result() -> SimulationResult {
    let pattern = create_pattern(TemplateKind::Tshirt, None);
    let config = SimConfig {
        steps: 20,
        substeps: 1,
        iterations: 4,
        spacing_mm: 45.0,
        flatten_tolerance_mm: 0.5,
        avatar: true,
        self_collision: false,
        rig_animation: true,
        ..SimConfig::default()
    };
    let result = simulate(&pattern, &config).expect("simulate");
    assert!(result.rig.is_some(), "rig animation run creates a rig");
    result
}

#[test]
fn drag_mapping_matches_the_browser_pad_constants_and_clamps() {
    // The browser IK pad (web/src/app.js): 0.001 m per pixel, right is +X, up is +Y, Z kept,
    // X clamped to [-0.6, 0.6] m, Y clamped to [0, 1.8] m, dragged X and Y rounded to 4 decimals.
    assert_eq!(IK_TARGET_DRAG_M_PER_PX, 0.001);
    assert_eq!((IK_TARGET_X_MIN_M, IK_TARGET_X_MAX_M), (-0.6, 0.6));
    assert_eq!((IK_TARGET_Y_MIN_M, IK_TARGET_Y_MAX_M), (0.0, 1.8));
    assert_eq!(IK_DEFAULT_ITERATIONS, 16);

    // Left 30 px and up 20 px: +0.030 m in X and +0.020 m in Y (the check-web.mjs pad drag).
    let moved = drag_ik_target([0.3, 1.0, 0.12], 30.0, -20.0);
    assert_eq!(moved, [0.33, 1.02, 0.12]);

    // Upper clamp: X stops at 0.6 m, Y stops at 1.8 m; Z does not change.
    let upper = drag_ik_target([0.59, 1.79, 0.05], 30.0, -20.0);
    assert_eq!(upper, [0.6, 1.8, 0.05]);

    // Lower clamp: X stops at -0.6 m, Y stops at 0 m.
    let lower = drag_ik_target([-0.59, 0.01, 0.0], -30.0, 20.0);
    assert_eq!(lower, [-0.6, 0.0, 0.0]);

    // Rounding to 4 decimals matches Math.round(v * 10000) / 10000 on non-half values.
    let rounded = drag_ik_target([0.123_456, 0.234_567, 0.5], 0.0, 0.0);
    assert_eq!(rounded, [0.1235, 0.2346, 0.5]);

    // A big drag changes only X and Y; Z is always the pointer-down Z.
    let far = drag_ik_target([0.0, 0.9, -0.4], 5_000.0, -5_000.0);
    assert_eq!(far, [0.6, 1.8, -0.4]);
    let far_back = drag_ik_target([0.0, 0.9, 0.7], -5_000.0, 5_000.0);
    assert_eq!(far_back, [-0.6, 0.0, 0.7]);
}

#[test]
fn drag_step_equals_browser_update_ik_plus_solve_ik_on_the_default_tshirt_rig() {
    let result = rigged_result();
    let mut rig = result.rig.clone().expect("rig");
    assert_eq!(rig.joints.len(), 13);
    let forearm = rig
        .joints
        .iter()
        .position(|j| j.name == "left_forearm")
        .expect("left_forearm joint");
    let rest = rig.joints[forearm].rest_position_m;
    // Same rest joint as the measured browser fixture (web/scripts/measure-ik-v30.mjs, left
    // forearm joint 6 of the 20-step T-shirt rig), to 1e-12 m.
    assert!(
        (rest[0] - (-0.224_836_699_858_488_15)).abs() < 1e-12,
        "{rest:?}"
    );
    assert!((rest[1] - 1.277_441_219_512_208).abs() < 1e-12, "{rest:?}");
    assert!(
        (rest[2] - 0.006_690_344_432_918_66).abs() < 1e-12,
        "{rest:?}"
    );
    // The browser check (web/scripts/check-web.mjs v2.9.0 item 1) adds the handle on joint 6
    // (left_forearm) with target = rest + (0.05, 0.06, 0.02) typed into 4-decimal fields, and
    // the default 16 iterations.
    let r4 = |value: f64| (value * 10_000.0).round() / 10_000.0;
    let start_target = [r4(rest[0] + 0.05), r4(rest[1] + 0.06), r4(rest[2] + 0.02)];
    assert_eq!(start_target, [-0.1748, 1.3374, 0.0267]);
    let handle = add_ik_handle(&mut rig, "ik_arm", "left_forearm", start_target, None).unwrap();
    assert_eq!(handle.joint, 6);
    assert_eq!(rig.joints[handle.chain_root].name, "chest");
    assert_eq!(handle.iterations, IK_DEFAULT_ITERATIONS);

    // The browser pad drag in check-web.mjs is 30 px right and 20 px up from the start target.
    let mut desktop_rig = rig.clone();
    let (drag_report, stored_target) =
        drag_ik_target_step(&mut desktop_rig, "ik_arm", start_target, 30.0, -20.0).unwrap();
    assert_eq!(
        drag_report.handle_id, "ik_arm",
        "the handle id survives the drag"
    );
    assert_eq!(drag_report.joint, "left_forearm");
    assert_eq!(drag_report.chain_root, "chest");
    assert_eq!(drag_report.chain_joints, 3);
    assert_eq!(drag_report.iterations, 16);
    // Same target the browser pad stored after the same 30 px / -20 px drag (measured).
    let expected_target = [-0.1448, 1.3574, 0.0267];
    assert_eq!(stored_target, expected_target);
    assert_eq!(
        desktop_rig.ik_handles[0].target_position_m, expected_target,
        "the drag stores the clamped, rounded target on the handle"
    );

    // The browser path: update_ik with that target, then solve_ik. Same core calls, same report.
    let mut browser_rig = rig.clone();
    update_ik_handle(&mut browser_rig, "ik_arm", Some(expected_target), None).unwrap();
    let (_solved, browser_report) = solve_ik_handle_report(&browser_rig, "ik_arm").unwrap();
    assert_eq!(
        drag_report, browser_report,
        "desktop drag step and browser update_ik + solve_ik produce the same measured report"
    );
    assert_eq!(
        desktop_rig.ik_handles, browser_rig.ik_handles,
        "both paths leave the same handle state"
    );

    // The browser report for this exact fixture and drag (web/scripts/measure-ik-v30.mjs):
    // before 0.11488980031859154 m, after 1.6965243692947324e-7 m. The desktop drag step
    // gives the same two numbers: the before error agrees to 5e-16 m (last f64 bit of the
    // native and wasm square roots) and the solved after error to 4.2e-12 m (3 mrad of
    // accumulated CCD rounding at 1e-7 m), well inside 1e-10 m.
    assert!(
        (drag_report.before_error_m - 0.114_889_800_318_591_54).abs() < 1e-12,
        "before error {} differs from the measured browser report",
        drag_report.before_error_m
    );
    assert!(
        (drag_report.after_error_m - 1.696_524_369_294_732_4e-7).abs() < 1e-10,
        "after error {} differs from the measured browser report",
        drag_report.after_error_m
    );
    assert!(drag_report.after_error_m < 0.01, "{drag_report:?}");
}

/// Measurement, not a boundary check: run with
/// `cargo test --release -p muslin-core --test v33_ik_target_drag -- --ignored --nocapture`.
#[test]
#[ignore = "measurement: run with --release --ignored --nocapture and record the printed lines"]
fn measure_ik_solve_cost_default_tshirt_rig() {
    let result = rigged_result();
    let mut rig = result.rig.clone().expect("rig");
    let forearm = rig
        .joints
        .iter()
        .position(|j| j.name == "left_forearm")
        .expect("left_forearm joint");
    let rest = rig.joints[forearm].rest_position_m;
    let start_target = [rest[0] + 0.05, rest[1] + 0.06, rest[2] + 0.02];
    add_ik_handle(&mut rig, "ik_arm", "left_forearm", start_target, None).unwrap();
    let vertices = rig.vertex_joints.len();
    let joints = rig.joints.len();
    let runs = 200;

    // Warm up.
    for _ in 0..10 {
        drag_ik_target_step(&mut rig, "ik_arm", start_target, 30.0, -20.0).unwrap();
    }
    let mut solve_ms = Vec::with_capacity(runs);
    for _ in 0..runs {
        update_ik_handle(&mut rig, "ik_arm", Some(start_target), None).unwrap();
        let t0 = std::time::Instant::now();
        let (_solved, report) = solve_ik_handle_report(&rig, "ik_arm").unwrap();
        solve_ms.push(t0.elapsed().as_secs_f64() * 1000.0);
        std::hint::black_box(report);
    }
    let mut step_ms = Vec::with_capacity(runs);
    for i in 0..runs {
        let dx = (i % 31) as f64 - 15.0;
        let t0 = std::time::Instant::now();
        let (report, target) =
            drag_ik_target_step(&mut rig, "ik_arm", start_target, dx, dx * 0.5).unwrap();
        step_ms.push(t0.elapsed().as_secs_f64() * 1000.0);
        std::hint::black_box((report, target));
    }
    let median = |mut v: Vec<f64>| {
        v.sort_by(f64::total_cmp);
        v[v.len() / 2]
    };
    let min_max = |mut v: Vec<f64>| {
        v.sort_by(f64::total_cmp);
        (v[0], v[v.len() - 1])
    };
    let solve_med = median(solve_ms.clone());
    let (solve_min, solve_max) = min_max(solve_ms);
    let step_med = median(step_ms.clone());
    let (step_min, step_max) = min_max(step_ms);
    println!(
        "IK_COST rig=tshirt(steps=20,avatar,rig_animation,spacing=45mm) joints={joints} vertices={vertices} chain=3 iterations=16 runs={runs}"
    );
    println!(
        "IK_COST solve_ik_handle_report_ms median={solve_med:.4} min={solve_min:.4} max={solve_max:.4}"
    );
    println!(
        "IK_COST drag_ik_target_step_ms median={step_med:.4} min={step_min:.4} max={step_max:.4}"
    );
}
