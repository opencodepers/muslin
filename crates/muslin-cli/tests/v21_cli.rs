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
        "muslin-v21-cli-{tag}-{}-{nanos}",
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

fn run_json(cwd: &Path, args: &[&str]) -> Value {
    let stdout = run_ok(cwd, args);
    serde_json::from_str(&stdout).unwrap_or_else(|err| {
        panic!("stdout is not JSON ({err}):\n{stdout}");
    })
}

fn panel_pattern(dir: &Path) -> PathBuf {
    let path = dir.join("panel.muslin");
    run_ok(
        dir,
        &[
            "new",
            path.to_str().unwrap(),
            "--template",
            "panel",
            "--force",
        ],
    );
    path
}

fn with_sim<'a>(args: &'a [&'a str]) -> Vec<&'a str> {
    let mut out = args.to_vec();
    out.extend_from_slice(&["--steps", "4", "--spacing", "60", "--no-avatar"]);
    out
}

fn interior_edge(path: &Path) -> (u32, u32, bool) {
    let pattern = muslin_core::Pattern::load(path).unwrap();
    let config = muslin_core::SimConfig {
        avatar: false,
        steps: 4,
        spacing_mm: 60.0,
        substeps: 1,
        iterations: 5,
        ..muslin_core::SimConfig::default()
    };
    let result = muslin_core::simulate(&pattern, &config).unwrap();
    let canonical = |a: u32, b: u32| if a <= b { (a, b) } else { (b, a) };
    let mut edge_count: std::collections::BTreeMap<(u32, u32), usize> = Default::default();
    for tri in &result.triangles {
        for k in 0..3 {
            *edge_count
                .entry(canonical(tri[k], tri[(k + 1) % 3]))
                .or_insert(0) += 1;
        }
    }
    let mut fallback = None;
    for edge in muslin_core::mesh_edges(&result) {
        let incident: Vec<&[u32; 3]> = result
            .triangles
            .iter()
            .filter(|tri| (0..3).any(|k| canonical(tri[k], tri[(k + 1) % 3]) == edge))
            .collect();
        if incident.len() != 2 {
            continue;
        }
        // An ear triangle has two boundary edges; cutting its interior edge splits it off.
        let is_ear = incident.iter().any(|tri| {
            (0..3)
                .filter(|&k| canonical(tri[k], tri[(k + 1) % 3]) == edge)
                .count()
                == 1
                && (0..3)
                    .filter(|&k| {
                        let e = canonical(tri[k], tri[(k + 1) % 3]);
                        e != edge && edge_count.get(&e).copied().unwrap_or(0) == 1
                    })
                    .count()
                    >= 2
        });
        if is_ear {
            return (edge.0, edge.1, true);
        }
        if fallback.is_none() {
            fallback = Some((edge.0, edge.1, false));
        }
    }
    fallback.expect("panel mesh has an interior edge")
}

#[test]
fn uv_edit_actions_mark_transforms_repack_undo_and_persist() {
    let dir = temp_dir("uv-edit");
    let path = panel_pattern(&dir);
    let p = path.to_str().unwrap();
    let (a, b, splits) = interior_edge(&path);
    let a_s = a.to_string();
    let b_s = b.to_string();

    let islands = run_json(&dir, &with_sim(&["uv-edit", p, "--action", "islands"]));
    assert_eq!(islands["action"], "islands");
    assert_eq!(islands["changed"], false);
    assert_eq!(islands["island_count"], 1);
    assert_eq!(islands["overlap_free"], true);
    assert_eq!(islands["overlap_badge"], "overlap-free");
    assert_eq!(islands["manual_seams"].as_array().unwrap().len(), 0);
    assert_eq!(islands["islands"][0]["piece"], 0);
    assert_eq!(islands["islands"][0]["transform"]["scale"], 1.0);
    assert_eq!(islands["created_document"], true);
    // The document is saved inside the pattern even when nothing changed.
    let saved = muslin_core::Pattern::load(&path).unwrap();
    assert!(saved.uv_edit.is_some());

    // Mark an interior edge seam.
    let marked = run_json(
        &dir,
        &with_sim(&[
            "uv-edit",
            p,
            "--action",
            "mark-seam",
            "--a",
            &a_s,
            "--b",
            &b_s,
        ]),
    );
    assert_eq!(marked["changed"], true);
    assert_eq!(marked["seam_count"], 1);
    assert_eq!(marked["manual_seams"][0][0], a.min(b));
    assert_eq!(marked["manual_seams"][0][1], a.max(b));
    assert_eq!(marked["created_document"], false);
    if splits {
        assert_eq!(marked["island_count"], 2);
    } else {
        assert_eq!(marked["island_count"], 1);
    }
    assert_eq!(marked["overlap_free"], true);
    // Marking the same edge again does not duplicate it.
    let again = run_json(
        &dir,
        &with_sim(&[
            "uv-edit",
            p,
            "--action",
            "mark-seam",
            "--a",
            &b_s,
            "--b",
            &a_s,
        ]),
    );
    assert_eq!(again["changed"], false);
    assert_eq!(again["seam_count"], 1);

    // Missing edge endpoints are rejected cleanly.
    let err = run_err(
        &dir,
        &with_sim(&["uv-edit", p, "--action", "mark-seam", "--a", "0"]),
    );
    assert!(err.contains("--b is required"), "{err}");

    // Island transforms.
    let moved = run_json(
        &dir,
        &with_sim(&[
            "uv-edit",
            p,
            "--action",
            "move-island",
            "--island",
            "0",
            "--dx",
            "0.05",
            "--dy",
            "-0.02",
        ]),
    );
    assert_eq!(moved["changed"], true);
    assert_eq!(moved["islands"][0]["transform"]["offset"][0], 0.05);
    let rotated = run_json(
        &dir,
        &with_sim(&[
            "uv-edit",
            p,
            "--action",
            "rotate-island",
            "--island",
            "0",
            "--degrees",
            "15",
        ]),
    );
    assert_eq!(rotated["islands"][0]["transform"]["rotation_deg"], 15.0);
    let scaled = run_json(
        &dir,
        &with_sim(&[
            "uv-edit",
            p,
            "--action",
            "scale-island",
            "--island",
            "0",
            "--factor",
            "0.9",
        ]),
    );
    assert_eq!(scaled["islands"][0]["transform"]["scale"], 0.9);
    assert_eq!(scaled["islands"][0]["transform"]["rotation_deg"], 15.0);

    // Overlap report and undo/redo.
    let overlap = run_json(&dir, &with_sim(&["uv-edit", p, "--action", "overlap"]));
    assert!(overlap["overlap_free"].is_boolean());
    assert!(overlap["undo_depth"].as_u64().unwrap() >= 4);
    let undo = run_json(&dir, &with_sim(&["uv-edit", p, "--action", "undo"]));
    assert_eq!(undo["changed"], true);
    assert_eq!(undo["islands"][0]["transform"]["scale"], 1.0);
    let redo = run_json(&dir, &with_sim(&["uv-edit", p, "--action", "redo"]));
    assert_eq!(redo["changed"], true);
    assert_eq!(redo["islands"][0]["transform"]["scale"], 0.9);

    // Repack clears all island transforms; a standalone state file is written.
    let state = dir.join("uv-state.json");
    let repacked = run_json(
        &dir,
        &with_sim(&[
            "uv-edit",
            p,
            "--action",
            "repack",
            "--state-out",
            state.to_str().unwrap(),
        ]),
    );
    assert_eq!(repacked["changed"], true);
    assert_eq!(repacked["islands"][0]["transform"]["scale"], 1.0);
    assert_eq!(repacked["islands"][0]["transform"]["offset"][0], 0.0);
    assert_eq!(repacked["seam_count"], 1);
    let state_json: Value = serde_json::from_str(&fs::read_to_string(&state).unwrap()).unwrap();
    assert_eq!(state_json["format"], "muslin-uv-edit");
    assert_eq!(state_json["version"], 1);
    assert_eq!(state_json["manual_seams"].as_array().unwrap().len(), 1);

    // Unmark the seam and confirm it is gone from the document.
    let unmarked = run_json(
        &dir,
        &with_sim(&[
            "uv-edit",
            p,
            "--action",
            "unmark-seam",
            "--a",
            &a_s,
            "--b",
            &b_s,
        ]),
    );
    assert_eq!(unmarked["changed"], true);
    assert_eq!(unmarked["seam_count"], 0);
    assert_eq!(unmarked["island_count"], 1);
    let unmarked_again = run_json(
        &dir,
        &with_sim(&[
            "uv-edit",
            p,
            "--action",
            "unmark-seam",
            "--a",
            &a_s,
            "--b",
            &b_s,
        ]),
    );
    assert_eq!(unmarked_again["changed"], false);

    // --no-save leaves the stored document untouched.
    let before = fs::read(&path).unwrap();
    let marked_no_save = run_json(
        &dir,
        &with_sim(&[
            "uv-edit",
            p,
            "--action",
            "mark-seam",
            "--a",
            &a_s,
            "--b",
            &b_s,
            "--no-save",
        ]),
    );
    assert_eq!(marked_no_save["saved"], false);
    assert_eq!(marked_no_save["seam_count"], 1);
    assert_eq!(fs::read(&path).unwrap(), before);

    // A document bound to another mesh size fails with a clear hint.
    let err = run_err(
        &dir,
        &[
            "uv-edit",
            p,
            "--action",
            "islands",
            "--steps",
            "4",
            "--spacing",
            "45",
            "--no-avatar",
        ],
    );
    assert!(err.contains("does not match this mesh"), "{err}");
    assert!(err.contains("match"), "{err}");
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn notch_and_seam_allowance_commands_edit_pattern_and_exports() {
    let dir = temp_dir("markings");
    let path = panel_pattern(&dir);
    let p = path.to_str().unwrap();

    let added = run_json(
        &dir,
        &[
            "add-notch",
            p,
            "--piece",
            "panel",
            "--segment",
            "bottom",
            "--t",
            "0.5",
            "--kind",
            "double",
            "--depth",
            "9",
            "--label",
            "cf",
        ],
    );
    assert_eq!(added["added"]["id"], "notch-1");
    assert_eq!(added["added"]["kind"], "double");
    assert_eq!(added["added"]["depth_mm"], 9.0);
    assert_eq!(added["added"]["label"], "cf");
    let second = run_json(
        &dir,
        &[
            "add-notch",
            p,
            "--piece",
            "panel",
            "--segment",
            "top",
            "--t",
            "0.25",
            "--kind",
            "v",
        ],
    );
    assert_eq!(second["added"]["id"], "notch-2");
    // Invalid segment fails and does not modify the pattern.
    let err = run_err(
        &dir,
        &[
            "add-notch",
            p,
            "--piece",
            "panel",
            "--segment",
            "missing",
            "--t",
            "0.5",
        ],
    );
    assert!(err.contains("missing"), "{err}");

    let list = run_json(&dir, &["list-notches", p, "--json"]);
    assert_eq!(list["notch_count"], 2);
    assert_eq!(list["notches"][1]["kind"], "v");
    let text = run_ok(&dir, &["list-notches", p]);
    assert!(text.contains("notch-1"), "{text}");
    assert!(text.contains("kind=double"), "{text}");

    let updated = run_json(
        &dir,
        &[
            "set-notch",
            p,
            "--id",
            "notch-1",
            "--t",
            "0.4",
            "--kind",
            "single",
            "--depth",
            "12",
        ],
    );
    assert_eq!(updated["updated"]["t"], 0.4);
    assert_eq!(updated["updated"]["kind"], "single");
    assert_eq!(updated["updated"]["depth_mm"], 12.0);

    let removed = run_json(&dir, &["remove-notch", p, "--id", "notch-2"]);
    assert_eq!(removed["removed"]["id"], "notch-2");
    let err = run_err(&dir, &["remove-notch", p, "--id", "notch-2"]);
    assert!(err.contains("not found"), "{err}");
    let list = run_json(&dir, &["list-notches", p, "--json"]);
    assert_eq!(list["notch_count"], 1);

    // Seam allowance: per piece then per edge.
    let piece_sa = run_json(
        &dir,
        &["set-seam-allowance", p, "--piece", "panel", "--mm", "10"],
    );
    assert_eq!(piece_sa["seam_allowances"].as_array().unwrap().len(), 1);
    assert_eq!(piece_sa["segment"], Value::Null);
    let edge_sa = run_json(
        &dir,
        &[
            "set-seam-allowance",
            p,
            "--piece",
            "panel",
            "--segment",
            "bottom",
            "--mm",
            "18",
        ],
    );
    assert_eq!(edge_sa["seam_allowances"].as_array().unwrap().len(), 2);
    let rules = run_json(&dir, &["list-seam-allowances", p, "--json"]);
    assert_eq!(rules["seam_allowance_count"], 2);
    let text = run_ok(&dir, &["list-seam-allowances", p]);
    assert!(text.contains("allowance=18.0mm"), "{text}");
    let err = run_err(
        &dir,
        &["set-seam-allowance", p, "--piece", "panel", "--mm", "-1"],
    );
    assert!(err.contains("seam allowance"), "{err}");

    // SVG and DXF exports include the markings; the output line reports the counts.
    let svg_path = dir.join("panel.svg");
    let svg_out = run_ok(
        &dir,
        &["export-pattern", p, "--output", svg_path.to_str().unwrap()],
    );
    assert!(svg_out.contains("1 notch(es)"), "{svg_out}");
    assert!(svg_out.contains("2 seam allowance rule(s)"), "{svg_out}");
    let svg = fs::read_to_string(&svg_path).unwrap();
    assert!(svg.contains("muslin-notch"));
    assert!(svg.contains("data-notch-id=\"notch-1\""));
    assert!(svg.contains("muslin-seam-allowance"));
    let dxf_path = dir.join("panel.dxf");
    run_ok(
        &dir,
        &["export-pattern", p, "--output", dxf_path.to_str().unwrap()],
    );
    let dxf = fs::read_to_string(&dxf_path).unwrap();
    assert!(dxf.contains("MUSLIN_NOTCH"));
    assert!(dxf.contains("MUSLIN_SEAM_ALLOWANCE"));

    // The edited pattern still validates and simulates with the allowance outline.
    run_ok(&dir, &["validate", p]);
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn retopologize_field_aligned_and_target_edge_report_metrics_and_obj() {
    let dir = temp_dir("retopo");
    let path = panel_pattern(&dir);
    let p = path.to_str().unwrap();
    let obj = dir.join("field.obj");
    let field = run_json(
        &dir,
        &[
            "retopologize",
            p,
            "--mode",
            "field-aligned",
            "--target-edge-mm",
            "30",
            "--steps",
            "4",
            "--spacing",
            "60",
            "--no-avatar",
            "--out",
            obj.to_str().unwrap(),
            "--json",
        ],
    );
    assert_eq!(field["mode"], "field_aligned");
    assert_eq!(field["quad_only"], true);
    assert_eq!(field["quad_ratio"], 1.0);
    assert_eq!(field["triangles"], 0);
    assert!(field["quads"].as_u64().unwrap() > 0);
    assert!(field["mean_edge_mm"].as_f64().unwrap() > 0.0);
    assert!(field["loop_count"].as_u64().unwrap() > 0);
    assert!(field["boundary_edges"].as_u64().unwrap() > 0);
    assert!(field["surface_distance_mean_mm"]
        .as_f64()
        .unwrap()
        .is_finite());
    assert!(
        field["surface_distance_max_mm"].as_f64().unwrap()
            >= field["surface_distance_mean_mm"].as_f64().unwrap()
    );
    assert!(field["field_alignment_deg"].as_f64().unwrap().is_finite());
    assert_eq!(field["overlap_free"], true);
    assert_eq!(field["uv_method"], "seam_aware");

    // The OBJ holds only quad faces.
    let text = fs::read_to_string(&obj).unwrap();
    assert!(text.contains("# quads:"));
    assert!(text.contains("v "));
    assert!(text.contains("vt "));
    assert!(text.contains("vn "));
    let faces: Vec<&str> = text.lines().filter(|line| line.starts_with("f ")).collect();
    assert_eq!(faces.len(), field["quads"].as_u64().unwrap() as usize);
    assert!(faces
        .iter()
        .all(|line| line.split_whitespace().count() == 5));
    let _ = fs::remove_file(&obj);

    // Target-edge mode remains available as an option.
    let target = run_json(
        &dir,
        &[
            "retopologize",
            p,
            "--mode",
            "target-edge",
            "--target-edge-mm",
            "30",
            "--steps",
            "4",
            "--spacing",
            "60",
            "--no-avatar",
            "--json",
        ],
    );
    assert_eq!(target["mode"], "target_edge");
    assert_eq!(target["quad_ratio"], 1.0);
    assert_eq!(target["out"], Value::Null);
    let text_out = run_ok(
        &dir,
        &[
            "retopologize",
            p,
            "--mode",
            "field-aligned",
            "--target-edge-mm",
            "30",
            "--steps",
            "4",
            "--spacing",
            "60",
            "--no-avatar",
        ],
    );
    assert!(text_out.contains("Retopologised"), "{text_out}");
    assert!(text_out.contains("edge loop(s)"), "{text_out}");
    assert!(text_out.contains("boundary edge(s)"), "{text_out}");
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn generate_has_retopo_mode_flag() {
    let dir = temp_dir("generate-mode");
    let out = dir.join("out");
    let stdout = run_ok(
        &dir,
        &[
            "generate",
            "panel dress in cotton",
            "--out-dir",
            out.to_str().unwrap(),
            "--steps",
            "4",
            "--spacing",
            "60",
            "--fit-iterations",
            "0",
            "--retopo-edge",
            "35",
            "--retopo-mode",
            "field-aligned",
            "--texture-size",
            "64",
            "--json",
        ],
    );
    let report: Value = serde_json::from_str(&stdout).unwrap();
    let retopo_step = report["steps"]
        .as_array()
        .unwrap()
        .iter()
        .find(|step| step["id"] == "retopo")
        .expect("retopo step exists");
    let metrics = retopo_step["metrics"].as_array().unwrap();
    let mode = metrics
        .iter()
        .find(|metric| metric["label"] == "Mode")
        .expect("mode metric");
    assert_eq!(mode["value"], "field_aligned");
    assert!(metrics.iter().any(|metric| metric["label"] == "Edge loops"));
    assert!(metrics
        .iter()
        .any(|metric| metric["label"] == "Boundary edges"));
    assert!(metrics.iter().any(|metric| metric["label"]
        .as_str()
        .unwrap()
        .starts_with("Surface distance")));
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn old_patterns_without_markings_or_uv_edit_still_load() {
    let dir = temp_dir("legacy");
    let path = panel_pattern(&dir);
    let mut json: Value = serde_json::from_str(&fs::read_to_string(&path).unwrap()).unwrap();
    let object = json.as_object_mut().unwrap();
    object.remove("notches");
    object.remove("seam_allowances");
    object.remove("uv_edit");
    let legacy = dir.join("legacy.muslin");
    fs::write(&legacy, serde_json::to_string_pretty(&json).unwrap()).unwrap();
    let list = run_json(&dir, &["list-notches", legacy.to_str().unwrap(), "--json"]);
    assert_eq!(list["notch_count"], 0);
    let allowances = run_json(
        &dir,
        &["list-seam-allowances", legacy.to_str().unwrap(), "--json"],
    );
    assert_eq!(allowances["seam_allowance_count"], 0);
    run_ok(&dir, &["validate", legacy.to_str().unwrap()]);
    let _ = fs::remove_dir_all(&dir);
}
