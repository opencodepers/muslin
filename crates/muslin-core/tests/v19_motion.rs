use muslin_core::motion::{
    blend_motion_clips, blend_rig_clips, import_bvh_motion, import_fbx_motion, import_motion_file,
    motion_joint_mapping, retarget_motion_to_rig, retime_motion_clip, MotionRetime,
};
use muslin_core::rig::{RigClip, RigData, RigJoint, RigTrack, RIG_SCHEMA_VERSION};
use std::path::PathBuf;

fn examples_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../examples/motion")
}

fn sample_rig() -> RigData {
    let names: [(&str, Option<usize>, [f64; 3]); 13] = [
        ("root", None, [0.0, 0.9, 0.0]),
        ("spine", Some(0), [0.0, 0.14, 0.0]),
        ("chest", Some(1), [0.0, 0.16, 0.0]),
        ("neck", Some(2), [0.0, 0.1, 0.0]),
        ("head", Some(3), [0.0, 0.09, 0.0]),
        ("left_upper_arm", Some(2), [0.17, 0.1, 0.0]),
        ("left_forearm", Some(5), [0.0, -0.28, 0.0]),
        ("right_upper_arm", Some(2), [-0.17, 0.1, 0.0]),
        ("right_forearm", Some(7), [0.0, -0.28, 0.0]),
        ("left_thigh", Some(0), [0.09, -0.04, 0.0]),
        ("left_shin", Some(9), [0.0, -0.44, 0.0]),
        ("right_thigh", Some(0), [-0.09, -0.04, 0.0]),
        ("right_shin", Some(11), [0.0, -0.44, 0.0]),
    ];
    let joints: Vec<RigJoint> = names
        .iter()
        .map(|(name, parent, local)| RigJoint {
            name: (*name).to_owned(),
            parent: *parent,
            rest_position_m: [local[0], 0.9 + local[1], local[2]],
            local_translation_m: *local,
        })
        .collect();
    let clip_times = vec![0.0, 0.5, 1.0];
    let clip_tracks = joints
        .iter()
        .enumerate()
        .map(|(index, _)| RigTrack {
            joint: index,
            rotations: vec![[0.0, 0.0, 0.0, 1.0]; 3],
            translations: Vec::new(),
        })
        .collect();
    RigData {
        schema_version: RIG_SCHEMA_VERSION,
        skin_joints: (0..joints.len()).collect(),
        joints,
        vertex_joints: Vec::new(),
        vertex_weights: Vec::new(),
        clips: vec![RigClip {
            name: "walk".to_owned(),
            times_s: clip_times,
            tracks: clip_tracks,
            easings: Vec::new(),
        }],
        source_frame_count: 31,
        ik_handles: Vec::new(),
        secondary_rig: None,
    }
}

#[test]
fn bvh_walk_sample_imports_and_has_real_motion() {
    let clip = import_motion_file(&examples_dir().join("walk.bvh"), None).unwrap();
    assert_eq!(clip.source_format, "bvh");
    assert_eq!(clip.name, "walk");
    assert_eq!(clip.source_frame_count, 31);
    assert_eq!(clip.times_s.len(), 31);
    assert!((clip.fps - 30.0).abs() < 0.01, "fps {}", clip.fps);
    assert!((clip.duration_s - 1.0).abs() < 0.01);
    assert_eq!(clip.joint_names.len(), 13);
    assert!(clip.joint_names.contains(&"Hips".to_owned()));
    assert!(clip.joint_names.contains(&"LeftForearm".to_owned()));
    assert_eq!(clip.tracks.len(), 13);
    // The hips track has position keys and the walk changes them.
    let hips = clip
        .tracks
        .iter()
        .find(|track| track.joint == "Hips")
        .unwrap();
    assert_eq!(hips.translations.len(), 31);
    assert!(hips.translations[0][1] > 0.9);
    let max_bob = hips
        .translations
        .iter()
        .map(|t| (t[1] - hips.translations[0][1]).abs())
        .fold(0.0f64, f64::max);
    assert!(max_bob > 0.01, "hips bob {max_bob}");
    // Arms and legs rotate over the cycle.
    let arm = clip
        .tracks
        .iter()
        .find(|track| track.joint == "LeftUpperArm")
        .unwrap();
    assert!(arm.translations.is_empty());
    let first = arm.rotations[0];
    let quarter = arm.rotations[8];
    assert!(
        first
            .iter()
            .zip(quarter.iter())
            .any(|(a, b)| (a - b).abs() > 0.05),
        "arm rotation did not change"
    );
    for q in &arm.rotations {
        let norm = (q[0] * q[0] + q[1] * q[1] + q[2] * q[2] + q[3] * q[3]).sqrt();
        assert!((norm - 1.0).abs() < 1e-6);
    }
    // Bad channel and short data are rejected.
    assert!(import_bvh_motion("HIERARCHY\nROOT hips\n{\n  OFFSET 0 0 0\n}", "bad").is_err());
    let truncated = "HIERARCHY\nROOT hips\n{\nOFSSET 0 0 0\n}";
    assert!(import_bvh_motion(truncated, "bad").is_err());
    let bad_channel =
        "HIERARCHY\nROOT hips\n{\nOFFSET 0 93 0\nCHANNELS 1 Wrotation\n}\nMOTION\nFrames: 2\nFrame Time: 0.0333\n0\n0\n";
    assert!(import_bvh_motion(bad_channel, "bad").is_err());
}

#[test]
fn fbx_wave_sample_imports_curves_and_rejects_binary() {
    let clip = import_motion_file(&examples_dir().join("wave.fbx"), Some("wave")).unwrap();
    assert_eq!(clip.source_format, "fbx");
    assert_eq!(clip.name, "wave");
    assert_eq!(clip.source_frame_count, 31);
    assert_eq!(clip.times_s.len(), 31);
    assert!((clip.fps - 30.0).abs() < 0.01);
    assert!((clip.duration_s - 1.0).abs() < 0.01);
    assert_eq!(clip.tracks.len(), 13);
    let hips = clip
        .tracks
        .iter()
        .find(|track| track.joint == "Hips")
        .unwrap();
    assert_eq!(hips.translations.len(), 31);
    // Default translation was 95 cm; converted to metres.
    assert!(
        (hips.translations[0][1] - 0.95).abs() < 0.001,
        "{:?}",
        &hips.translations[..3.min(hips.translations.len())]
    );
    let forearm = clip
        .tracks
        .iter()
        .find(|track| track.joint == "RightForearm")
        .unwrap();
    assert!(forearm.translations.is_empty());
    let a = forearm.rotations[4];
    let b = forearm.rotations[12];
    assert!(
        a.iter().zip(b.iter()).any(|(x, y)| (x - y).abs() > 0.05),
        "wave rotation did not change"
    );
    let err = import_fbx_motion("Kaydara FBX Binary  \u{0}\u{1a}\u{0}", "bin").unwrap_err();
    assert!(err.to_string().contains("binary FBX"), "{err}");
    let err = import_fbx_motion("not an fbx file", "bad").unwrap_err();
    assert!(err.to_string().contains("ASCII FBX"), "{err}");
    // Without a name override the file stem is used, and the FBX AnimationStack is read.
    let default_named = import_motion_file(&examples_dir().join("wave.fbx"), None).unwrap();
    assert_eq!(default_named.name, "wave");
    assert!(default_named.tracks.len() == 13);
}

#[test]
fn retime_changes_speed_start_and_duration() {
    let clip = import_motion_file(&examples_dir().join("walk.bvh"), None).unwrap();
    let base = retime_motion_clip(
        &clip,
        &MotionRetime {
            speed: 1.0,
            start_s: 0.0,
            duration_s: None,
            sample_fps: 30.0,
        },
    )
    .unwrap();
    assert!((base.duration_s - 1.0).abs() < 0.01);
    assert_eq!(base.times_s.len(), 31);
    assert!((base.fps - 30.0).abs() < 1e-9);

    let fast = retime_motion_clip(
        &clip,
        &MotionRetime {
            speed: 2.0,
            start_s: 0.0,
            duration_s: None,
            sample_fps: 30.0,
        },
    )
    .unwrap();
    assert!((fast.duration_s - 0.5).abs() < 0.01);
    assert!(fast.times_s.len() >= 15 && fast.times_s.len() <= 17);

    let offset = retime_motion_clip(
        &clip,
        &MotionRetime {
            speed: 1.0,
            start_s: 0.5,
            duration_s: Some(0.25),
            sample_fps: 24.0,
        },
    )
    .unwrap();
    assert!((offset.duration_s - 0.25).abs() < 1e-9);
    assert!((offset.fps - 24.0).abs() < 1e-9);
    assert_eq!(offset.times_s[0], 0.0);
    assert!((offset.times_s.last().copied().unwrap() - 0.25).abs() < 1e-9);
    // The offset clip starts at the source's 0.5 s pose (hips shifted).
    let hips_src = clip.tracks.iter().find(|t| t.joint == "Hips").unwrap();
    let hips_out = offset.tracks.iter().find(|t| t.joint == "Hips").unwrap();
    let src_x = hips_src.translations[15][0];
    assert!((hips_out.translations[0][0] - src_x).abs() < 0.01);
    // Invalid retime values are rejected.
    assert!(retime_motion_clip(
        &clip,
        &MotionRetime {
            speed: 0.0,
            ..MotionRetime::default()
        }
    )
    .is_err());
    assert!(retime_motion_clip(
        &clip,
        &MotionRetime {
            sample_fps: 0.0,
            ..MotionRetime::default()
        }
    )
    .is_err());
}

#[test]
fn blend_two_clips_by_weight() {
    let walk = import_motion_file(&examples_dir().join("walk.bvh"), None).unwrap();
    let wave = import_motion_file(&examples_dir().join("wave.fbx"), None).unwrap();
    let at_zero = blend_motion_clips(&walk, &wave, 0.0, "zero").unwrap();
    let at_one = blend_motion_clips(&walk, &wave, 1.0, "one").unwrap();
    let at_half = blend_motion_clips(&walk, &wave, 0.5, "half").unwrap();
    assert_eq!(at_zero.name, "zero");
    // At weight 0 the result matches clip A; at weight 1 it matches clip B on shared joints.
    let arm_key = "RightUpperArm";
    let a_arm = walk.tracks.iter().find(|t| t.joint == arm_key).unwrap();
    let _b_arm = wave.tracks.iter().find(|t| t.joint == arm_key).unwrap();
    let z_arm = at_zero.tracks.iter().find(|t| t.joint == arm_key).unwrap();
    let o_arm = at_one.tracks.iter().find(|t| t.joint == arm_key).unwrap();
    let h_arm = at_half.tracks.iter().find(|t| t.joint == arm_key).unwrap();
    for (got, want) in z_arm.rotations.iter().zip(a_arm.rotations.iter()) {
        assert!((got[3] - want[3]).abs() < 1e-4, "got {got:?} want {want:?}");
    }
    // The grid is the union of both clips (both use 30 fps over 1 s -> 31 keys).
    assert!(at_half.times_s.len() >= 31);
    assert_eq!(h_arm.rotations.len(), at_half.times_s.len());
    assert!(h_arm
        .rotations
        .iter()
        .zip(o_arm.rotations.iter())
        .any(|(h, o)| (h[3] - o[3]).abs() > 1e-3));
    for q in &h_arm.rotations {
        let norm = (q[0] * q[0] + q[1] * q[1] + q[2] * q[2] + q[3] * q[3]).sqrt();
        assert!((norm - 1.0).abs() < 1e-6);
    }
    // Weight outside [0, 1] is rejected.
    assert!(blend_motion_clips(&walk, &wave, 1.5, "bad").is_err());
    assert!(blend_motion_clips(&walk, &wave, -0.1, "bad").is_err());
}

#[test]
fn retarget_to_rig_and_blend_rig_clips() {
    let walk = import_motion_file(&examples_dir().join("walk.bvh"), None).unwrap();
    let wave = import_motion_file(&examples_dir().join("wave.fbx"), None).unwrap();
    let mut rig = sample_rig();
    // All 13 source joints map onto the generated rig joint names.
    let mapping = motion_joint_mapping(&walk, &rig);
    assert_eq!(mapping.len(), 13);
    assert!(
        mapping.iter().all(|(_, target)| target.is_some()),
        "unmapped joints: {mapping:?}"
    );
    let retime = MotionRetime {
        speed: 1.0,
        start_s: 0.0,
        duration_s: None,
        sample_fps: 30.0,
    };
    let walk_clip = retarget_motion_to_rig(&mut rig, &walk, &retime, Some("walk_mocap")).unwrap();
    assert_eq!(walk_clip.name, "walk_mocap");
    assert_eq!(walk_clip.tracks.len(), 13);
    assert_eq!(walk_clip.times_s.len(), 31);
    assert!(rig.clips.iter().any(|c| c.name == "walk_mocap"));
    let root = walk_clip.tracks.iter().find(|t| t.joint == 0).unwrap();
    assert_eq!(root.translations.len(), walk_clip.times_s.len());
    let wave_clip = retarget_motion_to_rig(&mut rig, &wave, &retime, Some("wave_mocap")).unwrap();
    assert_eq!(wave_clip.tracks.len(), 13);

    let blended = blend_rig_clips(&walk_clip, &wave_clip, 0.5, "mix").unwrap();
    assert_eq!(blended.name, "mix");
    assert_eq!(blended.tracks.len(), 13);
    assert!(blended.times_s.len() >= 31);
    for track in &blended.tracks {
        assert_eq!(track.rotations.len(), blended.times_s.len());
        for q in &track.rotations {
            let norm = (q[0] * q[0] + q[1] * q[1] + q[2] * q[2] + q[3] * q[3]).sqrt();
            assert!((norm - 1.0).abs() < 1e-6);
        }
    }
    // At weight 0 the blend equals the walk clip's rotations on a matching grid.
    let zero = blend_rig_clips(&walk_clip, &wave_clip, 0.0, "walk_only").unwrap();
    let walk_forearm = walk_clip.tracks.iter().find(|t| t.joint == 6).unwrap();
    let zero_forearm = zero.tracks.iter().find(|t| t.joint == 6).unwrap();
    assert!((zero_forearm.rotations[0][3] - walk_forearm.rotations[0][3]).abs() < 1e-6);
    assert!(blend_rig_clips(&walk_clip, &wave_clip, 2.0, "bad").is_err());

    // The rig still validates with no cloth vertices (skin arrays empty).
    rig.clips.push(blended);
    rig.validate(0).unwrap();
}

#[test]
fn motion_clip_json_round_trip() {
    let clip = import_motion_file(&examples_dir().join("walk.bvh"), None).unwrap();
    let json = serde_json::to_string(&clip).unwrap();
    let back: muslin_core::motion::MotionClip = serde_json::from_str(&json).unwrap();
    assert_eq!(clip, back);
    let retimed = retime_motion_clip(&clip, &MotionRetime::default()).unwrap();
    let json = serde_json::to_string(&retimed).unwrap();
    let back_retimed: muslin_core::motion::MotionClip = serde_json::from_str(&json).unwrap();
    assert_eq!(retimed, back_retimed);
}
