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
        "muslin-v20-cli-{tag}-{}-{nanos}",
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

fn assert_generated_outputs(dir: &Path, report: &Value) {
    for name in [
        "pattern.muslin",
        "preview.svg",
        "model.obj",
        "model.mtl",
        "model_texture.png",
        "model.glb",
        "model.gltf",
        "model.fbx",
        "muslin_fabric_texture.png",
        "retopo.obj",
        "retopo.mtl",
        "retopo_texture.png",
        "texture.png",
        "report.json",
    ] {
        let path = dir.join(name);
        assert!(path.exists(), "missing output {name}");
        let bytes = fs::read(&path).unwrap();
        assert!(!bytes.is_empty(), "empty output {name}");
    }
    let model_obj = fs::read_to_string(dir.join("model.obj")).unwrap();
    assert!(model_obj.contains("mtllib model.mtl"));
    assert!(model_obj.contains("usemtl muslin_fabric_paint"));
    assert!(model_obj.contains("\nvt "));
    let model_mtl = fs::read_to_string(dir.join("model.mtl")).unwrap();
    assert!(model_mtl.contains("map_Kd model_texture.png"));
    let retopo_obj = fs::read_to_string(dir.join("retopo.obj")).unwrap();
    assert!(retopo_obj.contains("\nvt "));
    assert!(retopo_obj.contains("mtllib retopo.mtl"));
    assert!(retopo_obj.contains("usemtl muslin_fabric_paint"));
    let quad_faces = retopo_obj
        .lines()
        .filter(|line| line.starts_with("f ") && line.split_whitespace().count() == 5)
        .count();
    assert!(quad_faces > 0, "retopo OBJ has no quad faces");
    let retopo_mtl = fs::read_to_string(dir.join("retopo.mtl")).unwrap();
    assert!(retopo_mtl.contains("map_Kd retopo_texture.png"));
    let png = fs::read(dir.join("texture.png")).unwrap();
    assert_eq!(&png[..8], &[0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A]);
    let glb = fs::read(dir.join("model.glb")).unwrap();
    assert_eq!(&glb[..4], b"glTF");
    let gltf = fs::read_to_string(dir.join("model.gltf")).unwrap();
    assert!(gltf.contains("\"baseColorTexture\""));
    assert!(gltf.contains("\"mimeType\":\"image/png\""));
    let fbx = fs::read_to_string(dir.join("model.fbx")).unwrap();
    assert!(fbx.contains("muslin_fabric_texture.png"));

    let steps = report["steps"].as_array().unwrap();
    let ids: Vec<&str> = steps
        .iter()
        .map(|step| step["id"].as_str().unwrap())
        .collect();
    assert_eq!(
        ids,
        vec!["input", "pattern", "sew", "simulate", "retopo", "uv", "texture", "export"]
    );
    assert_eq!(report["uv"]["overlap_free"], true);
    assert_eq!(report["uv"]["method"], "seam_aware");
    assert_eq!(report["retopo"]["quad_only"], true);
    assert_eq!(report["retopo"]["triangles"], 0);
    assert!(report["retopo"]["quads"].as_u64().unwrap() > 0);
    assert_eq!(report["retopo"]["target_edge_mm"], 30.0);
    assert!(report["retopo"]["mean_edge_mm"].as_f64().unwrap() > 0.0);
    assert!(report["texture"]["png_bytes"].as_u64().unwrap() > 100);
    assert_eq!(report["texture"]["width"], 128);
    assert!(report["texture"]["covered_fraction"].as_f64().unwrap() > 0.0);
    assert!(!report["outputs"].as_array().unwrap().is_empty());
    assert!(report["total_ms"].as_f64().unwrap() >= 0.0);
}

#[test]
fn generate_prompt_writes_full_textured_pipeline_outputs() {
    let dir = temp_dir("prompt");
    let out = dir.join("out");
    let out_str = out.to_str().unwrap();
    let stdout = run_ok(
        &dir,
        &[
            "generate",
            "t-shirt in denim",
            "--out-dir",
            out_str,
            "--steps",
            "8",
            "--spacing",
            "60",
            "--fit-iterations",
            "0",
            "--retopo-edge",
            "30",
            "--texture-pattern",
            "checks",
            "--texture-color",
            "aa3355",
            "--texture-accent",
            "f0e0c0",
            "--texture-size",
            "128",
            "--json",
        ],
    );
    let report: Value = serde_json::from_str(&stdout).expect("stdout is JSON report");
    assert_eq!(report["mode"], "prompt");
    assert_generated_outputs(&out, &report);
    assert_eq!(report["texture"]["pattern"], "checks");
    assert_eq!(report["texture"]["base_color"], "aa3355");
    assert_eq!(report["texture"]["accent_color"], "f0e0c0");
    assert!(!report["pieces"].as_array().unwrap().is_empty());
    assert!(report["fit_report"]["iterations"].as_array().unwrap().len() == 1);
    let report_file: Value =
        serde_json::from_str(&fs::read_to_string(out.join("report.json")).unwrap()).unwrap();
    assert_eq!(report_file["muslin_version"], report["muslin_version"]);
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn generate_command_defaults_are_textured_and_report_in_text() {
    let dir = temp_dir("defaults");
    let out = dir.join("out");
    let stdout = run_ok(
        &dir,
        &[
            "generate",
            "t-shirt in cotton",
            "--out-dir",
            out.to_str().unwrap(),
            "--steps",
            "8",
            "--spacing",
            "60",
            "--fit-iterations",
            "0",
            "--retopo-edge",
            "35",
            "--texture-pattern",
            "denim_twill",
            "--texture-size",
            "64",
        ],
    );
    assert!(stdout.contains("offline generation (prompt)"), "{stdout}");
    assert!(stdout.contains("Retopo:"), "{stdout}");
    assert!(stdout.contains("UV:"), "{stdout}");
    assert!(stdout.contains("model.fbx"), "{stdout}");
    assert!(out.join("model.obj").exists());
    let report: Value =
        serde_json::from_str(&fs::read_to_string(out.join("report.json")).unwrap()).unwrap();
    assert_eq!(report["texture"]["pattern"], "denim_twill");
    assert_eq!(report["retopo"]["target_edge_mm"], 35.0);
    assert_eq!(report["uv"]["overlap_free"], true);
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn generate_sketch_reads_front_and_back_sheet() {
    let dir = temp_dir("sketch");
    let svg = r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 600 500" width="600" height="500">
      <path d="M 100 40 L 220 40 L 260 460 L 60 460 Z"/>
      <path d="M 400 40 L 520 40 L 560 460 L 360 460 Z"/>
    </svg>"#;
    let sketch = dir.join("front-back.svg");
    fs::write(&sketch, svg).unwrap();
    let out = dir.join("out");
    let stdout = run_ok(
        &dir,
        &[
            "generate-sketch",
            sketch.to_str().unwrap(),
            "--out-dir",
            out.to_str().unwrap(),
            "--steps",
            "8",
            "--spacing",
            "60",
            "--fit-iterations",
            "0",
            "--retopo-edge",
            "30",
            "--texture-pattern",
            "stripes",
            "--texture-size",
            "128",
            "--target-mm",
            "400",
            "--json",
        ],
    );
    let report: Value = serde_json::from_str(&stdout).unwrap();
    assert_eq!(report["mode"], "sketch");
    let pieces: Vec<&str> = report["pieces"]
        .as_array()
        .unwrap()
        .iter()
        .map(|piece| piece.as_str().unwrap())
        .collect();
    assert_eq!(pieces, vec!["front", "back"]);
    assert_eq!(report["trace"]["front_back_sheet"], true);
    assert_eq!(report["trace"]["piece_count"], 2);
    assert!(report["sewing_plan"]["pairs"]
        .as_array()
        .map(|pairs| !pairs.is_empty())
        .unwrap_or(false));
    assert_generated_outputs(&out, &report);
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn generate_overwrite_guard_and_invalid_inputs_fail_clearly() {
    let dir = temp_dir("errors");
    let out = dir.join("out");
    let base = [
        "generate",
        "t-shirt in cotton",
        "--out-dir",
        out.to_str().unwrap(),
        "--steps",
        "6",
        "--spacing",
        "65",
        "--fit-iterations",
        "0",
        "--retopo-edge",
        "35",
        "--texture-size",
        "64",
    ];
    run_ok(&dir, &base);
    let err = run_err(&dir, &base);
    assert!(err.contains("refusing to overwrite"), "{err}");
    run_ok(&dir, &[base.as_ref(), &["--force"]].concat());

    let err = run_err(&dir, &["generate"]);
    assert!(err.contains("provide a garment prompt or --spec"), "{err}");
    let err = run_err(
        &dir,
        &[
            "generate",
            "--out-dir",
            dir.join("bad").to_str().unwrap(),
            "--texture-pattern",
            "plaid",
            "t-shirt in cotton",
        ],
    );
    assert!(err.contains("unknown fabric pattern"), "{err}");
    let err = run_err(
        &dir,
        &[
            "generate",
            "--out-dir",
            dir.join("bad").to_str().unwrap(),
            "--texture-color",
            "nope",
            "t-shirt in cotton",
        ],
    );
    assert!(err.contains("invalid --texture-color"), "{err}");
    let bad_sketch = dir.join("bad.txt");
    fs::write(&bad_sketch, "not a sketch").unwrap();
    let err = run_err(
        &dir,
        &[
            "generate-sketch",
            bad_sketch.to_str().unwrap(),
            "--out-dir",
            dir.join("bad-sketch").to_str().unwrap(),
        ],
    );
    assert!(err.contains("unsupported sketch format"), "{err}");
    let _ = fs::remove_dir_all(&dir);
}
