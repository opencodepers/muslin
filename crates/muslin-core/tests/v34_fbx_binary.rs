//! v3.1.0 item 4: binary FBX 7.4 read and write for the mesh, rig, skin weights and clips.
//!
//! The committed byte fixtures under `examples/fbx/` are built from hand-written
//! `MeshDocument` / `RigData` values (not from a simulation) so their bytes are identical on
//! every operating system. Regenerate them with
//! `MUSLIN_WRITE_FBX_FIXTURES=1 cargo test -p muslin-core --test v34_fbx_binary`.

use muslin_core::fbx_binary::{
    array_encoding_stats, export_fbx_binary_rig, import_fbx_auto, import_fbx_binary, is_fbx_binary,
    read_fbx_binary_file, write_fbx_binary_file, FBX_TICKS_PER_SECOND,
};
use muslin_core::rig::RIG_SCHEMA_VERSION;
use muslin_core::{
    add_joint, export_fbx_binary_with_options, export_fbx_string, import_fbx_string, simulate,
    templates::{create_pattern, TemplateKind},
    ClipEasing, MeshDocument, MeshMaterial, ObjOptions, RigClip, RigData, RigJoint, RigTrack,
    SimConfig,
};
use std::path::{Path, PathBuf};
use std::time::Instant;

fn fixtures_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/fbx")
}

fn write_enabled() -> bool {
    std::env::var("MUSLIN_WRITE_FBX_FIXTURES").is_ok()
}

fn maybe_write(name: &str, bytes: &[u8]) {
    if write_enabled() {
        let dir = fixtures_dir();
        std::fs::create_dir_all(&dir).expect("fixture dir");
        std::fs::write(dir.join(name), bytes).expect("write fixture");
        eprintln!("wrote fixture {name} ({} bytes)", bytes.len());
    }
}

fn committed(name: &str) -> Vec<u8> {
    std::fs::read(fixtures_dir().join(name))
        .unwrap_or_else(|err| panic!("cannot read committed fixture examples/fbx/{name}: {err}"))
}

fn quat_z(angle: f64) -> [f64; 4] {
    let h = angle * 0.5;
    [0.0, 0.0, h.sin(), h.cos()]
}

fn quat_y(angle: f64) -> [f64; 4] {
    let h = angle * 0.5;
    [0.0, h.sin(), 0.0, h.cos()]
}

fn quat_x(angle: f64) -> [f64; 4] {
    let h = angle * 0.5;
    [h.sin(), 0.0, 0.0, h.cos()]
}

fn quat_mul(a: [f64; 4], b: [f64; 4]) -> [f64; 4] {
    [
        a[3] * b[0] + a[0] * b[3] + a[1] * b[2] - a[2] * b[1],
        a[3] * b[1] - a[0] * b[2] + a[1] * b[3] + a[2] * b[0],
        a[3] * b[2] + a[0] * b[1] - a[1] * b[0] + a[2] * b[3],
        a[3] * b[3] - a[0] * b[0] - a[1] * b[1] - a[2] * b[2],
    ]
}

/// Small deterministic mesh document: two pieces ("front" 4 vertices / 2 triangles,
/// "back" 3 vertices / 1 triangle), one material with sheen, normals and UVs.
fn fixture_mesh() -> MeshDocument {
    let positions = vec![
        [0.0, 0.0, 0.0],
        [0.2, 0.0, 0.01],
        [0.2, 0.3, 0.02],
        [0.0, 0.3, 0.0],
        [0.25, 0.0, 0.0],
        [0.45, 0.05, 0.02],
        [0.3, 0.32, 0.04],
    ];
    let normals = vec![
        [0.0, 0.0, 1.0],
        [0.0, 0.0, 1.0],
        [0.1, 0.0, 0.994_987_437_416_365],
        [0.0, 0.0, 1.0],
        [0.0, 0.0, 1.0],
        [0.0, 0.0, 1.0],
        [0.0, 0.0, 1.0],
    ];
    let uvs = vec![
        [0.0, 0.0],
        [1.0, 0.0],
        [1.0, 1.0],
        [0.0, 1.0],
        [0.0, 0.0],
        [0.5, 0.0],
        [0.25, 1.0],
    ];
    let triangles = vec![[0u32, 1, 2], [0, 2, 3], [4, 5, 6]];
    let triangle_groups = vec![0usize, 0, 1];
    let triangle_materials = vec![0usize, 0, 0];
    let groups = vec!["front".to_owned(), "back".to_owned()];
    let materials = vec![MeshMaterial {
        name: "denim".to_owned(),
        base_color: [0.3, 0.4, 0.5],
        roughness: 0.7,
        metallic: 0.0,
        sheen_color: Some([0.2, 0.3, 0.4]),
        sheen_roughness: Some(0.35),
    }];
    MeshDocument::new(
        "muslin-simulation",
        positions,
        normals,
        uvs,
        triangles,
        triangle_groups,
        triangle_materials,
        groups,
        materials,
        true,
        true,
    )
}

/// Hand-written 14-joint rig for the 7-vertex fixture mesh: skin weights on all 14 joints
/// (some joints have zero weight, one vertex is in the second piece), two clips with easing
/// and translation keys.
fn fixture_rig() -> RigData {
    let specs: [(&str, Option<usize>, [f64; 3]); 14] = [
        ("root", None, [0.0, 1.0, 0.0]),
        ("spine", Some(0), [0.0, 1.1, 0.0]),
        ("chest", Some(1), [0.0, 1.2, 0.0]),
        ("neck", Some(2), [0.0, 1.3, 0.0]),
        ("head", Some(3), [0.0, 1.4, 0.0]),
        ("left_upper_arm", Some(2), [-0.1, 1.2, 0.0]),
        ("left_forearm", Some(5), [-0.2, 1.1, 0.0]),
        ("right_upper_arm", Some(2), [0.1, 1.2, 0.0]),
        ("right_forearm", Some(7), [0.2, 1.1, 0.0]),
        ("left_thigh", Some(0), [-0.05, 0.9, 0.0]),
        ("left_shin", Some(9), [-0.05, 0.5, 0.0]),
        ("right_thigh", Some(0), [0.05, 0.9, 0.0]),
        ("right_shin", Some(11), [0.05, 0.5, 0.0]),
        ("tail", Some(0), [0.0, 0.8, 0.1]),
    ];
    let mut joints: Vec<RigJoint> = Vec::new();
    for (name, parent, rest) in specs {
        let local = match parent {
            Some(p) => {
                let base = joints[p].rest_position_m;
                [rest[0] - base[0], rest[1] - base[1], rest[2] - base[2]]
            }
            None => rest,
        };
        joints.push(RigJoint {
            name: name.to_owned(),
            parent,
            rest_position_m: rest,
            local_translation_m: local,
        });
    }
    let vertex_joints: Vec<[u16; 4]> = vec![
        [9, 10, 0, 0],
        [9, 10, 0, 0],
        [10, 9, 0, 0],
        [10, 0, 0, 0],
        [11, 12, 0, 0],
        [12, 11, 0, 0],
        [13, 0, 0, 0],
    ];
    let vertex_weights: Vec<[f32; 4]> = vec![
        [0.75, 0.25, 0.0, 0.0],
        [0.5, 0.5, 0.0, 0.0],
        [0.625, 0.375, 0.0, 0.0],
        [1.0, 0.0, 0.0, 0.0],
        [0.25, 0.75, 0.0, 0.0],
        [0.5, 0.5, 0.0, 0.0],
        [1.0, 0.0, 0.0, 0.0],
    ];
    let walk_times = vec![0.0, 0.25, 0.5, 0.75, 1.0];
    let walk_track_root = RigTrack {
        joint: 0,
        rotations: walk_times.iter().map(|t| quat_z(0.4 * t)).collect(),
        translations: Vec::new(),
    };
    let walk_track_chest = RigTrack {
        joint: 2,
        rotations: (0..walk_times.len())
            .map(|i| quat_mul(quat_y(0.05 * i as f64), quat_x(0.02 * i as f64)))
            .collect(),
        translations: Vec::new(),
    };
    let walk_track_arm = RigTrack {
        joint: 6,
        rotations: walk_times.iter().map(|t| quat_z(-0.3 * t)).collect(),
        translations: (0..walk_times.len())
            .map(|i| [0.0, 0.01 * i as f64, 0.0])
            .collect(),
    };
    let walk = RigClip {
        name: "walk".to_owned(),
        times_s: walk_times.clone(),
        tracks: vec![walk_track_root, walk_track_chest, walk_track_arm],
        easings: vec![
            ClipEasing::EaseIn,
            ClipEasing::Linear,
            ClipEasing::Step,
            ClipEasing::EaseInOut,
            ClipEasing::Linear,
        ],
    };
    let turn_times = vec![0.0, 0.5, 1.0];
    let turn = RigClip {
        name: "turn".to_owned(),
        times_s: turn_times.clone(),
        tracks: vec![RigTrack {
            joint: 0,
            rotations: turn_times.iter().map(|t| quat_y(0.6 * t)).collect(),
            translations: Vec::new(),
        }],
        easings: Vec::new(),
    };
    RigData {
        schema_version: RIG_SCHEMA_VERSION,
        joints,
        skin_joints: (0..14).collect(),
        vertex_joints,
        vertex_weights,
        clips: vec![walk, turn],
        source_frame_count: 13,
        ik_handles: Vec::new(),
        secondary_rig: None,
    }
}

#[test]
fn fbx_binary_mesh_fixture_is_byte_exact_and_round_trips() {
    let doc = fixture_mesh();
    let bytes = export_fbx_binary_rig(&doc, None, "2.7.0").expect("export binary mesh fbx");
    assert!(is_fbx_binary(&bytes));
    assert_eq!(&bytes[..23], b"Kaydara FBX Binary  \x00\x1a\x00");
    assert_eq!(u32::from_le_bytes(bytes[23..27].try_into().unwrap()), 7400);
    // Deterministic: the same document gives identical bytes every time.
    let again = export_fbx_binary_rig(&doc, None, "2.7.0").expect("export again");
    assert_eq!(bytes, again, "binary FBX export must be deterministic");
    maybe_write("mesh_v31.fbx", &bytes);
    let fixture = committed("mesh_v31.fbx");
    assert_eq!(
        bytes, fixture,
        "exported mesh bytes must equal the committed fixture examples/fbx/mesh_v31.fbx"
    );
    let imported = import_fbx_binary(&fixture).expect("import mesh fixture");
    assert_eq!(imported.format, "fbx_binary");
    assert!(imported.rig.is_none(), "mesh-only file has no rig");
    assert!(imported.warnings.is_empty());
    let back = &imported.document;
    assert_eq!(back.source_format, "fbx_binary");
    assert_eq!(back.positions_m, doc.positions_m);
    assert_eq!(back.normals, doc.normals);
    assert_eq!(back.uvs, doc.uvs);
    assert_eq!(back.triangles, doc.triangles);
    assert_eq!(back.triangle_groups, doc.triangle_groups);
    assert_eq!(back.triangle_materials, doc.triangle_materials);
    assert_eq!(back.groups, doc.groups);
    assert_eq!(back.materials, doc.materials);
    assert_eq!(back.stats.has_uvs, doc.stats.has_uvs);
    assert_eq!(back.stats.has_normals, doc.stats.has_normals);
    assert_eq!(back.stats, doc.stats);
    // auto-detect returns the same binary document
    let auto = import_fbx_auto(&fixture).expect("auto import binary");
    assert_eq!(auto.format, "fbx_binary");
    assert_eq!(auto.document.positions_m, doc.positions_m);
    // ASCII export still imports through the same auto-detect entry and reports ASCII.
    let ascii = export_fbx_string(&doc, "2.7.0").expect("ascii export");
    let ascii_import = import_fbx_auto(ascii.as_bytes()).expect("auto import ascii");
    assert_eq!(ascii_import.format, "fbx_ascii");
    assert!(ascii_import.rig.is_none());
    assert_eq!(ascii_import.document.groups, doc.groups);
    let ascii_direct = import_fbx_string(&ascii).expect("ascii import");
    assert_eq!(ascii_direct.triangles, doc.triangles);
}

#[test]
fn fbx_binary_rig_fixture_round_trips_mesh_rig_skin_and_clips() {
    let doc = fixture_mesh();
    let rig = fixture_rig();
    let bytes = export_fbx_binary_rig(&doc, Some(&rig), "2.7.0").expect("export rig fbx");
    let again = export_fbx_binary_rig(&doc, Some(&rig), "2.7.0").expect("export again");
    assert_eq!(bytes, again, "rig FBX export must be deterministic");
    maybe_write("rigmesh_v31.fbx", &bytes);
    let fixture = committed("rigmesh_v31.fbx");
    assert_eq!(
        bytes, fixture,
        "exported bytes must equal the committed fixture examples/fbx/rigmesh_v31.fbx"
    );
    // The fixture really uses compressed array records (encoding 1) and saves bytes.
    let stats = array_encoding_stats(&fixture).expect("array encoding stats");
    assert!(
        stats.compressed > 0,
        "expected at least one zlib-compressed array record, got {stats:?}"
    );
    assert!(
        stats.compressed_stored_bytes < stats.compressed_raw_bytes,
        "compressed arrays must be smaller than raw: {stats:?}"
    );
    let imported = import_fbx_binary(&fixture).expect("import rig fixture");
    let back_rig = imported.rig.as_ref().expect("rig imported");
    assert_eq!(&imported.document.positions_m, &doc.positions_m);
    assert_eq!(imported.document.groups, doc.groups);
    assert_eq!(back_rig.joints.len(), 14, "14-joint rig");
    assert_eq!(
        back_rig.joints, rig.joints,
        "joints exact (name, parent, rest, local)"
    );
    assert_eq!(back_rig.skin_joints, rig.skin_joints);
    assert_eq!(
        back_rig.vertex_joints, rig.vertex_joints,
        "skin joint indices exact after the round trip"
    );
    assert_eq!(back_rig.vertex_weights, rig.vertex_weights);
    // Weights sum to 1.0 within 1e-6 after the round trip.
    let mut max_sum_err = 0.0f32;
    for weights in &back_rig.vertex_weights {
        let sum: f32 = weights.iter().sum();
        max_sum_err = max_sum_err.max((sum - 1.0).abs());
    }
    assert!(
        max_sum_err <= 1e-6,
        "skin weight sums must stay within 1e-6 of 1.0, max error {max_sum_err}"
    );
    assert_eq!(back_rig.clips.len(), 2);
    for (a, b) in back_rig.clips.iter().zip(rig.clips.iter()) {
        assert_eq!(a.name, b.name);
        assert_eq!(a.times_s.len(), b.times_s.len());
        for (ta, tb) in a.times_s.iter().zip(b.times_s.iter()) {
            assert!((ta - tb).abs() <= 1e-11, "clip time {ta} differs from {tb}");
        }
        assert_eq!(a.easings, b.easings, "clip easings survive");
        assert_eq!(a.tracks.len(), b.tracks.len());
        for (ta, tb) in a.tracks.iter().zip(b.tracks.iter()) {
            assert_eq!(ta.joint, tb.joint);
            assert_eq!(ta.rotations, tb.rotations, "exact quaternion keys survive");
            assert_eq!(ta.translations, tb.translations, "translation keys survive");
        }
    }
    assert_eq!(back_rig.source_frame_count, rig.source_frame_count);
    assert!(back_rig.ik_handles.is_empty());
    assert!(back_rig.secondary_rig.is_none());
    // A copy without the Muslin* helper nodes reads through the plain Euler/translation curves.
    let mut roots = read_fbx_binary_file(&fixture).expect("read roots");
    fn strip(node: &mut muslin_core::fbx_binary::FbxNode) {
        node.children.retain(|child| {
            !matches!(
                child.name.as_str(),
                "MuslinQuaternion" | "MuslinTranslation" | "MuslinClip"
            )
        });
        for child in &mut node.children {
            strip(child);
        }
    }
    for root in &mut roots {
        strip(root);
    }
    roots.retain(|root| root.name != "MuslinMeta");
    let euler_bytes = write_fbx_binary_file(&roots).expect("write euler-only file");
    maybe_write("euler_only_v31.fbx", &euler_bytes);
    let euler_fixture = committed("euler_only_v31.fbx");
    assert_eq!(euler_bytes, euler_fixture, "euler-only fixture matches");
    let euler_import = import_fbx_binary(&euler_fixture).expect("import euler-only file");
    let euler_rig = euler_import.rig.as_ref().expect("rig from euler-only file");
    assert_eq!(euler_rig.joints, rig.joints);
    assert_eq!(euler_rig.vertex_joints, rig.vertex_joints);
    assert_eq!(euler_rig.vertex_weights, rig.vertex_weights);
    assert!(
        euler_import.warnings.iter().any(|w| w.contains("Euler")),
        "Euler fallback warning expected, got {:?}",
        euler_import.warnings
    );
    assert_eq!(euler_rig.clips.len(), 2);
    for (a, b) in euler_rig.clips.iter().zip(rig.clips.iter()) {
        assert_eq!(a.name, b.name);
        for (ta, tb) in a.tracks.iter().zip(b.tracks.iter()) {
            assert_eq!(ta.joint, tb.joint);
            for (qa, qb) in ta.rotations.iter().zip(tb.rotations.iter()) {
                let dot: f64 = qa.iter().zip(qb.iter()).map(|(x, y)| x * y).sum();
                assert!(
                    dot.abs() >= 1.0 - 1e-9,
                    "Euler XYZ fallback rotation {} vs {} differs",
                    qa[3],
                    qb[3]
                );
            }
        }
    }
    // Translation curves are sampled back within 1e-9 m.
    let arm_euler = euler_rig
        .clips
        .iter()
        .find(|c| c.name == "walk")
        .and_then(|c| c.tracks.iter().find(|t| t.joint == 6))
        .expect("arm track");
    let arm_src = rig
        .clips
        .iter()
        .find(|c| c.name == "walk")
        .and_then(|c| c.tracks.iter().find(|t| t.joint == 6))
        .expect("arm track src");
    for (ta, tb) in arm_euler
        .translations
        .iter()
        .zip(arm_src.translations.iter())
    {
        for axis in 0..3 {
            assert!((ta[axis] - tb[axis]).abs() <= 1e-9);
        }
    }
}

#[test]
fn fbx_binary_refuses_unreadable_input_by_name() {
    // Not a binary FBX header.
    let err = import_fbx_binary(b"FBXHeaderExtension: {}")
        .unwrap_err()
        .to_string();
    assert!(err.contains("header is missing"), "{err}");
    // Empty / truncated header.
    let err = import_fbx_binary(b"Kaydara FBX Binary  \x00\x1a\x00")
        .unwrap_err()
        .to_string();
    assert!(err.contains("truncated"), "{err}");
    let mesh = committed("mesh_v31.fbx");
    // Unsupported version.
    let mut bad_version = mesh.clone();
    bad_version[23..27].copy_from_slice(&9999u32.to_le_bytes());
    let err = import_fbx_binary(&bad_version).unwrap_err().to_string();
    assert!(err.contains("version 9999 is not supported"), "{err}");
    // Truncated file.
    let err = import_fbx_binary(&mesh[..mesh.len() / 2])
        .unwrap_err()
        .to_string();
    assert!(
        err.contains("truncated") || err.contains("past the end") || err.contains("bad offset"),
        "{err}"
    );
    // Bad record end offset: patch the first node's end offset to a huge value.
    let mut bad_offset = mesh.clone();
    let first_end = u32::from_le_bytes(bad_offset[27..31].try_into().unwrap());
    let patched = first_end.wrapping_add(7);
    bad_offset[27..31].copy_from_slice(&patched.to_le_bytes());
    let err = import_fbx_binary(&bad_offset).unwrap_err().to_string();
    assert!(
        err.contains("bad offset") || err.contains("past the end"),
        "{err}"
    );
    // A committed bad-offset fixture: bytes with the first end offset moved past the file.
    maybe_write("bad_offsets_v31.fbx", &bad_offset);
    let bad_fixture = committed("bad_offsets_v31.fbx");
    let err = import_fbx_binary(&bad_fixture).unwrap_err().to_string();
    assert!(
        err.contains("bad offset") || err.contains("past the end"),
        "{err}"
    );
    // Crafted minimal files for property-level refusals.
    let mut header = Vec::new();
    header.extend_from_slice(b"Kaydara FBX Binary  \x00\x1a\x00");
    header.extend_from_slice(&7400u32.to_le_bytes());
    fn record_at(start: usize, name: &str, prop_bytes: &[u8], num_props: u32) -> Vec<u8> {
        let end = start + 13 + name.len() + prop_bytes.len();
        let mut out = Vec::new();
        out.extend_from_slice(&(end as u32).to_le_bytes());
        out.extend_from_slice(&num_props.to_le_bytes());
        out.extend_from_slice(&(prop_bytes.len() as u32).to_le_bytes());
        out.push(name.len() as u8);
        out.extend_from_slice(name.as_bytes());
        out.extend_from_slice(prop_bytes);
        out
    }
    // Unknown property type 0x5a.
    let mut file = header.clone();
    file.extend_from_slice(&record_at(file.len(), "Bad", &[0x5au8], 1));
    file.extend_from_slice(&[0u8; 13]);
    let err = import_fbx_binary(&file).unwrap_err().to_string();
    assert!(err.contains("property type 0x5a"), "{err}");
    // Unknown array encoding 2.
    let mut props = vec![b'i'];
    props.extend_from_slice(&1u32.to_le_bytes()); // count
    props.extend_from_slice(&2u32.to_le_bytes()); // encoding 2
    props.extend_from_slice(&4u32.to_le_bytes()); // stored
    props.extend_from_slice(&[0u8; 4]);
    let mut file = header.clone();
    file.extend_from_slice(&record_at(file.len(), "Arr", &props, 1));
    file.extend_from_slice(&[0u8; 13]);
    let err = import_fbx_binary(&file).unwrap_err().to_string();
    assert!(err.contains("unknown encoding 2"), "{err}");
    // Invalid zlib stream.
    let mut props = vec![b'i'];
    props.extend_from_slice(&4u32.to_le_bytes());
    props.extend_from_slice(&1u32.to_le_bytes());
    props.extend_from_slice(&3u32.to_le_bytes());
    props.extend_from_slice(&[0xff, 0x00, 0x13]); // not a zlib stream
    let mut file = header.clone();
    file.extend_from_slice(&record_at(file.len(), "Zlib", &props, 1));
    file.extend_from_slice(&[0u8; 13]);
    let err = import_fbx_binary(&file).unwrap_err().to_string();
    assert!(err.contains("zlib"), "{err}");
    // Array length over the limit.
    let mut props = vec![b'i'];
    props.extend_from_slice(&u32::MAX.to_le_bytes());
    props.extend_from_slice(&0u32.to_le_bytes());
    props.extend_from_slice(&0u32.to_le_bytes());
    let mut file = header.clone();
    file.extend_from_slice(&record_at(file.len(), "Huge", &props, 1));
    file.extend_from_slice(&[0u8; 13]);
    let err = import_fbx_binary(&file).unwrap_err().to_string();
    assert!(err.contains("over the") && err.contains("limit"), "{err}");
    // A valid binary file with no Geometry is refused by name.
    let mut file = header.clone();
    file.extend_from_slice(&record_at(file.len(), "Objects", &[], 0));
    file.extend_from_slice(&[0u8; 13]);
    let err = import_fbx_binary(&file).unwrap_err().to_string();
    assert!(err.contains("no Geometry"), "{err}");
    // import_fbx_auto on non-UTF-8 bytes names both reasons.
    let err = import_fbx_auto(&[0xff, 0xfe, 0x00])
        .unwrap_err()
        .to_string();
    assert!(
        err.contains("neither binary FBX") && err.contains("UTF-8"),
        "{err}"
    );
}

/// The default T-shirt drape with its generated 13-joint rig plus one added joint (14 joints),
/// as used by the measurements.
fn default_pattern_result() -> muslin_core::SimulationResult {
    let pattern = create_pattern(TemplateKind::Tshirt, None);
    let config = SimConfig {
        steps: 12,
        spacing_mm: 80.0,
        iterations: 3,
        rig_animation: true,
        avatar: true,
        ..SimConfig::default()
    };
    let mut result = simulate(&pattern, &config).expect("simulate");
    let rig = result
        .rig
        .as_mut()
        .expect("rig animation run creates a rig");
    let index = add_joint(rig, "tail", Some(2), [0.0, 1.15, 0.12]).expect("add 14th joint");
    assert_eq!(index, 13);
    assert_eq!(rig.joints.len(), 14);
    result
}

#[test]
fn fbx_binary_default_pattern_14_joint_rig_round_trips() {
    let result = default_pattern_result();
    let options = ObjOptions::default();
    let bytes = export_fbx_binary_with_options(&result, &options).expect("export result fbx");
    assert!(is_fbx_binary(&bytes));
    let imported = import_fbx_binary(&bytes).expect("import result fbx");
    let rig = imported
        .rig
        .as_ref()
        .expect("rig exported with the default pattern");
    assert_eq!(rig.joints.len(), 14, "14-joint rig in the exported file");
    let source = result.rig.as_ref().expect("source rig");
    assert_eq!(rig.joints, source.joints);
    // Imported MeshDocument vertex order follows piece order (same as the ASCII importer), and
    // cloth particles can share a position, so compare the multiset of
    // (position bits, skin joint indices, skin weights): every imported vertex must carry a
    // source vertex's exact skin and position, and no source vertex may be lost or duplicated.
    let mut source_rows: Vec<([u64; 3], [u16; 4], [u32; 4])> = (0..source.vertex_weights.len())
        .map(|i| {
            let p = result.positions_m[i];
            (
                [p.x.to_bits(), p.y.to_bits(), p.z.to_bits()],
                source.vertex_joints[i],
                source.vertex_weights[i].map(f32::to_bits),
            )
        })
        .collect();
    let mut imported_rows: Vec<([u64; 3], [u16; 4], [u32; 4])> =
        (0..imported.document.positions_m.len())
            .map(|i| {
                let p = imported.document.positions_m[i];
                (
                    [p[0].to_bits(), p[1].to_bits(), p[2].to_bits()],
                    rig.vertex_joints[i],
                    rig.vertex_weights[i].map(f32::to_bits),
                )
            })
            .collect();
    source_rows.sort_unstable();
    imported_rows.sort_unstable();
    assert_eq!(
        imported_rows.len(),
        source_rows.len(),
        "round trip must keep every skinned vertex"
    );
    assert_eq!(
        imported_rows, source_rows,
        "every imported vertex must carry its source vertex's position, joint indices and weights"
    );
    assert_eq!(rig.clips.len(), source.clips.len());
    let max_sum_err = imported
        .rig
        .as_ref()
        .unwrap()
        .vertex_weights
        .iter()
        .map(|w| (w.iter().sum::<f32>() - 1.0).abs())
        .fold(0.0f32, f32::max);
    assert!(
        max_sum_err <= 1e-6,
        "weights must stay at sum 1.0 within 1e-6, max error {max_sum_err}"
    );
    assert_eq!(
        imported.document.positions_m.len(),
        result.positions_m.len(),
        "round trip keeps all cloth vertices"
    );
    assert!(imported.document.triangles.len() >= result.triangles.len());
}

/// Measurement: import/export times and file sizes for the default pattern with the 14-joint
/// rig. Run with
/// `cargo test --release -p muslin-core --test v34_fbx_binary -- --ignored --nocapture`.
#[test]
#[ignore = "measurement: run with --release --ignored --nocapture and record the printed lines"]
fn measure_fbx_binary_default_pattern_and_14_joint_rig() {
    let result = default_pattern_result();
    let options = ObjOptions::default();
    let bytes = export_fbx_binary_with_options(&result, &options).expect("export binary fbx");
    let imported = import_fbx_binary(&bytes).expect("import binary fbx");
    let rig = imported.rig.as_ref().expect("rig in export");
    let stats = array_encoding_stats(&bytes).expect("array stats");
    let groups_count = imported.document.groups.len();
    let ascii = muslin_core::export_fbx_with_options(&result, &options).expect("ascii export");
    let runs = 25;
    let mut export_ms = Vec::new();
    let mut import_ms = Vec::new();
    let mut ascii_export_ms = Vec::new();
    let mut ascii_import_ms = Vec::new();
    for i in 0..runs + 3 {
        let t0 = Instant::now();
        let b = export_fbx_binary_with_options(&result, &options).expect("export");
        let dt = t0.elapsed().as_secs_f64() * 1000.0;
        let t1 = Instant::now();
        let decoded = import_fbx_binary(&b).expect("import");
        let di = t1.elapsed().as_secs_f64() * 1000.0;
        assert!(decoded.rig.is_some());
        let t2 = Instant::now();
        let a = muslin_core::export_fbx_with_options(&result, &options).expect("ascii export");
        let da = t2.elapsed().as_secs_f64() * 1000.0;
        let t3 = Instant::now();
        let ai = muslin_core::import_fbx_string(&a).expect("ascii import");
        let dai = t3.elapsed().as_secs_f64() * 1000.0;
        assert_eq!(ai.groups.len(), groups_count);
        if i >= 3 {
            export_ms.push(dt);
            import_ms.push(di);
            ascii_export_ms.push(da);
            ascii_import_ms.push(dai);
        }
    }
    let median = |mut v: Vec<f64>| {
        v.sort_by(|a, b| a.total_cmp(b));
        v[v.len() / 2]
    };
    let max_sum_err = imported
        .rig
        .as_ref()
        .unwrap()
        .vertex_weights
        .iter()
        .map(|w| (w.iter().sum::<f32>() - 1.0).abs())
        .fold(0.0f32, f32::max);
    eprintln!(
        "MEASURE fbx-binary default tshirt (steps 12, {} mesh vertices, {} triangles, {} joints, {} clips): binary export {:.4} ms, binary import {:.4} ms, ASCII export {:.4} ms, ASCII import {:.4} ms (median of {} runs, release); binary size {} bytes; ASCII size {} bytes; compressed arrays {} (raw {} bytes -> stored {} bytes, saved {} bytes), raw arrays {} ({} bytes); weights present {} vertices, max |sum-1| {:e}",
        imported.document.positions_m.len(),
        imported.document.triangles.len(),
        rig.joints.len(),
        rig.clips.len(),
        median(export_ms),
        median(import_ms),
        median(ascii_export_ms),
        median(ascii_import_ms),
        runs,
        bytes.len(),
        ascii.len(),
        stats.compressed,
        stats.compressed_raw_bytes,
        stats.compressed_stored_bytes,
        stats.compressed_raw_bytes.saturating_sub(stats.compressed_stored_bytes),
        stats.raw,
        stats.raw_bytes,
        rig.vertex_weights.len(),
        max_sum_err,
    );
    const {
        assert!(FBX_TICKS_PER_SECOND == 46_186_158_000);
    }
}
