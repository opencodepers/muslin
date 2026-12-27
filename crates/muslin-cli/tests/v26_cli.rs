//! CLI coverage for piece operations (duplicate, mirror, grade set) and mesh-state export
//! (draped 3D positions vs flat pattern positions).

use serde_json::Value;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};
use std::time::{SystemTime, UNIX_EPOCH};

fn temp_dir(tag: &str) -> PathBuf {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    let dir = std::env::temp_dir().join(format!(
        "muslin-v26-cli-{tag}-{}-{nanos}",
        std::process::id()
    ));
    fs::create_dir_all(&dir).unwrap();
    dir
}

fn run_in(cwd: &Path, args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_muslin"))
        .current_dir(cwd)
        .args(args)
        .output()
        .expect("failed to run muslin binary")
}

fn run_ok(cwd: &Path, args: &[&str]) -> String {
    let output = run_in(cwd, args);
    assert!(
        output.status.success(),
        "muslin {args:?} failed with {}\nstdout:\n{}\nstderr:\n{}",
        output.status,
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    String::from_utf8(output.stdout).unwrap()
}

fn run_err(cwd: &Path, args: &[&str]) -> String {
    let output = run_in(cwd, args);
    assert!(
        !output.status.success(),
        "muslin {args:?} unexpectedly succeeded\nstdout:\n{}",
        String::from_utf8_lossy(&output.stdout)
    );
    String::from_utf8(output.stderr).unwrap()
}

fn panel_pattern(dir: &Path) -> PathBuf {
    let path = dir.join("panel.muslin");
    run_ok(
        dir,
        &["new", "panel.muslin", "--template", "panel", "--force"],
    );
    path
}

fn obj_vertices(text: &str) -> Vec<[f64; 3]> {
    text.lines()
        .filter_map(|raw| raw.strip_prefix("v ").map(|rest| (raw, rest)))
        .map(|(raw, rest)| {
            let parts: Vec<f64> = rest
                .split_whitespace()
                .map(|part| part.parse::<f64>().expect("vertex number"))
                .collect();
            assert_eq!(parts.len(), 3, "vertex line: {raw}");
            [parts[0], parts[1], parts[2]]
        })
        .collect()
}

/// Every accessor with a min/max whose Z is exactly zero on both ends.
fn flat_z_accessors(gltf: &Value) -> usize {
    gltf["accessors"]
        .as_array()
        .map(|accessors| {
            accessors
                .iter()
                .filter(|accessor| {
                    accessor["type"] == "VEC3"
                        && accessor["min"].as_array().is_some_and(|min| {
                            accessor["max"].as_array().is_some_and(|max| {
                                min.get(2).and_then(Value::as_f64) == Some(0.0)
                                    && max.get(2).and_then(Value::as_f64) == Some(0.0)
                            })
                        })
                })
                .count()
        })
        .unwrap_or(0)
}

#[test]
fn piece_operations_mirror_duplicate_and_grade_set_work() {
    let dir = temp_dir("ops");
    let path = panel_pattern(&dir);
    let before = muslin_core::Pattern::load(&path).unwrap();
    let original_pieces = before.pieces.len();
    let piece = before.pieces[0].id.clone();
    let outline = before.pieces[0].outline.clone();
    let mut min_x = outline.start.x;
    let mut max_x = outline.start.x;
    for segment in &outline.segments {
        min_x = min_x.min(segment.geometry.to().x);
        max_x = max_x.max(segment.geometry.to().x);
    }
    let cx = (min_x + max_x) * 0.5;
    let want_start_x = 2.0 * cx - outline.start.x;

    // Mirror in place: same bounding box, reflected outline, valid pattern.
    let mirror_out = run_ok(&dir, &["mirror-piece", "panel.muslin", "--piece", &piece]);
    assert!(
        mirror_out.contains(&format!("Mirrored piece '{piece}'")),
        "{mirror_out}"
    );
    run_ok(&dir, &["open", "panel.muslin"]);
    let mirrored = muslin_core::Pattern::load(&path).unwrap();
    mirrored.validate().unwrap();
    let m_outline = &mirrored.pieces[0].outline;
    assert!(
        (m_outline.start.x - want_start_x).abs() < 1e-6,
        "start x {} vs {}",
        m_outline.start.x,
        want_start_x
    );
    assert!((m_outline.start.y - outline.start.y).abs() < 1e-9);
    let mut m_min_x = m_outline.start.x;
    let mut m_max_x = m_outline.start.x;
    for segment in &m_outline.segments {
        m_min_x = m_min_x.min(segment.geometry.to().x);
        m_max_x = m_max_x.max(segment.geometry.to().x);
    }
    assert!((m_min_x - min_x).abs() < 1e-6 && (m_max_x - max_x).abs() < 1e-6);
    assert_eq!(mirrored.pieces.len(), original_pieces);

    // Duplicate under a new id and name; a second use of the id is rejected.
    let dup_out = run_ok(
        &dir,
        &[
            "duplicate-piece",
            "panel.muslin",
            "--piece",
            &piece,
            "--id",
            "panel-copy",
            "--name",
            "Panel copy",
        ],
    );
    assert!(dup_out.contains("panel-copy"), "{dup_out}");
    let duplicated = muslin_core::Pattern::load(&path).unwrap();
    duplicated.validate().unwrap();
    assert_eq!(duplicated.pieces.len(), original_pieces + 1);
    let copy = duplicated
        .pieces
        .iter()
        .find(|pc| pc.id == "panel-copy")
        .expect("copy piece");
    assert_eq!(copy.name, "Panel copy");
    let err = run_err(
        &dir,
        &[
            "duplicate-piece",
            "panel.muslin",
            "--piece",
            &piece,
            "--id",
            "panel-copy",
            "--name",
            "Again",
        ],
    );
    assert!(err.contains("already exists"), "{err}");

    // Grade the whole pattern into an all-sizes nest in one edit.
    run_ok(
        &dir,
        &["new", "fresh.muslin", "--template", "panel", "--force"],
    );
    let grade_out = run_ok(
        &dir,
        &[
            "grade-set",
            "fresh.muslin",
            "--base",
            "m",
            "--spacing",
            "40",
            "--output",
            "set.muslin",
        ],
    );
    assert!(grade_out.contains("6 sizes"), "{grade_out}");
    run_ok(&dir, &["open", "set.muslin"]);
    let set = muslin_core::Pattern::load(&dir.join("set.muslin")).unwrap();
    set.validate().unwrap();
    assert_eq!(set.pieces.len(), original_pieces * 6);
    for suffix in ["xs", "s", "m", "l", "xl", "xxl"] {
        assert!(
            set.pieces
                .iter()
                .any(|pc| pc.id == format!("{piece}@{suffix}")),
            "missing size {suffix}"
        );
    }
    let _ = path;
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn export_mesh_state_draped_vs_flat_with_seam_allowance() {
    let dir = temp_dir("meshstate");
    let pattern_path = panel_pattern(&dir);
    // 15 mm seam allowance around the whole panel piece.
    run_ok(
        &dir,
        &[
            "set-seam-allowance",
            "panel.muslin",
            "--piece",
            "panel",
            "--mm",
            "15",
        ],
    );
    let pattern = muslin_core::Pattern::load(&pattern_path).unwrap();
    let outline = &pattern.pieces[0].outline;
    let mut min_x = outline.start.x;
    let mut max_x = outline.start.x;
    for segment in &outline.segments {
        min_x = min_x.min(segment.geometry.to().x);
        max_x = max_x.max(segment.geometry.to().x);
    }
    let outline_width_mm = max_x - min_x;

    run_ok(
        &dir,
        &[
            "simulate",
            "panel.muslin",
            "--steps",
            "6",
            "--spacing",
            "60",
            "--substeps",
            "1",
            "--iterations",
            "4",
            "--save-result",
            "result.json",
        ],
    );

    run_ok(
        &dir,
        &[
            "export",
            "result.json",
            "--obj",
            "draped.obj",
            "--mesh-state",
            "draped",
        ],
    );
    run_ok(
        &dir,
        &[
            "export",
            "result.json",
            "--obj",
            "flat.obj",
            "--mesh-state",
            "flat",
        ],
    );
    let draped_obj = fs::read_to_string(dir.join("draped.obj")).unwrap();
    let flat_obj = fs::read_to_string(dir.join("flat.obj")).unwrap();
    assert!(
        draped_obj.contains("# mesh state: draped (final simulated cloth particle positions"),
        "draped header missing"
    );
    assert!(
        flat_obj.contains("# mesh state: flat pattern (pattern rest positions"),
        "flat header missing"
    );
    let draped = obj_vertices(&draped_obj);
    let flat = obj_vertices(&flat_obj);
    assert!(!draped.is_empty(), "draped OBJ has vertices");
    assert_eq!(draped.len(), flat.len(), "same cloth mesh in both states");
    assert!(
        draped.iter().any(|v| v[2].abs() > 1e-5),
        "draped mesh must leave the pattern plane"
    );
    assert!(
        flat.iter().all(|v| v[2] == 0.0),
        "flat mesh must lie in Z = 0"
    );
    let flat_min_x = flat.iter().map(|v| v[0]).fold(f64::INFINITY, f64::min);
    let flat_max_x = flat.iter().map(|v| v[0]).fold(f64::NEG_INFINITY, f64::max);
    let flat_width_mm = (flat_max_x - flat_min_x) * 1000.0;
    assert!(
        flat_width_mm > outline_width_mm + 20.0,
        "flat width {flat_width_mm:.2} mm should include the 15 mm seam allowance on both sides (outline {outline_width_mm:.2} mm)"
    );
    assert!(
        (flat_width_mm - (outline_width_mm + 30.0)).abs() < 1.0,
        "flat width {flat_width_mm:.2} mm vs outline {outline_width_mm:.2} mm + 30 mm"
    );

    // glTF follows the same mesh state: flat accessors have Z = 0, draped do not.
    run_ok(
        &dir,
        &[
            "export",
            "result.json",
            "--gltf",
            "draped.gltf",
            "--mesh-state",
            "draped",
        ],
    );
    run_ok(
        &dir,
        &[
            "export",
            "result.json",
            "--gltf",
            "flat.gltf",
            "--mesh-state",
            "flat",
        ],
    );
    let draped_gltf: Value =
        serde_json::from_str(&fs::read_to_string(dir.join("draped.gltf")).unwrap()).unwrap();
    let flat_gltf: Value =
        serde_json::from_str(&fs::read_to_string(dir.join("flat.gltf")).unwrap()).unwrap();
    assert_eq!(draped_gltf["asset"]["extras"]["meshState"], "draped");
    assert_eq!(flat_gltf["asset"]["extras"]["meshState"], "flat");
    assert!(
        flat_z_accessors(&flat_gltf) > 0,
        "flat glTF position accessor must have Z = 0"
    );
    assert_eq!(
        flat_z_accessors(&draped_gltf),
        0,
        "draped glTF position accessors must not all be Z = 0"
    );

    // Batch export honours mesh_state=flat.
    fs::write(
        dir.join("flat.batch"),
        "export result.json batch-flat.obj format=obj mesh_state=flat\n",
    )
    .unwrap();
    let batch_out = run_ok(&dir, &["batch", "flat.batch"]);
    assert!(batch_out.contains("batch-flat.obj"), "{batch_out}");
    let batch_obj = fs::read_to_string(dir.join("batch-flat.obj")).unwrap();
    assert!(batch_obj.contains("# mesh state: flat pattern"));
    let batch_verts = obj_vertices(&batch_obj);
    assert!(!batch_verts.is_empty() && batch_verts.iter().all(|v| v[2] == 0.0));

    // An unknown mesh state is rejected.
    let err = run_err(
        &dir,
        &[
            "export",
            "result.json",
            "--obj",
            "bad.obj",
            "--mesh-state",
            "sideways",
        ],
    );
    assert!(
        err.contains("sideways") || err.contains("invalid value"),
        "{err}"
    );
    let _ = fs::remove_dir_all(&dir);
}
