//! v3.0.0 item 2: the desktop skin weight paint pass and clip edit round trip on a committed
//! fixture rig (`examples/rig/v30_fixture.rig.json`, the default T-shirt pattern simulated
//! with rig animation enabled and written as core `RigData` JSON).
//!
//! These tests prove the core path the desktop Rig panel and the browser rig editor share:
//! both call `paint_skin_weights`, `create_clip`, `set_clip_key`, `set_clip_easing`,
//! `delete_clip_key` and read/write the same `RigData` JSON. The fixture is also checked
//! against a fresh simulation so a stale or hand-edited fixture fails the test.

use muslin_core::math::Vec3;
use muslin_core::templates::{create_pattern, TemplateKind};
use muslin_core::{
    create_clip, delete_clip_key, generate_rig, paint_skin_weights, reset_skin_weights,
    set_clip_easing, set_clip_key, simulate, ClipEasing, PaintReport, RigData, SimConfig,
};
use std::path::{Path, PathBuf};
use std::time::Instant;

/// The default T-shirt pattern, simulated with rig animation enabled. The fixture rig is
/// generated from exactly this configuration.
fn fixture_config() -> SimConfig {
    SimConfig {
        steps: 12,
        spacing_mm: 80.0,
        iterations: 3,
        rig_animation: true,
        avatar: true,
        ..SimConfig::default()
    }
}

fn fixture_path() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/rig/v30_fixture.rig.json")
}

/// Paint pass used by the measurement: five smooth brush dabs of radius 0.12 m and strength
/// 0.6 on `left_upper_arm`, centred on the cloth vertex nearest the joint rest position and
/// its four nearest neighbours.
fn paint_pass(rig: &mut RigData, positions: &[Vec3], joint: &str) -> Vec<PaintReport> {
    let joint_index = rig
        .joints
        .iter()
        .position(|candidate| candidate.name == joint)
        .expect("fixture has the left_upper_arm joint");
    let rest = rig.joints[joint_index].rest_position_m;
    let target = Vec3::new(rest[0], rest[1], rest[2]);
    let mut nearest: Vec<(usize, f64)> = positions
        .iter()
        .enumerate()
        .map(|(index, point)| (index, point.distance(target)))
        .collect();
    nearest.sort_by(|a, b| a.1.total_cmp(&b.1));
    let centres: Vec<[f64; 3]> = nearest
        .iter()
        .take(5)
        .map(|(index, _)| {
            let point = positions[*index];
            [point.x, point.y, point.z]
        })
        .collect();
    centres
        .iter()
        .map(|centre| {
            paint_skin_weights(rig, positions, joint, *centre, 0.12, 0.6, "smooth")
                .expect("paint dab")
        })
        .collect()
}

/// Clip authoring gesture used by the measurement: create `authored` with keys [0, 0.5] s,
/// key `left_upper_arm` at 0.0, 0.25 and 0.5 s, ease the 0.0 s and 0.25 s segments, then
/// delete the 0.5 s key.
fn clip_edit_pass(rig: &RigData) -> RigData {
    let mut edited = rig.clone();
    let joint = "left_upper_arm";
    create_clip(&mut edited, "authored", &[0.0, 0.5]).expect("create clip");
    let rotation_at = |angle: f64| {
        let half = angle * 0.5;
        [0.0, 0.0, half.sin(), half.cos()]
    };
    set_clip_key(&mut edited, "authored", joint, 0.0, rotation_at(0.0), None).expect("key 0.0");
    set_clip_key(&mut edited, "authored", joint, 0.5, rotation_at(0.5), None).expect("key 0.5");
    set_clip_key(
        &mut edited,
        "authored",
        joint,
        0.25,
        rotation_at(0.25),
        None,
    )
    .expect("key 0.25");
    set_clip_easing(&mut edited, "authored", 0.0, ClipEasing::EaseIn).expect("easing 0.0");
    set_clip_easing(&mut edited, "authored", 0.25, ClipEasing::Step).expect("easing 0.25");
    delete_clip_key(&mut edited, "authored", 0.5).expect("delete key 0.5");
    edited
}

fn median_ms(mut samples: Vec<f64>) -> f64 {
    samples.sort_by(|a, b| a.total_cmp(b));
    samples[samples.len() / 2]
}

/// Compare a loaded fixture rig with a freshly simulated one. Structure (names, parents,
/// joint indices, clip names, key times) must match exactly; simulated joint positions and
/// rotations may differ in the last bits between operating systems (measured 1.6e-15 m on
/// macOS CI against the Linux-generated fixture, from the platform libm), so numbers are
/// compared with a 1e-9 tolerance and weights with 1e-6 (f32).
fn assert_rig_equivalent(loaded: &RigData, fresh: &RigData) {
    assert_eq!(
        loaded.schema_version, fresh.schema_version,
        "schema version"
    );
    assert_eq!(loaded.joints.len(), fresh.joints.len(), "joint count");
    for (index, (a, b)) in loaded.joints.iter().zip(fresh.joints.iter()).enumerate() {
        assert_eq!(a.name, b.name, "joint {index} name");
        assert_eq!(a.parent, b.parent, "joint {index} parent");
        for axis in 0..3 {
            assert!(
                (a.rest_position_m[axis] - b.rest_position_m[axis]).abs() <= 1e-9,
                "joint {index} rest_position_m[{axis}] differs by more than 1e-9 m: {} vs {}",
                a.rest_position_m[axis],
                b.rest_position_m[axis]
            );
            assert!(
                (a.local_translation_m[axis] - b.local_translation_m[axis]).abs() <= 1e-9,
                "joint {index} local_translation_m[{axis}] differs by more than 1e-9 m"
            );
        }
    }
    assert_eq!(loaded.skin_joints, fresh.skin_joints, "skin joint order");
    assert_eq!(
        loaded.vertex_joints, fresh.vertex_joints,
        "per-vertex joint indices"
    );
    assert_eq!(
        loaded.vertex_weights.len(),
        fresh.vertex_weights.len(),
        "per-vertex weight count"
    );
    for (index, (a, b)) in loaded
        .vertex_weights
        .iter()
        .zip(fresh.vertex_weights.iter())
        .enumerate()
    {
        for slot in 0..4 {
            assert!(
                (a[slot] - b[slot]).abs() <= 1e-6,
                "vertex {index} weight[{slot}] differs by more than 1e-6: {} vs {}",
                a[slot],
                b[slot]
            );
        }
    }
    assert_eq!(loaded.clips.len(), fresh.clips.len(), "clip count");
    for (clip_index, (a, b)) in loaded.clips.iter().zip(fresh.clips.iter()).enumerate() {
        assert_eq!(a.name, b.name, "clip {clip_index} name");
        assert_eq!(
            a.times_s.len(),
            b.times_s.len(),
            "clip {clip_index} key count"
        );
        for (key, (ta, tb)) in a.times_s.iter().zip(b.times_s.iter()).enumerate() {
            assert!(
                (ta - tb).abs() <= 1e-12,
                "clip {clip_index} time {key} differs from the fresh simulation"
            );
        }
        assert_eq!(a.easings, b.easings, "clip {clip_index} easings");
        assert_eq!(
            a.tracks.len(),
            b.tracks.len(),
            "clip {clip_index} track count"
        );
        for (track_index, (ta, tb)) in a.tracks.iter().zip(b.tracks.iter()).enumerate() {
            assert_eq!(ta.joint, tb.joint, "clip {clip_index} track joint");
            assert_eq!(
                ta.rotations.len(),
                tb.rotations.len(),
                "clip {clip_index} track {track_index} rotation count"
            );
            for (key, (ra, rb)) in ta.rotations.iter().zip(tb.rotations.iter()).enumerate() {
                for slot in 0..4 {
                    assert!(
                        (ra[slot] - rb[slot]).abs() <= 1e-9,
                        "clip {clip_index} track {track_index} key {key} rotation differs"
                    );
                }
            }
            assert_eq!(
                ta.translations.len(),
                tb.translations.len(),
                "clip {clip_index} track {track_index} translation count"
            );
            for (key, (va, vb)) in ta
                .translations
                .iter()
                .zip(tb.translations.iter())
                .enumerate()
            {
                for axis in 0..3 {
                    assert!(
                        (va[axis] - vb[axis]).abs() <= 1e-9,
                        "clip {clip_index} track {track_index} key {key} translation differs"
                    );
                }
            }
        }
    }
    assert_eq!(
        loaded.ik_handles.len(),
        fresh.ik_handles.len(),
        "IK handle count"
    );
    assert_eq!(
        loaded.source_frame_count, fresh.source_frame_count,
        "source frame count"
    );
    assert_eq!(
        loaded.secondary_rig.is_some(),
        fresh.secondary_rig.is_some(),
        "secondary rig presence"
    );
}

#[test]
fn v30_fixture_rig_json_is_the_default_tshirt_drape() {
    let pattern = create_pattern(TemplateKind::Tshirt, None);
    let config = fixture_config();
    let result = simulate(&pattern, &config).expect("default T-shirt simulate");
    let rig = result.rig.clone().unwrap_or_else(|| generate_rig(&result));
    let text = serde_json::to_string_pretty(&rig).expect("serialize fixture rig");
    let path = fixture_path();
    if std::env::var("MUSLIN_WRITE_V30_FIXTURE").is_ok() {
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent).expect("fixture folder");
        }
        std::fs::write(&path, format!("{text}\n")).expect("write fixture rig");
        eprintln!(
            "wrote fixture {} ({} bytes, {} joints, {} clips, {} skinned vertices)",
            path.display(),
            text.len() + 1,
            rig.joints.len(),
            rig.clips.len(),
            rig.vertex_weights.len()
        );
    }
    let committed = std::fs::read_to_string(&path).expect("committed fixture rig");
    let loaded: RigData = serde_json::from_str(&committed).expect("fixture is RigData JSON");
    assert_rig_equivalent(&loaded, &rig);
    assert_eq!(loaded.joints.len(), 13);
    assert_eq!(loaded.clips.len(), 2);
    assert!(loaded.clips.iter().any(|clip| clip.name == "walk"));
    assert!(loaded.clips.iter().any(|clip| clip.name == "turn"));
    assert_eq!(loaded.vertex_weights.len(), result.positions_m.len());
    loaded
        .validate(result.positions_m.len())
        .expect("fixture rig validates against the drape");
}

#[test]
fn v30_paint_pass_and_clip_edit_round_trip_json() {
    let pattern = create_pattern(TemplateKind::Tshirt, None);
    let config = fixture_config();
    let result = simulate(&pattern, &config).expect("default T-shirt simulate");
    let positions = &result.positions_m;
    let fixture_text = std::fs::read_to_string(fixture_path()).expect("committed fixture rig");
    let fixture: RigData = serde_json::from_str(&fixture_text).expect("fixture is RigData JSON");
    fixture
        .validate(positions.len())
        .expect("fixture validates");

    // ---- paint pass + JSON round trip (deterministic result, then timing) ----
    let mut painted = fixture.clone();
    let reports = paint_pass(&mut painted, positions, "left_upper_arm");
    let total_affected: usize = reports.iter().map(|report| report.affected_vertices).sum();
    let max_delta = reports
        .iter()
        .map(|report| report.max_weight_delta)
        .fold(0.0_f32, f32::max);
    let sum_min = reports
        .iter()
        .map(|report| report.weight_sum_min)
        .fold(f32::INFINITY, f32::min);
    let sum_max = reports
        .iter()
        .map(|report| report.weight_sum_max)
        .fold(f32::NEG_INFINITY, f32::max);
    assert!(total_affected > 0, "the paint pass changed no vertices");
    assert!(max_delta > 0.0);
    assert!(
        (sum_min - 1.0).abs() <= 0.01 && (sum_max - 1.0).abs() <= 0.01,
        "weights stay normalized: {sum_min}..{sum_max}"
    );
    painted
        .validate(positions.len())
        .expect("painted rig valid");
    assert_ne!(painted.vertex_weights, fixture.vertex_weights);

    let painted_json = serde_json::to_string_pretty(&painted).expect("serialize painted rig");
    let reloaded: RigData = serde_json::from_str(&painted_json).expect("reparse painted rig");
    assert_eq!(reloaded.vertex_joints, painted.vertex_joints);
    assert_eq!(reloaded.vertex_weights, painted.vertex_weights);
    assert_eq!(reloaded.joints, painted.joints);
    assert_eq!(reloaded.clips, painted.clips);
    assert_eq!(reloaded, painted, "painted rig survives a JSON round trip");
    reloaded
        .validate(positions.len())
        .expect("reloaded painted rig validates");

    // Reset weights returns the generated skin and is reported as a reset.
    let mut reset_rig = painted.clone();
    let reset_report = reset_skin_weights(&mut reset_rig, positions).expect("reset weights");
    assert_eq!(reset_report.falloff, "reset");
    reset_rig
        .validate(positions.len())
        .expect("reset rig valid");

    // ---- clip edit pass + JSON round trip ----
    let edited = clip_edit_pass(&fixture);
    let clip = edited
        .clips
        .iter()
        .find(|clip| clip.name == "authored")
        .expect("authored clip exists");
    assert_eq!(clip.times_s, vec![0.0, 0.25]);
    let track = clip
        .tracks
        .iter()
        .find(|track| edited.joints[track.joint].name == "left_upper_arm")
        .expect("left_upper_arm track");
    assert_eq!(track.rotations.len(), 2);
    for rotation in &track.rotations {
        let norm = rotation.iter().map(|v| v * v).sum::<f64>().sqrt();
        assert!(
            (norm - 1.0).abs() < 1e-9,
            "normalized key quat, norm {norm}"
        );
    }
    assert_eq!(clip.easings.len(), clip.times_s.len());
    assert_eq!(clip.easings[0], ClipEasing::EaseIn);
    assert_eq!(clip.easings[1], ClipEasing::Step);
    edited.validate(positions.len()).expect("edited rig valid");
    let edited_json = serde_json::to_string_pretty(&edited).expect("serialize edited rig");
    let edited_reloaded: RigData = serde_json::from_str(&edited_json).expect("reparse edited rig");
    assert_eq!(
        edited_reloaded, edited,
        "clip edit survives a JSON round trip"
    );

    // ---- measured timings (release-independent debug build, this machine) ----
    const RUNS: usize = 25;
    let mut paint_samples = Vec::with_capacity(RUNS);
    let mut paint_round_trip_samples = Vec::with_capacity(RUNS);
    let mut clip_round_trip_samples = Vec::with_capacity(RUNS);
    for _ in 0..RUNS {
        let mut run_rig = fixture.clone();
        let started = Instant::now();
        let _ = paint_pass(&mut run_rig, positions, "left_upper_arm");
        paint_samples.push(started.elapsed().as_secs_f64() * 1000.0);

        let mut run_rig = fixture.clone();
        let started = Instant::now();
        let _ = paint_pass(&mut run_rig, positions, "left_upper_arm");
        let json = serde_json::to_string_pretty(&run_rig).expect("serialize");
        let back: RigData = serde_json::from_str(&json).expect("parse");
        assert_eq!(back, run_rig);
        paint_round_trip_samples.push(started.elapsed().as_secs_f64() * 1000.0);

        let started = Instant::now();
        let edited = clip_edit_pass(&fixture);
        let json = serde_json::to_string_pretty(&edited).expect("serialize");
        let back: RigData = serde_json::from_str(&json).expect("parse");
        assert_eq!(back, edited);
        clip_round_trip_samples.push(started.elapsed().as_secs_f64() * 1000.0);
    }
    let paint_ms = median_ms(paint_samples);
    let paint_round_trip_ms = median_ms(paint_round_trip_samples);
    let clip_round_trip_ms = median_ms(clip_round_trip_samples);
    println!(
        "V30_MEASURE paint_5_strokes_ms={paint_ms:.4} paint_plus_json_round_trip_ms={paint_round_trip_ms:.4} clip_edit_json_round_trip_ms={clip_round_trip_ms:.4} fixture_bytes={} painted_json_bytes={} affected_sum={} max_delta={:.4} weight_sum={:.4}..{:.4} vertices={}",
        fixture_text.len(),
        painted_json.len(),
        total_affected,
        max_delta,
        sum_min,
        sum_max,
        positions.len()
    );
}
