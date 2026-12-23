use muslin_core::{Pattern, SimulationResult};
use serde_json::{json, Value};
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};
use std::time::{SystemTime, UNIX_EPOCH};

fn without_mtllib(text: &str) -> String {
    text.lines()
        .filter(|line| !line.starts_with("mtllib "))
        .collect::<Vec<_>>()
        .join("\n")
}

fn temp_dir(tag: &str) -> PathBuf {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    let dir = std::env::temp_dir().join(format!("muslin-cli-{tag}-{}-{nanos}", std::process::id()));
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

#[test]
fn version_and_help_list_the_headless_tools() {
    let dir = temp_dir("help");
    let version = run_ok(&dir, &["--version"]);
    assert_eq!(
        version.trim(),
        format!("muslin {}", env!("CARGO_PKG_VERSION"))
    );
    let help = run_ok(&dir, &["--help"]);
    for needle in [
        "new",
        "open",
        "simulate",
        "export",
        "render",
        "render-3d",
        "add-piece",
        "set-point",
        "add-point",
        "remove-point",
        "remove-piece",
        "set-segment",
        "add-seam",
        "remove-seam",
        "add-internal-line",
        "remove-internal-line",
        "add-dart",
        "set-dart",
        "rotate-dart",
        "transfer-dart",
        "add-sewing",
        "set-sewing-timing",
        "set-layer",
        "add-tack",
        "add-pleat",
        "batch",
        "mcp",
    ] {
        assert!(help.contains(needle), "help is missing {needle}:\n{help}");
    }
    assert!(help.contains("muslin-editor"));
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn new_open_and_overwrite_protection_work() {
    let dir = temp_dir("new-open");
    let created = run_ok(&dir, &["new", "drape.muslin", "--name", "Test drape"]);
    assert!(created.contains("Created drape.muslin from template 'drape'"));
    assert!(created.contains("Pieces: 2"));
    let pattern = Pattern::load(&dir.join("drape.muslin")).unwrap();
    assert_eq!(pattern.name, "Test drape");
    assert_eq!(pattern.pieces.len(), 2);
    assert_eq!(pattern.sewing.len(), 1);
    assert_eq!(pattern.pins.len(), 2);

    // A second new must not overwrite silently.
    let err = run_err(&dir, &["new", "drape.muslin"]);
    assert!(err.contains("refusing to overwrite"), "{err}");
    let forced = run_ok(
        &dir,
        &["new", "drape.muslin", "--force", "--template", "panel"],
    );
    assert!(forced.contains("template 'panel'"));
    assert_eq!(
        Pattern::load(&dir.join("drape.muslin"))
            .unwrap()
            .pieces
            .len(),
        1
    );

    let open_text = run_ok(&dir, &["open", "drape.muslin"]);
    assert!(open_text.contains("Opened drape.muslin"));
    assert!(open_text.contains("Single-panel drape"));
    let open_json = run_ok(&dir, &["open", "drape.muslin", "--json"]);
    let summary: Value = serde_json::from_str(&open_json).unwrap();
    assert_eq!(summary["piece_count"], 1);
    assert_eq!(summary["seam_line_count"], 4);
    assert_eq!(summary["pin_count"], 1);
    assert_eq!(summary["units"], "mm");
    assert_eq!(summary["total_area_m2"], 0.12);

    let err = run_err(&dir, &["open", "missing.muslin"]);
    assert!(err.contains("error:"), "{err}");
    assert!(err.contains("missing.muslin"), "{err}");
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn simulate_export_and_render_form_a_complete_headless_pipeline() {
    let dir = temp_dir("pipeline");
    run_ok(&dir, &["new", "drape.muslin", "--name", "Pipeline drape"]);

    let sim_out = run_ok(
        &dir,
        &[
            "simulate",
            "drape.muslin",
            "--steps",
            "40",
            "--spacing",
            "40",
            "--substeps",
            "1",
            "--iterations",
            "6",
            "--save-result",
            "out/drape.sim.json",
            "--summary",
            "out/drape.summary.json",
            "--obj",
            "out/drape.obj",
            "--preview",
            "out/drape.svg",
        ],
    );
    assert!(sim_out.contains("Simulated 'Pipeline drape'"), "{sim_out}");
    assert!(sim_out.contains("Ground contact:"), "{sim_out}");
    assert!(sim_out.contains("Measured local time:"), "{sim_out}");

    let result_path = dir.join("out/drape.sim.json");
    let obj_path = dir.join("out/drape.obj");
    let svg_path = dir.join("out/drape.svg");
    let summary_path = dir.join("out/drape.summary.json");
    for path in [&result_path, &obj_path, &svg_path, &summary_path] {
        assert!(path.is_file(), "missing output {}", path.display());
    }

    let result = SimulationResult::load(&result_path).unwrap();
    assert_eq!(result.pattern_name, "Pipeline drape");
    assert_eq!(result.config.steps, 40);
    assert_eq!(result.config.spacing_mm, 40.0);
    assert_eq!(result.config.substeps, 1);
    assert_eq!(result.config.iterations, 6);
    assert_eq!(result.summary.step_count, 40);
    assert_eq!(result.summary.particle_count, result.positions_m.len());
    assert_eq!(result.summary.triangle_count, result.triangles.len());

    let summary: Value = serde_json::from_str(&fs::read_to_string(&summary_path).unwrap()).unwrap();
    assert_eq!(summary["muslin_version"], env!("CARGO_PKG_VERSION"));
    assert_eq!(summary["simulation"]["pattern_name"], "Pipeline drape");
    assert_eq!(summary["simulation"]["step_count"], 40);
    assert_eq!(summary["sewing"].as_array().unwrap().len(), 1);
    assert_eq!(summary["outputs"]["obj"], "out/drape.obj");
    assert_eq!(summary["outputs"]["result"], "out/drape.sim.json");
    assert_eq!(summary["outputs"]["preview"], "out/drape.svg");
    assert_eq!(summary["outputs"]["summary"], "out/drape.summary.json");
    assert!(summary["timings_ms"]["simulation"].as_f64().unwrap() >= 0.0);
    assert!(summary["timings_ms"]["total"].as_f64().unwrap() >= 0.0);

    let obj = fs::read_to_string(&obj_path).unwrap();
    assert!(obj.starts_with(&format!(
        "# Muslin {} cloth mesh\n",
        env!("CARGO_PKG_VERSION")
    )));
    assert!(obj.contains("o muslin_cloth"));
    assert!(obj.contains("g front"));
    assert!(obj.contains("g back"));
    assert_eq!(
        obj.lines().filter(|l| l.starts_with("v ")).count(),
        result.positions_m.len()
    );
    assert_eq!(
        obj.lines().filter(|l| l.starts_with("f ")).count(),
        result.triangles.len()
    );
    let svg = fs::read_to_string(&svg_path).unwrap();
    assert!(svg.starts_with("<svg "));
    assert!(svg.contains("Pipeline drape"));
    assert!(svg.contains(&format!(
        "SOFTWARE PREVIEW / v{}",
        env!("CARGO_PKG_VERSION")
    )));

    // Export and render from the saved result must reproduce the same files.
    let export_out = run_ok(
        &dir,
        &["export", "out/drape.sim.json", "--obj", "out/exported.obj"],
    );
    assert!(export_out.contains("Exported OBJ: out/exported.obj"));
    assert_eq!(
        without_mtllib(&fs::read_to_string(dir.join("out/exported.obj")).unwrap()),
        without_mtllib(&obj),
        "export from the saved result must match the direct OBJ output apart from the mtllib name"
    );
    assert!(dir.join("out/exported.mtl").is_file());
    assert!(fs::read_to_string(dir.join("out/exported.mtl"))
        .unwrap()
        .contains("newmtl fabric_"));

    let render_out = run_ok(
        &dir,
        &[
            "render",
            "out/drape.sim.json",
            "--svg",
            "out/rendered.svg",
            "--width",
            "1200",
            "--height",
            "800",
        ],
    );
    assert!(render_out.contains("Rendered SVG: out/rendered.svg"));
    assert_eq!(
        fs::read_to_string(dir.join("out/rendered.svg")).unwrap(),
        svg,
        "render from the saved result must match the direct preview"
    );

    // Invalid options fail with a readable error and a non-zero exit code.
    let err = run_err(&dir, &["simulate", "drape.muslin", "--steps", "0"]);
    assert!(err.contains("steps must be between"), "{err}");
    let err = run_err(
        &dir,
        &[
            "render",
            "out/drape.sim.json",
            "--svg",
            "out/bad.svg",
            "--width",
            "10",
        ],
    );
    assert!(err.contains("preview width"), "{err}");
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn repeated_cli_runs_produce_identical_result_files() {
    let dir = temp_dir("determinism");
    run_ok(&dir, &["new", "drape.muslin"]);
    for name in ["a.sim.json", "b.sim.json"] {
        run_ok(
            &dir,
            &[
                "simulate",
                "drape.muslin",
                "--steps",
                "30",
                "--spacing",
                "40",
                "--save-result",
                name,
            ],
        );
    }
    let a = fs::read_to_string(dir.join("a.sim.json")).unwrap();
    let b = fs::read_to_string(dir.join("b.sim.json")).unwrap();
    assert_eq!(a, b, "the same command must produce the same result file");
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn batch_script_runs_pattern_simulation_export_and_render() {
    let dir = temp_dir("batch");
    let script = dir.join("pipeline.muslin-batch");
    fs::write(
        &script,
        r#"
# Create, simulate, export, and render in one script.
new out/drape.muslin template=drape name="Batch drape"
status
open out/drape.muslin
save out/copied.muslin
simulate steps=30 spacing=40 substeps=1 iterations=4 save_result=out/drape.sim.json summary=out/drape.summary.json obj=out/drape.obj preview=out/drape.svg
export out/drape.sim.json out/exported.obj
render out/drape.sim.json out/rendered.svg width=640 height=420
status
"#,
    )
    .unwrap();
    let output = run_ok(&dir, &["batch", "pipeline.muslin-batch"]);
    assert!(output.contains("[3] Created out/drape.muslin"), "{output}");
    assert!(output.contains("Simulated 'Batch drape'"), "{output}");
    assert!(output.contains("Exported out/exported.obj"), "{output}");
    assert!(
        output.contains("Rendered out/rendered.svg (640 x 420"),
        "{output}"
    );
    assert!(
        output.contains("last simulation in this batch: 30 steps"),
        "{output}"
    );
    assert_eq!(
        Pattern::load(&dir.join("out/copied.muslin")).unwrap().name,
        "Batch drape"
    );
    assert!(dir.join("out/drape.sim.json").is_file());
    assert!(dir.join("out/drape.summary.json").is_file());
    assert!(dir.join("out/drape.svg").is_file());
    assert_eq!(
        without_mtllib(&fs::read_to_string(dir.join("out/drape.obj")).unwrap()),
        without_mtllib(&fs::read_to_string(dir.join("out/exported.obj")).unwrap())
    );
    let svg = fs::read_to_string(dir.join("out/rendered.svg")).unwrap();
    assert!(svg.contains("width=\"640\" height=\"420\""));
    assert!(svg.contains("Batch drape"));

    // The batch stops at the failing line with a useful error.
    let bad_script = dir.join("bad.muslin-batch");
    fs::write(
        &bad_script,
        "status\nsimulate steps=10\nopen never.muslin\n",
    )
    .unwrap();
    let err = run_err(&dir, &["batch", "bad.muslin-batch"]);
    assert!(err.contains("line 2: simulate"), "{err}");
    assert!(err.contains("no pattern is loaded"), "{err}");

    // Batch refuses to overwrite without force=true.
    fs::write(&script, "new out/drape.muslin\n").unwrap();
    let err = run_err(&dir, &["batch", "pipeline.muslin-batch"]);
    assert!(err.contains("refusing to overwrite"), "{err}");
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn mcp_subcommand_speaks_stdio_and_drives_the_core() {
    let dir = temp_dir("mcp");
    run_ok(&dir, &["new", "drape.muslin", "--name", "MCP stdio drape"]);

    let requests = [
        json!({
            "jsonrpc": "2.0", "id": 1, "method": "initialize",
            "params": { "protocolVersion": "2025-06-18", "capabilities": {}, "clientInfo": { "name": "cli-test", "version": "1.0" } }
        }),
        json!({ "jsonrpc": "2.0", "method": "notifications/initialized" }),
        json!({ "jsonrpc": "2.0", "id": 2, "method": "tools/list" }),
        json!({ "jsonrpc": "2.0", "id": 3, "method": "tools/call", "params": { "name": "get_pattern", "arguments": {} } }),
        json!({ "jsonrpc": "2.0", "id": 4, "method": "tools/call", "params": { "name": "run_simulation", "arguments": { "steps": 10, "spacing_mm": 50.0, "substeps": 1, "iterations": 4 } } }),
        json!({ "jsonrpc": "2.0", "id": 5, "method": "tools/call", "params": { "name": "export_obj", "arguments": { "path": "mcp-out.obj" } } }),
        json!({ "jsonrpc": "2.0", "id": 6, "method": "tools/call", "params": { "name": "get_state", "arguments": {} } }),
    ];
    let input = requests
        .iter()
        .map(|r| r.to_string())
        .collect::<Vec<_>>()
        .join("\n")
        + "\n";

    let mut child = Command::new(env!("CARGO_BIN_EXE_muslin"))
        .current_dir(&dir)
        .args(["mcp", "--load", "drape.muslin"])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("failed to spawn muslin mcp");
    child
        .stdin
        .take()
        .unwrap()
        .write_all(input.as_bytes())
        .unwrap();
    let output = child.wait_with_output().unwrap();
    assert!(
        output.status.success(),
        "muslin mcp failed\nstderr:\n{}",
        String::from_utf8_lossy(&output.stderr)
    );
    let stdout = String::from_utf8(output.stdout).unwrap();
    let responses: Vec<Value> = stdout
        .lines()
        .map(|line| serde_json::from_str(line).expect("each stdout line must be valid JSON"))
        .collect();
    assert_eq!(
        responses.len(),
        6,
        "notification must not get a response: {stdout}"
    );
    for (response, expected_id) in responses.iter().zip([1, 2, 3, 4, 5, 6]) {
        assert_eq!(response["id"], expected_id);
        assert_eq!(response["jsonrpc"], "2.0");
    }

    assert_eq!(responses[0]["result"]["serverInfo"]["name"], "muslin");
    assert_eq!(
        responses[0]["result"]["serverInfo"]["version"],
        env!("CARGO_PKG_VERSION")
    );
    assert_eq!(responses[0]["result"]["protocolVersion"], "2025-06-18");
    assert_eq!(
        responses[1]["result"]["tools"].as_array().unwrap().len(),
        64
    );

    let pattern_result = &responses[2]["result"];
    assert_eq!(pattern_result["isError"], false);
    assert_eq!(
        pattern_result["structuredContent"]["pattern"]["name"],
        "MCP stdio drape"
    );
    assert_eq!(
        pattern_result["structuredContent"]["pattern"]["pieces"]
            .as_array()
            .unwrap()
            .len(),
        2
    );
    assert_eq!(
        pattern_result["structuredContent"]["summary"]["sewing_count"],
        1
    );

    let sim_result = &responses[3]["result"];
    assert_eq!(sim_result["isError"], false, "{sim_result}");
    assert_eq!(sim_result["structuredContent"]["summary"]["step_count"], 10);
    assert_eq!(
        sim_result["structuredContent"]["pattern_name"],
        "MCP stdio drape"
    );

    let export_result = &responses[4]["result"];
    assert_eq!(export_result["isError"], false, "{export_result}");
    assert_eq!(export_result["structuredContent"]["format"], "obj");
    assert!(dir.join("mcp-out.obj").is_file());
    let obj = fs::read_to_string(dir.join("mcp-out.obj")).unwrap();
    assert!(obj.contains("o muslin_cloth"));
    assert!(obj.contains("g front"));
    assert!(obj.contains("g back"));

    let state = &responses[5]["result"]["structuredContent"];
    assert_eq!(state["pattern_loaded"], true);
    assert_eq!(state["simulation"]["available"], true);
    assert_eq!(state["simulation"]["stale"], false);
    assert_eq!(state["simulation"]["summary"]["step_count"], 10);

    // Missing preload file fails on startup, writing the error to stderr only.
    let out = run_in(&dir, &["mcp", "--load", "missing.muslin"]);
    assert!(!out.status.success());
    assert!(out.stdout.is_empty());
    let err = String::from_utf8(out.stderr).unwrap();
    assert!(err.contains("missing.muslin"), "{err}");
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn tshirt_edit_avatar_simulation_render3d_and_export_workflow() {
    let dir = temp_dir("tshirt");
    let created = run_ok(&dir, &["new", "tshirt.muslin", "--template", "tshirt"]);
    assert!(created.contains("template 'tshirt'"), "{created}");
    assert!(created.contains("Pieces: 4"), "{created}");
    assert!(created.contains("sewing: 10"), "{created}");

    run_ok(
        &dir,
        &[
            "add-piece",
            "tshirt.muslin",
            "--id",
            "pocket",
            "--name",
            "Pocket",
            "--width",
            "240",
            "--height",
            "140",
            "--x=-600",
            "--y",
            "0",
        ],
    );
    run_ok(
        &dir,
        &[
            "set-point",
            "tshirt.muslin",
            "--piece",
            "pocket",
            "--segment",
            "right",
            "--field",
            "to",
            "--x=-580",
            "--y",
            "140",
        ],
    );
    let added_point = run_ok(
        &dir,
        &[
            "add-point",
            "tshirt.muslin",
            "--piece",
            "pocket",
            "--segment",
            "bottom",
            "--t",
            "0.5",
        ],
    );
    assert!(added_point.contains("bottom_1"), "{added_point}");
    run_ok(
        &dir,
        &[
            "rename-piece",
            "tshirt.muslin",
            "--piece",
            "pocket",
            "--name",
            "Chest pocket",
        ],
    );
    run_ok(
        &dir,
        &[
            "add-internal-line",
            "tshirt.muslin",
            "--piece",
            "pocket",
            "--id",
            "d1",
            "--kind",
            "dart",
            "--x1=-540",
            "--y1",
            "20",
            "--x2=-540",
            "--y2",
            "240",
        ],
    );
    run_ok(
        &dir,
        &[
            "add-seam",
            "tshirt.muslin",
            "--piece",
            "pocket",
            "--id",
            "top2",
            "--segment",
            "top",
        ],
    );
    run_ok(
        &dir,
        &[
            "add-sewing",
            "tshirt.muslin",
            "--id",
            "pocket-sew",
            "--piece-a",
            "pocket",
            "--seam-a",
            "top2",
            "--piece-b",
            "front",
            "--seam-b",
            "side_left",
            "--reverse-b",
        ],
    );
    run_ok(
        &dir,
        &[
            "set-segment",
            "tshirt.muslin",
            "--piece",
            "pocket",
            "--segment",
            "top",
            "--kind",
            "cubic",
        ],
    );
    run_ok(
        &dir,
        &[
            "remove-point",
            "tshirt.muslin",
            "--piece",
            "pocket",
            "--segment",
            "bottom_1",
        ],
    );
    let pattern = Pattern::load(&dir.join("tshirt.muslin")).unwrap();
    assert_eq!(pattern.pieces.len(), 5);
    assert_eq!(pattern.sewing.len(), 11);
    let pocket = pattern.pieces.iter().find(|p| p.id == "pocket").unwrap();
    assert_eq!(pocket.name, "Chest pocket");
    assert!(pocket.seam_lines.iter().any(|s| s.id == "top2"));
    assert!(pocket.internal_lines.iter().any(|l| l.id == "d1"));

    run_ok(&dir, &["new", "clean.muslin", "--template", "tshirt"]);
    let sim_out = run_ok(
        &dir,
        &[
            "simulate",
            "clean.muslin",
            "--avatar",
            "--steps",
            "60",
            "--spacing",
            "30",
            "--substeps",
            "2",
            "--iterations",
            "10",
            "--save-result",
            "tshirt.sim.json",
            "--obj",
            "tshirt.obj",
        ],
    );
    assert!(
        sim_out.contains("Simulated 'T-shirt on avatar'"),
        "{sim_out}"
    );
    let result = SimulationResult::load(&dir.join("tshirt.sim.json")).unwrap();
    assert!(result.config.avatar);
    assert!(result.summary.particle_count > 100);
    assert!(
        result.summary.bounds_max_m.y > 1.2,
        "{:?}",
        result.summary.bounds_max_m
    );
    assert!(
        result.summary.stitch_gap_max_mm < 5.0,
        "{}",
        result.summary.stitch_gap_max_mm
    );

    let export_out = run_ok(
        &dir,
        &["export", "tshirt.sim.json", "--obj", "exported.obj"],
    );
    assert!(export_out.contains("Exported OBJ"), "{export_out}");
    assert_eq!(
        without_mtllib(&fs::read_to_string(dir.join("tshirt.obj")).unwrap()),
        without_mtllib(&fs::read_to_string(dir.join("exported.obj")).unwrap())
    );

    let output = run_in(
        &dir,
        &[
            "render-3d",
            "tshirt.sim.json",
            "--png",
            "tshirt.png",
            "--width",
            "320",
            "--height",
            "400",
            "--yaw",
            "20",
            "--pitch",
            "6",
        ],
    );
    if output.status.success() {
        let stdout = String::from_utf8_lossy(&output.stdout);
        assert!(stdout.contains("Rendered PNG: tshirt.png"), "{stdout}");
        let png = fs::read(dir.join("tshirt.png")).unwrap();
        assert_eq!(&png[..8], b"\x89PNG\r\n\x1a\n");
        assert!(png.len() > 5000);
    } else {
        let stderr = String::from_utf8_lossy(&output.stderr);
        assert!(
            stderr.contains("no graphics adapter") || stderr.contains("creating wgpu renderer"),
            "render-3d failed unexpectedly: {stderr}"
        );
    }
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn v03_solver_exports_edits_and_batch_upgrades_work() {
    let dir = temp_dir("v03");
    let created = run_ok(&dir, &["new", "layered.muslin", "--template", "layered"]);
    assert!(created.contains("template 'layered'"), "{created}");
    assert!(created.contains("Pieces: 8"), "{created}");
    assert!(created.contains("tacks: 4"), "{created}");
    assert!(created.contains("pleats: 6"), "{created}");
    let open_json = run_ok(&dir, &["open", "layered.muslin", "--json"]);
    let summary: Value = serde_json::from_str(&open_json).unwrap();
    assert_eq!(summary["piece_count"], 8);
    assert_eq!(summary["tack_count"], 4);
    assert_eq!(summary["pleat_count"], 6);

    let sim_out = run_ok(
        &dir,
        &[
            "simulate",
            "layered.muslin",
            "--avatar",
            "--steps",
            "20",
            "--spacing",
            "60",
            "--iterations",
            "6",
            "--fabric",
            "silk",
            "--wind-speed",
            "5",
            "--wind-direction",
            "1,0,0",
            "--wind-gust",
            "2",
            "--pressure",
            "20",
            "--pressure-pieces",
            "jacket_front,jacket_back",
            "--body-size",
            "m",
            "--body-pose",
            "a-pose",
            "--frames",
            "10",
            "--save-result",
            "out/layered.sim.json",
            "--summary",
            "out/layered.summary.json",
            "--obj",
            "out/layered.obj",
            "--obj-retopo",
            "out/layered.retopo.obj",
            "--gltf",
            "out/layered.gltf",
            "--glb",
            "out/layered.glb",
            "--obj-frames",
            "out/frames",
            "--animation-cache",
            "out/cache.json",
            "--preview",
            "out/layered.svg",
        ],
    );
    assert!(sim_out.contains("Physics: fabric Silk"), "{sim_out}");
    let report: Value =
        serde_json::from_str(&fs::read_to_string(dir.join("out/layered.summary.json")).unwrap())
            .unwrap();
    assert_eq!(report["simulation"]["tack_constraint_count"], 4);
    assert!(
        report["simulation"]["fold_constraint_count"]
            .as_u64()
            .unwrap()
            > 0
    );
    assert_eq!(report["simulation"]["pressure_pa"], 20.0);
    assert_eq!(report["simulation"]["wind_speed_m_s"], 5.0);
    assert_eq!(report["outputs"]["gltf"], "out/layered.gltf");
    assert_eq!(report["outputs"]["obj_frames"], "out/frames");

    let result = SimulationResult::load(&dir.join("out/layered.sim.json")).unwrap();
    assert!(!result.frames.is_empty());
    assert_eq!(result.config.fabric, muslin_core::FabricKind::Silk);
    assert_eq!(result.config.pressure_pieces.len(), 2);
    let glb = fs::read(dir.join("out/layered.glb")).unwrap();
    assert_eq!(&glb[..4], b"glTF");
    let gltf: Value =
        serde_json::from_str(&fs::read_to_string(dir.join("out/layered.gltf")).unwrap()).unwrap();
    assert!(gltf["animations"].is_array());
    let cache: Value =
        serde_json::from_str(&fs::read_to_string(dir.join("out/cache.json")).unwrap()).unwrap();
    assert_eq!(cache["format"], "muslin-animation-cache");
    assert_eq!(
        cache["frames"].as_array().unwrap().len(),
        result.frames.len()
    );
    assert!(dir.join("out/frames/cloth_0000.obj").is_file());
    let retopo = fs::read_to_string(dir.join("out/layered.retopo.obj")).unwrap();
    assert!(retopo.contains("vt "));
    assert!(retopo
        .lines()
        .any(|line| line.starts_with("f ") && line.split_whitespace().count() == 5));

    // Export all additional formats from the saved result.
    let export_out = run_ok(
        &dir,
        &[
            "export",
            "out/layered.sim.json",
            "--gltf",
            "out/exported.gltf",
            "--obj-retopo",
            "out/exported.retopo.obj",
            "--obj-frames-dir",
            "out/exported_frames",
            "--frame-prefix",
            "piece",
            "--animation-cache",
            "out/exported.cache.json",
        ],
    );
    assert!(export_out.contains("Exported 4 outputs"), "{export_out}");
    assert!(dir.join("out/exported.gltf").is_file());
    assert!(dir.join("out/exported_frames/piece_0000.obj").is_file());
    let err = run_err(&dir, &["export", "out/layered.sim.json"]);
    assert!(err.contains("export needs at least one output"), "{err}");

    // Pattern editing gaps from v0.2.0 are covered.
    let removed_piece = run_ok(
        &dir,
        &["remove-piece", "layered.muslin", "--piece", "collar_back"],
    );
    assert!(
        removed_piece.contains("Removed piece 'collar_back'"),
        "{removed_piece}"
    );
    let open_json = run_ok(&dir, &["open", "layered.muslin", "--json"]);
    let summary: Value = serde_json::from_str(&open_json).unwrap();
    assert_eq!(summary["piece_count"], 7);
    assert_eq!(summary["tack_count"], 3);
    assert_eq!(summary["sewing_count"], 10);
    let removed_line = run_ok(
        &dir,
        &[
            "remove-internal-line",
            "layered.muslin",
            "--piece",
            "shirt_front",
            "--line",
            "waist-dart",
        ],
    );
    assert!(
        removed_line.contains("Removed internal line"),
        "{removed_line}"
    );
    let layered_piece = run_ok(
        &dir,
        &[
            "set-layer",
            "layered.muslin",
            "--piece",
            "shirt_front",
            "--layer",
            "2",
        ],
    );
    assert!(layered_piece.contains("layer 2"), "{layered_piece}");
    let removed_pleat = run_ok(
        &dir,
        &[
            "remove-pleat",
            "layered.muslin",
            "--id",
            "skirt-front-pleat-1",
        ],
    );
    assert!(removed_pleat.contains("Removed pleat"), "{removed_pleat}");
    let added_pleat = run_ok(
        &dir,
        &[
            "add-pleat",
            "layered.muslin",
            "--id",
            "extra-pleat",
            "--piece",
            "skirt_front",
            "--start=-240,160",
            "--end=-240,360",
            "--width",
            "50",
            "--depth",
            "12",
        ],
    );
    assert!(
        added_pleat.contains("Added pleat 'extra-pleat'"),
        "{added_pleat}"
    );
    let added_tack = run_ok(
        &dir,
        &[
            "add-tack",
            "layered.muslin",
            "--id",
            "extra-tack",
            "--piece",
            "skirt_front",
            "--at=-240,300",
            "--target-piece",
            "shirt_front",
            "--target-point=-240,300",
        ],
    );
    assert!(
        added_tack.contains("Added tack 'extra-tack'"),
        "{added_tack}"
    );
    let removed_tack = run_ok(
        &dir,
        &["remove-tack", "layered.muslin", "--id", "extra-tack"],
    );
    assert!(removed_tack.contains("Removed tack"), "{removed_tack}");

    run_ok(&dir, &["new", "panel.muslin", "--template", "panel"]);
    run_ok(
        &dir,
        &[
            "add-seam",
            "panel.muslin",
            "--piece",
            "panel",
            "--id",
            "edge-a",
            "--segment",
            "left",
        ],
    );
    let removed_seam = run_ok(
        &dir,
        &[
            "remove-seam",
            "panel.muslin",
            "--piece",
            "panel",
            "--seam",
            "edge-a",
        ],
    );
    assert!(
        removed_seam.contains("Removed seam 'edge-a'"),
        "{removed_seam}"
    );

    // Batch supports avatar, layered physics, glTF export, and recognizes render3d.
    let script = dir.join("v03.batch");
    fs::write(
        &script,
        "new out/b_layered.muslin template=layered\nsimulate avatar=true steps=12 spacing=60 iterations=4 fabric=silk wind_speed=4 wind_direction=1,0,0 pressure=15 pressure_pieces=jacket_front,jacket_back body_size=s body_pose=t_pose frames=6 save_result=out/b.sim.json gltf=out/b.gltf\nstatus\nexport out/b.sim.json out/b.glb format=glb\n",
    )
    .unwrap();
    let batch_out = run_ok(&dir, &["batch", "v03.batch"]);
    assert!(batch_out.contains("Exported out/b.glb"), "{batch_out}");
    assert!(
        batch_out.contains("last simulation in this batch: 12 steps"),
        "{batch_out}"
    );
    assert_eq!(&fs::read(dir.join("out/b.glb")).unwrap()[..4], b"glTF");
    let b_report = SimulationResult::load(&dir.join("out/b.sim.json")).unwrap();
    assert_eq!(b_report.config.body_size, muslin_core::BodySize::Small);
    assert_eq!(b_report.config.body_pose, muslin_core::BodyPose::TPose);

    let bad_batch = dir.join("bad_render3d.batch");
    fs::write(
        &bad_batch,
        "render3d missing.sim.json out/bad.png width=256 height=256\n",
    )
    .unwrap();
    let err = run_err(&dir, &["batch", "bad_render3d.batch"]);
    assert!(err.contains("loading simulation result"), "{err}");
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn v04_design_prompt_sketch_and_full_pipeline_work() {
    let dir = temp_dir("v04-cli");
    let examples = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../examples");

    // Preview only: nothing saved.
    let preview = run_ok(&dir, &["design", "pleated midi skirt in denim"]);
    assert!(preview.contains("Understood:"), "{preview}");
    assert!(preview.contains("Sewing plan:"), "{preview}");
    assert!(preview.contains("Preview only"), "{preview}");
    assert!(!dir.join("design.muslin").exists());

    // Reject a prompt without a garment.
    let err = run_err(&dir, &["design", "make me something nice"]);
    assert!(err.contains("garment"), "{err}");

    // Accept a prompt draft and inspect the saved pattern.
    let accepted = run_ok(
        &dir,
        &[
            "design",
            "pleated midi skirt in denim",
            "-o",
            "skirt.muslin",
            "--accept",
        ],
    );
    assert!(
        accepted.contains("Accepted and saved validated pattern"),
        "{accepted}"
    );
    let opened = run_ok(&dir, &["open", "skirt.muslin", "--json"]);
    let summary: serde_json::Value = serde_json::from_str(&opened).unwrap();
    assert_eq!(summary["piece_count"], 2);
    assert_eq!(summary["sewing_count"], 2);
    assert_eq!(summary["pleat_count"], 8);
    assert!(summary["seam_line_count"].as_u64().unwrap() > 0);

    // JSON draft output is valid JSON and reports the parsed fields.
    let json_draft = run_ok(
        &dir,
        &[
            "design",
            "fitted sleeveless mini dress in black silk",
            "--json",
        ],
    );
    let draft: serde_json::Value = serde_json::from_str(&json_draft).unwrap();
    assert_eq!(draft["spec"]["garment"], "dress");
    assert_eq!(draft["spec"]["fit"], "fitted");
    assert_eq!(draft["spec"]["fabric"], "silk");
    assert_eq!(draft["spec"]["colour"], "black");
    assert_eq!(draft["spec"]["sleeves"], "sleeveless");
    assert_eq!(draft["validation"]["validated"], true);

    // Structured spec input.
    let spec_path = dir.join("spec.json");
    fs::write(
        &spec_path,
        r#"{"garment":"dress","length":"midi","fit":"aline","pleats":0,"fabric":"silk","colour":"ivory","ease_mm":110.0,"length_scale":1.0,"sleeves":"short","neckline":"v_neck","collar":"none"}"#,
    )
    .unwrap();
    let spec_out = run_ok(
        &dir,
        &[
            "design",
            "--spec",
            "spec.json",
            "-o",
            "spec.muslin",
            "--accept",
        ],
    );
    assert!(spec_out.contains("Accepted and saved"), "{spec_out}");
    let example_spec = examples.join("pleated-skirt.spec.json");
    let example_out = run_ok(
        &dir,
        &[
            "design",
            "--spec",
            example_spec.to_string_lossy().as_ref(),
            "--json",
        ],
    );
    let example_draft: serde_json::Value = serde_json::from_str(&example_out).unwrap();
    assert_eq!(example_draft["spec"]["garment"], "skirt");
    assert_eq!(example_draft["spec"]["fit"], "pleated");
    assert_eq!(example_draft["spec"]["pleats"], 8);
    assert_eq!(example_draft["spec"]["fabric"], "denim");
    assert_eq!(
        example_draft["pattern"]["pleats"].as_array().unwrap().len(),
        8
    );
    assert_eq!(example_draft["validation"]["validated"], true);

    // Sewing proposal preview and apply on a template pattern with no sewing.
    run_ok(&dir, &["new", "tshirt.muslin", "--template", "tshirt"]);
    let plan = run_ok(&dir, &["sewing-proposal", "tshirt.muslin", "--json"]);
    let plan_json: serde_json::Value = serde_json::from_str(&plan).unwrap();
    assert!(plan_json["pairs"].is_array());
    assert!(plan_json["mismatches"].is_array());
    let plan_preview = run_ok(&dir, &["sewing-proposal", "tshirt.muslin"]);
    assert!(
        plan_preview.contains("Sewing proposal") || plan_preview.contains("sewing"),
        "{plan_preview}"
    );
    let skirt_plan = run_ok(
        &dir,
        &[
            "sewing-proposal",
            "skirt.muslin",
            "--json",
            "--report",
            "plan.json",
        ],
    );
    let skirt_json: serde_json::Value = serde_json::from_str(&skirt_plan).unwrap();
    assert_eq!(skirt_json["pairs"].as_array().unwrap().len(), 2);
    assert!(dir.join("plan.json").exists());

    // Sketch tracing from SVG and PNG samples.
    let sketch_png = examples.join("sketch-dress.png");
    let sketch_svg = examples.join("sketch-dress.svg");
    let sketch_preview = run_ok(&dir, &["sketch", sketch_png.to_string_lossy().as_ref()]);
    assert!(sketch_preview.contains("Preview only"), "{sketch_preview}");
    let traced = run_ok(
        &dir,
        &[
            "sketch",
            sketch_png.to_string_lossy().as_ref(),
            "-o",
            "sketch-png.muslin",
            "--accept",
        ],
    );
    assert!(
        traced.contains("Accepted and saved validated sketch pattern"),
        "{traced}"
    );
    let traced_summary = run_ok(&dir, &["open", "sketch-png.muslin", "--json"]);
    let traced_json: serde_json::Value = serde_json::from_str(&traced_summary).unwrap();
    assert_eq!(traced_json["piece_count"], 2);
    assert_eq!(traced_json["sewing_count"], 2);
    assert_eq!(traced_json["piece_count"], 2);
    run_ok(
        &dir,
        &[
            "design",
            "--sketch",
            sketch_svg.to_string_lossy().as_ref(),
            "-o",
            "sketch-svg.muslin",
            "--accept",
        ],
    );

    // One-command flow: without --accept prints a preview and writes nothing.
    let flow_preview = run_ok(
        &dir,
        &[
            "design-to-mesh",
            "pleated midi skirt in denim",
            "--out-dir",
            "flow-preview",
        ],
    );
    assert!(flow_preview.contains("Preview only"), "{flow_preview}");
    assert!(!dir.join("flow-preview").exists());

    // Full prompt flow with fast settings.
    let flow = run_ok(
        &dir,
        &[
            "design-to-mesh",
            "pleated midi skirt in denim",
            "--out-dir",
            "flow",
            "--accept",
            "--steps",
            "6",
            "--spacing",
            "90",
            "--substeps",
            "1",
            "--solver-iterations",
            "2",
            "--fit-iterations",
            "1",
        ],
    );
    assert!(flow.contains("Iteration 0 (baseline)"), "{flow}");
    assert!(flow.contains("Iteration 1"), "{flow}");
    assert!(flow.contains("Selected iteration"), "{flow}");
    for name in [
        "pattern.muslin",
        "result.json",
        "report.json",
        "preview.svg",
        "mesh.obj",
        "mesh-retopo.obj",
        "mesh.gltf",
        "mesh.glb",
    ] {
        let path = dir.join("flow").join(name);
        assert!(path.exists(), "missing {}", path.display());
        assert!(
            fs::metadata(&path).unwrap().len() > 100,
            "small {}",
            path.display()
        );
    }
    let report: serde_json::Value =
        serde_json::from_str(&fs::read_to_string(dir.join("flow/report.json")).unwrap()).unwrap();
    assert_eq!(report["muslin_version"], env!("CARGO_PKG_VERSION"));
    assert_eq!(report["source"]["kind"], "prompt");
    assert_eq!(
        report["fit_report"]["iterations"].as_array().unwrap().len(),
        2
    );
    assert!(report["fit_report"]["iterations"][1]["adjustment"]["reason"].is_string());
    assert!(
        report["fit_report"]["iterations"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|i| i["selected_as_best"] == true)
            .count()
            == 1
    );
    assert!(report["simulation"]["particle_count"].as_u64().unwrap() > 0);
    assert!(report["outputs"].as_array().unwrap().len() >= 7);
    assert_eq!(&fs::read(dir.join("flow/mesh.glb")).unwrap()[..4], b"glTF");
    let gltf: serde_json::Value =
        serde_json::from_str(&fs::read_to_string(dir.join("flow/mesh.gltf")).unwrap()).unwrap();
    assert!(gltf["meshes"][0]["primitives"][0]["attributes"]["TEXCOORD_0"].is_number());
    assert!(fs::read_to_string(dir.join("flow/mesh-retopo.obj"))
        .unwrap()
        .contains("vt "));
    assert!(fs::read_to_string(dir.join("flow/mesh.obj"))
        .unwrap()
        .starts_with(&format!(
            "# Muslin {} cloth mesh",
            env!("CARGO_PKG_VERSION")
        )));
    let saved = run_ok(&dir, &["open", "flow/pattern.muslin", "--json"]);
    let saved_json: serde_json::Value = serde_json::from_str(&saved).unwrap();
    assert_eq!(saved_json["piece_count"], 2);

    // Overwrite protection in the output directory.
    let err = run_err(
        &dir,
        &[
            "design-to-mesh",
            "pleated midi skirt in denim",
            "--out-dir",
            "flow",
            "--accept",
            "--steps",
            "4",
            "--spacing",
            "95",
            "--substeps",
            "1",
            "--solver-iterations",
            "2",
            "--fit-iterations",
            "0",
        ],
    );
    assert!(err.contains("refusing to overwrite"), "{err}");

    // Full sketch flow from the SVG sample.
    let sketch_flow = run_ok(
        &dir,
        &[
            "design-to-mesh",
            "--sketch",
            sketch_svg.to_string_lossy().as_ref(),
            "--out-dir",
            "flow-sketch",
            "--accept",
            "--steps",
            "5",
            "--spacing",
            "95",
            "--substeps",
            "1",
            "--solver-iterations",
            "2",
            "--fit-iterations",
            "1",
        ],
    );
    assert!(sketch_flow.contains("Selected iteration"), "{sketch_flow}");
    let sketch_report: serde_json::Value =
        serde_json::from_str(&fs::read_to_string(dir.join("flow-sketch/report.json")).unwrap())
            .unwrap();
    assert_eq!(sketch_report["source"]["kind"], "sketch");
    assert_eq!(sketch_report["source"]["format"], "svg");
    assert!(
        sketch_report["fit_report"]["iterations"]
            .as_array()
            .unwrap()
            .len()
            == 2
    );
    assert!(dir.join("flow-sketch/mesh.glb").exists());
    assert!(dir.join("flow-sketch/mesh-retopo.obj").exists());

    // Full structured spec flow.
    let spec_flow = run_ok(
        &dir,
        &[
            "design-to-mesh",
            "--spec",
            "spec.json",
            "--out-dir",
            "flow-spec",
            "--accept",
            "--steps",
            "5",
            "--spacing",
            "95",
            "--substeps",
            "1",
            "--solver-iterations",
            "2",
            "--fit-iterations",
            "0",
        ],
    );
    assert!(spec_flow.contains("Selected iteration"), "{spec_flow}");
    let spec_report: serde_json::Value =
        serde_json::from_str(&fs::read_to_string(dir.join("flow-spec/report.json")).unwrap())
            .unwrap();
    assert_eq!(spec_report["source"]["kind"], "spec");
    assert_eq!(
        spec_report["fit_report"]["iterations"]
            .as_array()
            .unwrap()
            .len(),
        1
    );
    assert!(dir.join("flow-spec/mesh.glb").exists());
}

#[test]
fn v05_custom_avatar_fabric_pressure_solver_and_regression_work() {
    let dir = temp_dir("v05");
    run_ok(&dir, &["new", "tshirt.muslin"]);
    let out = run_ok(
        &dir,
        &[
            "simulate",
            "tshirt.muslin",
            "--avatar",
            "--steps",
            "8",
            "--spacing",
            "55",
            "--substeps",
            "1",
            "--iterations",
            "4",
            "--height-cm",
            "180",
            "--chest-cm",
            "102",
            "--waist-cm",
            "86",
            "--hip-cm",
            "105",
            "--pose-blend",
            "a-pose:t-pose:0.5",
            "--piece-fabric",
            "front=silk",
            "--pressure",
            "240",
            "--pressure-mode",
            "implicit",
            "--solver",
            "xpbd",
            "--save-result",
            "out/result.json",
            "--summary",
            "out/summary.json",
        ],
    );
    assert!(out.contains("Simulated"), "unexpected output: {out}");
    let result: Value =
        serde_json::from_str(&fs::read_to_string(dir.join("out/result.json")).unwrap()).unwrap();
    assert_eq!(result["config"]["avatar_measurements"]["height_cm"], 180.0);
    assert_eq!(result["config"]["avatar_measurements"]["chest_cm"], 102.0);
    assert_eq!(result["config"]["avatar_measurements"]["waist_cm"], 86.0);
    assert_eq!(result["config"]["avatar_measurements"]["hip_cm"], 105.0);
    assert_eq!(result["config"]["pose_blend"]["from"], "a_pose");
    assert_eq!(result["config"]["pose_blend"]["to"], "t_pose");
    assert_eq!(result["config"]["pose_blend"]["t"], 0.5);
    assert_eq!(result["config"]["piece_fabrics"]["front"], "silk");
    assert_eq!(result["config"]["pressure_mode"], "implicit");
    assert_eq!(result["config"]["solver"], "xpbd");
    assert_eq!(result["summary"]["pressure_mode"], "implicit");
    assert_eq!(result["summary"]["solver"], "xpbd");
    assert!(result["positions_m"].as_array().unwrap().iter().all(|p| {
        p.as_array().is_some_and(|a| {
            a.len() == 3 && a.iter().all(|v| v.as_f64().is_some_and(f64::is_finite))
        })
    }));

    let err = run_err(
        &dir,
        &[
            "simulate",
            "tshirt.muslin",
            "--steps",
            "4",
            "--piece-fabric",
            "missing=silk",
        ],
    );
    assert!(err.contains("missing"), "{err}");
    let err = run_err(
        &dir,
        &[
            "simulate",
            "tshirt.muslin",
            "--steps",
            "4",
            "--pose-blend",
            "a-pose:t-pose:2.0",
        ],
    );
    assert!(
        err.contains("pose_blend") || err.contains("t must"),
        "{err}"
    );

    fs::create_dir_all(dir.join("scenes")).unwrap();
    let scene = json!({
        "name": "cli_regression_scene",
        "description": "CLI regression determinism check",
        "pattern": "../tshirt.muslin",
        "config": {
            "avatar": false,
            "steps": 4,
            "spacing_mm": 55.0,
            "substeps": 1,
            "iterations": 4
        }
    });
    fs::write(dir.join("scenes/one.json"), scene.to_string()).unwrap();
    let out = run_ok(
        &dir,
        &[
            "regression",
            "--dir",
            "scenes",
            "--runs",
            "2",
            "--out",
            "regression.json",
        ],
    );
    assert!(
        out.contains("All deterministic: true | All stable: true"),
        "unexpected regression output: {out}"
    );
    let report: Value =
        serde_json::from_str(&fs::read_to_string(dir.join("regression.json")).unwrap()).unwrap();
    assert_eq!(report["schema_version"], 1);
    assert_eq!(report["muslin_version"], env!("CARGO_PKG_VERSION"));
    assert_eq!(report["all_deterministic"], true);
    assert_eq!(report["all_stable"], true);
    assert_eq!(report["scenes"][0]["deterministic"], true);
    assert_eq!(report["scenes"][0]["stable"], true);
    assert_eq!(
        report["scenes"][0]["run_hashes"][0],
        report["scenes"][0]["run_hashes"][1]
    );
    assert_eq!(report["scenes"][0]["hash"].as_str().unwrap().len(), 16);
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn v06_studio_render_options_and_turntable_work() {
    let dir = temp_dir("v06studio");
    run_ok(&dir, &["new", "tshirt.muslin", "--template", "tshirt"]);
    run_ok(
        &dir,
        &[
            "simulate",
            "tshirt.muslin",
            "--avatar",
            "--steps",
            "8",
            "--spacing",
            "55",
            "--substeps",
            "1",
            "--iterations",
            "4",
            "--save-result",
            "result.json",
        ],
    );
    let output = run_in(
        &dir,
        &[
            "render-3d",
            "result.json",
            "--png",
            "studio.png",
            "--width",
            "240",
            "--height",
            "300",
            "--camera-preset",
            "front",
            "--ortho",
            "--fit",
            "--lighting",
            "dusk",
            "--background",
            "clean",
            "--floor-style",
            "plain",
            "--fabric",
            "denim",
            "--overlay",
            "all",
            "--selected-piece",
            "0",
        ],
    );
    if output.status.success() {
        let stdout = String::from_utf8_lossy(&output.stdout);
        assert!(stdout.contains("Rendered PNG: studio.png"), "{stdout}");
        let png = fs::read(dir.join("studio.png")).unwrap();
        assert_eq!(&png[..8], b"\x89PNG\r\n\x1a\n");
        assert!(png.len() > 2000);
    } else {
        let stderr = String::from_utf8_lossy(&output.stderr);
        assert!(
            stderr.contains("no graphics adapter") || stderr.contains("creating wgpu renderer"),
            "render-3d studio failed unexpectedly: {stderr}"
        );
    }
    let output = run_in(
        &dir,
        &[
            "render-3d",
            "result.json",
            "--png",
            "first.png",
            "--width",
            "160",
            "--height",
            "200",
            "--turntable",
            "3",
            "--turntable-dir",
            "frames",
            "--turntable-prefix",
            "turn",
        ],
    );
    if output.status.success() {
        let stdout = String::from_utf8_lossy(&output.stdout);
        assert!(stdout.contains("3 turntable frames"), "{stdout}");
        for index in 0..3 {
            let path = dir.join(format!("frames/turn_{index:03}.png"));
            assert!(path.exists(), "missing {}", path.display());
        }
        assert!(dir.join("first.png").exists());
    } else {
        let stderr = String::from_utf8_lossy(&output.stderr);
        assert!(
            stderr.contains("no graphics adapter") || stderr.contains("creating wgpu renderer"),
            "render-3d turntable failed unexpectedly: {stderr}"
        );
    }
    let err = run_err(
        &dir,
        &[
            "render-3d",
            "result.json",
            "--png",
            "bad.png",
            "--camera-preset",
            "nope",
        ],
    );
    assert!(
        err.contains("camera-preset") || err.contains("invalid value"),
        "{err}"
    );
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn v07_fbx_seam_uv_decimate_materials_and_mesh_import_round_trip() {
    let dir = temp_dir("v07-mesh");
    run_ok(&dir, &["new", "drape.muslin"]);
    let sim = run_ok(
        &dir,
        &[
            "simulate",
            "drape.muslin",
            "--steps",
            "8",
            "--spacing",
            "60",
            "--fabric",
            "denim",
            "--uv-mode",
            "seam-aware",
            "--decimate",
            "24",
            "--save-result",
            "drape.sim.json",
            "--obj",
            "drape.obj",
            "--obj-retopo",
            "drape.retopo.obj",
            "--fbx",
            "drape.fbx",
            "--gltf",
            "drape.gltf",
            "--glb",
            "drape.glb",
        ],
    );
    assert!(sim.contains("Simulated 'Two-panel drape'"), "{sim}");
    let fbx = fs::read_to_string(dir.join("drape.fbx")).unwrap();
    assert!(fbx.starts_with("; FBX 7.4.0 project file"));
    assert!(fbx.contains("Geometry::front"));
    assert!(fbx.contains("LayerElementUV"));
    assert!(fbx.contains("Material::fabric_denim"));
    let obj = fs::read_to_string(dir.join("drape.obj")).unwrap();
    assert!(obj.contains("# uv method: seam_aware"));
    assert!(obj.contains("vt "));
    assert!(obj.contains("usemtl fabric_denim"));
    let gltf: Value =
        serde_json::from_str(&fs::read_to_string(dir.join("drape.gltf")).unwrap()).unwrap();
    assert!(
        gltf.get("animations").is_none(),
        "decimated export is static"
    );
    assert!(!gltf["materials"].as_array().unwrap().is_empty());
    assert_eq!(
        gltf["materials"][0]["pbrMetallicRoughness"]["metallicFactor"],
        0.0
    );
    assert!(gltf["materials"][0]["extensions"]["KHR_materials_sheen"].is_object());
    assert_eq!(gltf["extensionsUsed"][0], "KHR_materials_sheen");

    let imported_json = run_ok(
        &dir,
        &[
            "import-mesh",
            "drape.fbx",
            "--output",
            "imported.json",
            "--json",
        ],
    );
    let summary: Value = serde_json::from_str(&imported_json).unwrap();
    assert_eq!(summary["source_format"], "fbx_ascii");
    assert_eq!(summary["output_format"], "json");
    assert!(summary["triangles"].as_u64().unwrap() > 0);
    assert!(
        summary["uvs"].as_bool().unwrap(),
        "FBX import must keep UVs"
    );
    assert!(summary["materials"]
        .as_array()
        .unwrap()
        .iter()
        .any(|m| m == "fabric_denim"));
    assert!(dir.join("imported.json").is_file());

    let converted = run_ok(
        &dir,
        &["import-mesh", "drape.obj", "--output", "from-obj.fbx"],
    );
    assert!(converted.contains("Imported drape.obj"));
    assert!(fs::read_to_string(dir.join("from-obj.fbx"))
        .unwrap()
        .contains("FBXVersion: 7400"));
    let round = run_ok(
        &dir,
        &["import-mesh", "from-obj.fbx", "--output", "round.obj"],
    );
    assert!(round.contains("wrote obj"));
    assert!(fs::read_to_string(dir.join("round.obj"))
        .unwrap()
        .contains("usemtl fabric_denim"));

    let err = run_err(
        &dir,
        &[
            "simulate",
            "drape.muslin",
            "--steps",
            "2",
            "--remesh",
            "uniform",
        ],
    );
    assert!(err.contains("uniform remesh needs"), "{err}");
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn v10_core_loop_without_json_edits_works() {
    let dir = temp_dir("v10-core-loop");
    let lib = dir.join("library");
    let lib_str = lib.display().to_string();

    // 1. Start from a built-in template and edit curves, points, seams, internal lines,
    //    pieces, layers, tacks, pleats, and sewing through CLI commands only.
    run_ok(
        &dir,
        &[
            "new",
            "tshirt.muslin",
            "--template",
            "tshirt",
            "--name",
            "Core loop tee",
        ],
    );
    run_ok(
        &dir,
        &[
            "set-segment",
            "tshirt.muslin",
            "--piece",
            "front",
            "--segment",
            "bottom",
            "--kind",
            "cubic",
        ],
    );
    run_ok(
        &dir,
        &[
            "set-point",
            "tshirt.muslin",
            "--piece",
            "front",
            "--segment",
            "bottom",
            "--field",
            "c1",
            "--x=-320",
            "--y",
            "40",
        ],
    );
    run_ok(
        &dir,
        &[
            "set-point",
            "tshirt.muslin",
            "--piece",
            "front",
            "--segment",
            "bottom",
            "--field",
            "c2",
            "--x=-160",
            "--y",
            "40",
        ],
    );
    let added = run_ok(
        &dir,
        &[
            "add-point",
            "tshirt.muslin",
            "--piece",
            "front",
            "--segment",
            "side_right",
            "--t",
            "0.5",
        ],
    );
    assert!(added.contains("side_right_1"), "{added}");
    run_ok(
        &dir,
        &[
            "remove-point",
            "tshirt.muslin",
            "--piece",
            "front",
            "--segment",
            "side_right_1",
        ],
    );
    run_ok(
        &dir,
        &[
            "add-internal-line",
            "tshirt.muslin",
            "--piece",
            "front",
            "--id",
            "chest-guide",
            "--x1=-400",
            "--y1",
            "300",
            "--x2=-80",
            "--y2",
            "300",
            "--kind",
            "guide",
        ],
    );
    run_ok(
        &dir,
        &[
            "remove-internal-line",
            "tshirt.muslin",
            "--piece",
            "front",
            "--line",
            "chest-guide",
        ],
    );
    run_ok(
        &dir,
        &[
            "add-seam",
            "tshirt.muslin",
            "--piece",
            "front",
            "--id",
            "bottom-seam",
            "--segment",
            "bottom",
        ],
    );
    run_ok(
        &dir,
        &[
            "remove-seam",
            "tshirt.muslin",
            "--piece",
            "front",
            "--seam",
            "bottom-seam",
        ],
    );
    run_ok(
        &dir,
        &[
            "add-piece",
            "tshirt.muslin",
            "--id",
            "pocket",
            "--name",
            "Chest pocket",
            "--width",
            "240",
            "--height",
            "140",
            "--x=-700",
            "--y",
            "0",
        ],
    );
    run_ok(
        &dir,
        &[
            "set-layer",
            "tshirt.muslin",
            "--piece",
            "pocket",
            "--layer",
            "1",
        ],
    );
    run_ok(
        &dir,
        &[
            "add-tack",
            "tshirt.muslin",
            "--id",
            "pocket-tack",
            "--piece",
            "pocket",
            "--at=-640,70",
            "--target-piece",
            "front",
            "--target-point=-640,70",
        ],
    );
    run_ok(
        &dir,
        &["remove-tack", "tshirt.muslin", "--id", "pocket-tack"],
    );
    run_ok(
        &dir,
        &["remove-piece", "tshirt.muslin", "--piece", "pocket"],
    );
    run_ok(
        &dir,
        &[
            "add-pleat",
            "tshirt.muslin",
            "--id",
            "test-pleat",
            "--piece",
            "front",
            "--start=-400,100",
            "--end=-400,300",
            "--width",
            "40",
            "--depth",
            "10",
        ],
    );
    run_ok(
        &dir,
        &["remove-pleat", "tshirt.muslin", "--id", "test-pleat"],
    );
    run_ok(
        &dir,
        &[
            "add-sewing",
            "tshirt.muslin",
            "--id",
            "extra",
            "--piece-a",
            "front",
            "--seam-a",
            "shoulder_right",
            "--piece-b",
            "back",
            "--seam-b",
            "shoulder_right",
        ],
    );
    run_ok(&dir, &["remove-sewing", "tshirt.muslin", "--id", "extra"]);
    let valid = run_ok(&dir, &["validate", "tshirt.muslin"]);
    assert!(valid.contains("Valid pattern"), "{valid}");

    // 2. Save to the pattern library and open it again.
    let saved = run_ok(
        &dir,
        &[
            "library",
            "save",
            "tshirt.muslin",
            "--dir",
            &lib_str,
            "--name",
            "Core loop tee",
        ],
    );
    assert!(
        saved.contains("Saved library pattern 'Core loop tee'"),
        "{saved}"
    );
    let listed = run_ok(&dir, &["library", "list", "--dir", &lib_str, "--json"]);
    let entries: Value = serde_json::from_str(&listed).unwrap();
    assert_eq!(entries.as_array().unwrap().len(), 1);
    assert_eq!(entries[0]["file"], "core-loop-tee");
    assert_eq!(entries[0]["piece_count"], 4);
    let opened = run_ok(
        &dir,
        &[
            "library",
            "open",
            "Core loop tee",
            "--dir",
            &lib_str,
            "--output",
            "reopened.muslin",
        ],
    );
    assert!(
        opened.contains("Opened library pattern 'Core loop tee'"),
        "{opened}"
    );
    assert!(dir.join("reopened.muslin").is_file());

    // 3. Choose avatar measurements and pose, simulate, review fit, export.
    let sim = run_ok(
        &dir,
        &[
            "simulate",
            "reopened.muslin",
            "--avatar",
            "--steps",
            "20",
            "--spacing",
            "60",
            "--substeps",
            "1",
            "--iterations",
            "6",
            "--body-size",
            "m",
            "--body-pose",
            "a-pose",
            "--height-cm",
            "172",
            "--chest-cm",
            "92",
            "--waist-cm",
            "74",
            "--hip-cm",
            "98",
            "--pose-blend",
            "a-pose:t-pose:0.2",
            "--piece-fabric",
            "front=denim",
            "--piece-fabric",
            "back=knit-jersey",
            "--pressure",
            "10",
            "--pressure-mode",
            "implicit",
            "--solver",
            "pbd",
            "--fabric",
            "cotton-poplin",
            "--save-result",
            "core.sim.json",
            "--obj",
            "core.obj",
            "--fbx",
            "core.fbx",
            "--glb",
            "core.glb",
            "--mesh-report",
            "core.report.json",
            "--preview",
            "core.svg",
        ],
    );
    assert!(sim.contains("Simulated 'Core loop tee'"), "{sim}");
    for file in [
        "core.sim.json",
        "core.obj",
        "core.fbx",
        "core.glb",
        "core.report.json",
        "core.svg",
    ] {
        assert!(dir.join(file).is_file(), "missing {file}");
    }
    let sim_json: Value =
        serde_json::from_str(&fs::read_to_string(dir.join("core.sim.json")).unwrap()).unwrap();
    assert_eq!(
        sim_json["config"]["avatar_measurements"]["height_cm"],
        172.0
    );
    assert_eq!(sim_json["config"]["avatar_measurements"]["chest_cm"], 92.0);
    assert_eq!(sim_json["config"]["avatar_measurements"]["waist_cm"], 74.0);
    assert_eq!(sim_json["config"]["avatar_measurements"]["hip_cm"], 98.0);
    assert_eq!(sim_json["config"]["pose_blend"]["t"], 0.2);
    assert_eq!(sim_json["config"]["piece_fabrics"]["front"], "denim");
    assert_eq!(sim_json["config"]["piece_fabrics"]["back"], "knit_jersey");
    assert_eq!(sim_json["config"]["pressure_mode"], "implicit");
    assert_eq!(sim_json["config"]["solver"], "pbd");
    let report: Value =
        serde_json::from_str(&fs::read_to_string(dir.join("core.report.json")).unwrap()).unwrap();
    assert_eq!(report["uv_shelf"]["method"], "shelf");
    assert_eq!(report["uv"]["method"], "seam_aware");
    assert!(
        report["uv"]["stats"]["stretch_error_mean"]
            .as_f64()
            .unwrap()
            >= 0.0
    );
    assert!(report["mesh"]["source_triangles"].as_u64().unwrap() > 0);
    let fbx = fs::read_to_string(dir.join("core.fbx")).unwrap();
    assert!(
        fbx.contains("Material::fabric_denim"),
        "per-piece fabric material in FBX"
    );
    assert!(
        fbx.contains("Material::fabric_knit_jersey"),
        "per-piece fabric material in FBX"
    );

    // 4. Retopology and decimation from the saved result.
    let dec = run_ok(
        &dir,
        &[
            "export",
            "core.sim.json",
            "--obj-retopo",
            "core.retopo.obj",
            "--decimate",
            "150",
            "--mesh-report",
            "core-dec.report.json",
        ],
    );
    assert!(dec.contains("Exported"), "{dec}");
    let dec_report: Value =
        serde_json::from_str(&fs::read_to_string(dir.join("core-dec.report.json")).unwrap())
            .unwrap();
    let out_tris = dec_report["mesh"]["output_triangles"].as_u64().unwrap();
    assert!(
        out_tris > 0 && out_tris <= 150,
        "decimated triangles: {out_tris}"
    );

    // 5. Render the 3D studio view and a software preview.
    let render = run_ok(
        &dir,
        &[
            "render-3d",
            "core.sim.json",
            "--png",
            "core.png",
            "--width",
            "320",
            "--height",
            "400",
            "--camera-preset",
            "three-quarter",
            "--fabric",
            "denim",
            "--lighting",
            "studio",
            "--background",
            "clean",
        ],
    );
    assert!(render.contains("Rendered"), "{render}");
    assert!(dir.join("core.png").is_file());

    // 6. The same loop through a batch script, including batch avatar and render3d parity.
    let script = format!(
        "open tshirt.muslin\n\
         set_segment piece=front segment=bottom kind=cubic\n\
         set_point piece=front segment=bottom field=c1 x=-320 y=40\n\
         add_internal_line piece=front id=batch-dart x1=-400 y1=200 x2=-400 y2=320 kind=dart\n\
         remove_internal_line piece=front line=batch-dart\n\
         add_piece id=pocket width=120 height=140 x=-700 y=0\n\
         remove_piece piece=pocket\n\
         validate\n\
         library action=save name=\"Batch Tee\" dir={lib_str}\n\
         library action=list dir={lib_str}\n\
         simulate avatar=true steps=12 spacing=60 substeps=1 iterations=6 height_cm=172 chest_cm=92 waist_cm=74 hip_cm=98 pose_blend=a-pose:t-pose:0.2 piece_fabrics=front=denim,back=knit-jersey pressure=10 pressure_mode=implicit solver=pbd save_result=batch.sim.json obj=batch.obj fbx=batch.fbx glb=batch.glb\n\
         render3d batch.sim.json batch.png width=320 height=400 no_avatar=true no_floor=true camera_preset=front\n"
    );
    fs::write(dir.join("core.batch"), &script).unwrap();
    let batch = run_ok(&dir, &["batch", "core.batch"]);
    assert!(batch.contains("Pattern is valid"), "{batch}");
    assert!(
        batch.contains("Saved library pattern 'Batch Tee'"),
        "{batch}"
    );
    assert!(batch.contains("Simulated"), "{batch}");
    assert!(batch.contains("Rendered"), "{batch}");
    assert!(dir.join("batch.sim.json").is_file());
    assert!(dir.join("batch.png").is_file());
    assert!(dir.join("batch.fbx").is_file());

    // 7. The same loop through the MCP server over stdio.
    let requests = [
        json!({ "jsonrpc": "2.0", "id": 1, "method": "initialize", "params": { "protocolVersion": "2025-06-18", "capabilities": {}, "clientInfo": { "name": "cli-test", "version": "1.0" } } }),
        json!({ "jsonrpc": "2.0", "id": 2, "method": "tools/list" }),
        json!({ "jsonrpc": "2.0", "id": 3, "method": "tools/call", "params": { "name": "create_pattern", "arguments": { "template": "tshirt", "name": "MCP core loop" } } }),
        json!({ "jsonrpc": "2.0", "id": 4, "method": "tools/call", "params": { "name": "edit_piece", "arguments": { "piece": "front", "action": "set_segment_kind", "segment": "bottom", "kind": "cubic" } } }),
        json!({ "jsonrpc": "2.0", "id": 5, "method": "tools/call", "params": { "name": "edit_piece", "arguments": { "piece": "front", "action": "set_point", "segment": "bottom", "field": "c1", "x": -320.0, "y": 40.0 } } }),
        json!({ "jsonrpc": "2.0", "id": 6, "method": "tools/call", "params": { "name": "edit_piece", "arguments": { "piece": "front", "action": "add_internal_line", "line_id": "mcp-dart", "line_kind": "dart", "start_x": -400.0, "start_y": 200.0, "end_x": -400.0, "end_y": 320.0 } } }),
        json!({ "jsonrpc": "2.0", "id": 7, "method": "tools/call", "params": { "name": "edit_piece", "arguments": { "piece": "front", "action": "remove_internal_line", "line_id": "mcp-dart" } } }),
        json!({ "jsonrpc": "2.0", "id": 8, "method": "tools/call", "params": { "name": "validate_pattern", "arguments": {} } }),
        json!({ "jsonrpc": "2.0", "id": 9, "method": "tools/call", "params": { "name": "pattern_library", "arguments": { "action": "save", "name": "MCP Core Loop", "dir": lib_str } } }),
        json!({ "jsonrpc": "2.0", "id": 10, "method": "tools/call", "params": { "name": "pattern_library", "arguments": { "action": "list", "dir": lib_str } } }),
        json!({ "jsonrpc": "2.0", "id": 11, "method": "tools/call", "params": { "name": "pattern_library", "arguments": { "action": "open", "name": "MCP Core Loop", "dir": lib_str } } }),
        json!({ "jsonrpc": "2.0", "id": 12, "method": "tools/call", "params": { "name": "run_simulation", "arguments": { "avatar": true, "steps": 12, "spacing_mm": 60.0, "substeps": 1, "iterations": 6, "avatar_measurements": { "height_cm": 172.0, "chest_cm": 92.0, "waist_cm": 74.0, "hip_cm": 98.0 }, "pose_blend": { "from": "a_pose", "to": "t_pose", "t": 0.2 }, "piece_fabrics": { "front": "denim", "back": "knit_jersey" }, "pressure_pa": 10.0, "pressure_mode": "implicit", "solver": "pbd" } } }),
        json!({ "jsonrpc": "2.0", "id": 13, "method": "tools/call", "params": { "name": "export_mesh", "arguments": { "path": "mcp-core.glb", "format": "glb", "decimate": 150 } } }),
        json!({ "jsonrpc": "2.0", "id": 14, "method": "tools/call", "params": { "name": "render_preview", "arguments": { "path": "mcp-core.svg", "width": 640, "height": 480 } } }),
    ];
    let input = requests
        .iter()
        .map(|r| r.to_string())
        .collect::<Vec<_>>()
        .join("\n")
        + "\n";
    let mut child = Command::new(env!("CARGO_BIN_EXE_muslin"))
        .current_dir(&dir)
        .args(["mcp"])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("failed to spawn muslin mcp");
    child
        .stdin
        .take()
        .unwrap()
        .write_all(input.as_bytes())
        .unwrap();
    let output = child.wait_with_output().unwrap();
    assert!(
        output.status.success(),
        "muslin mcp failed\nstderr:\n{}",
        String::from_utf8_lossy(&output.stderr)
    );
    let stdout = String::from_utf8(output.stdout).unwrap();
    let responses: Vec<Value> = stdout
        .lines()
        .map(|line| serde_json::from_str(line).expect("each stdout line must be valid JSON"))
        .collect();
    assert_eq!(responses.len(), 14, "{stdout}");
    assert_eq!(
        responses[1]["result"]["tools"].as_array().unwrap().len(),
        64
    );
    for (index, response) in responses.iter().enumerate().skip(2).take(12) {
        assert_eq!(
            response["result"]["isError"],
            false,
            "MCP request {} failed: {}",
            index + 1,
            response
        );
    }
    assert_eq!(responses[7]["result"]["structuredContent"]["valid"], true);
    let entries = responses[9]["result"]["structuredContent"]["entries"]
        .as_array()
        .unwrap();
    assert_eq!(entries.len(), 3);
    assert!(entries.iter().any(|entry| entry["file"] == "mcp-core-loop"));
    assert_eq!(
        responses[10]["result"]["structuredContent"]["pattern"]["name"],
        "MCP Core Loop"
    );
    let sim_content = &responses[11]["result"]["structuredContent"];
    assert_eq!(sim_content["summary"]["body_size"], "medium");
    assert_eq!(sim_content["avatar_measurements"]["height_cm"], 172.0);
    assert_eq!(sim_content["pose_blend"]["t"], 0.2);
    assert_eq!(sim_content["piece_fabrics"]["front"], "denim");
    assert_eq!(sim_content["piece_fabrics"]["back"], "knit_jersey");
    assert!(
        responses[12]["result"]["structuredContent"]["bytes"]
            .as_u64()
            .unwrap()
            > 0
    );
    assert!(dir.join("mcp-core.glb").is_file());
    assert!(dir.join("mcp-core.svg").is_file());

    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn v11_sewing_order_and_auto_fit_work() {
    let dir = temp_dir("v11");
    run_ok(
        &dir,
        &[
            "new",
            "tee.muslin",
            "--template",
            "tshirt",
            "--name",
            "v11 tee",
        ],
    );
    let staged = run_ok(
        &dir,
        &[
            "set-sewing-stage",
            "tee.muslin",
            "--id",
            "side-left",
            "--stage",
            "1",
        ],
    );
    assert!(staged.contains("stage 1"), "{staged}");
    let pattern_text = fs::read_to_string(dir.join("tee.muslin")).unwrap();
    let pattern_json: Value = serde_json::from_str(&pattern_text).unwrap();
    let relations = pattern_json["sewing"].as_array().unwrap();
    let side_left = relations
        .iter()
        .find(|rel| rel["id"] == "side-left")
        .unwrap();
    assert_eq!(side_left["stage"], 1);
    let side_right = relations
        .iter()
        .find(|rel| rel["id"] == "side-right")
        .unwrap();
    assert_eq!(side_right["stage"], 0);

    run_ok(
        &dir,
        &[
            "simulate",
            "tee.muslin",
            "--avatar",
            "--steps",
            "10",
            "--spacing",
            "90",
            "--substeps",
            "1",
            "--iterations",
            "4",
            "--sewing-ramp-steps",
            "4",
            "--save-result",
            "staged.sim.json",
            "--summary",
            "staged.summary.json",
        ],
    );
    let summary: Value =
        serde_json::from_str(&fs::read_to_string(dir.join("staged.summary.json")).unwrap())
            .unwrap();
    assert_eq!(summary["simulation"]["sewing_max_stage"], 1);
    assert_eq!(summary["simulation"]["sewing_ramp_steps"], 4);
    let result: Value =
        serde_json::from_str(&fs::read_to_string(dir.join("staged.sim.json")).unwrap()).unwrap();
    let report = result["sewing"]
        .as_array()
        .unwrap()
        .iter()
        .find(|report| report["id"] == "side-left")
        .unwrap();
    assert_eq!(report["stage"], 1);

    run_ok(&dir, &["remove-sewing", "tee.muslin", "--id", "side-left"]);
    let added = run_ok(
        &dir,
        &[
            "add-sewing",
            "tee.muslin",
            "--id",
            "side-left",
            "--piece-a",
            "front",
            "--seam-a",
            "side_left",
            "--piece-b",
            "back",
            "--seam-b",
            "side_right",
            "--reverse-b",
            "--stage",
            "2",
        ],
    );
    assert!(added.contains("stage 2"), "{added}");
    run_ok(&dir, &["validate", "tee.muslin"]);
    let err = run_err(
        &dir,
        &[
            "set-sewing-stage",
            "tee.muslin",
            "--id",
            "missing",
            "--stage",
            "1",
        ],
    );
    assert!(err.contains("not found"), "{err}");
    let err = run_err(
        &dir,
        &[
            "set-sewing-stage",
            "tee.muslin",
            "--id",
            "side-left",
            "--stage",
            "1000",
        ],
    );
    assert!(err.contains("at most 999"), "{err}");

    let fit_out = run_ok(
        &dir,
        &[
            "auto-fit",
            "tee.muslin",
            "--max-iterations",
            "1",
            "--steps",
            "8",
            "--spacing",
            "90",
            "--substeps",
            "1",
            "--iterations",
            "4",
            "--output",
            "fitted.muslin",
            "--result",
            "fit.sim.json",
            "--report",
            "fit.report.json",
        ],
    );
    assert!(fit_out.contains("Selected iteration"), "{fit_out}");
    let fitted = Pattern::load(&dir.join("fitted.muslin")).unwrap();
    assert_eq!(fitted.pieces.len(), 4);
    let report: Value =
        serde_json::from_str(&fs::read_to_string(dir.join("fit.report.json")).unwrap()).unwrap();
    let iterations = report["iterations"].as_array().unwrap();
    assert!(!iterations.is_empty());
    assert!(iterations.len() <= 2);
    assert_eq!(
        iterations
            .iter()
            .filter(|iteration| iteration["selected_as_best"] == true)
            .count(),
        1
    );
    let fitted_result = SimulationResult::load(&dir.join("fit.sim.json")).unwrap();
    assert!(fitted_result.config.avatar);

    fs::write(
        dir.join("batch.txt"),
        "open tee.muslin\nset_sewing_stage id=side-left stage=1\nsimulate avatar=true steps=8 spacing=90 substeps=1 iterations=4 sewing_ramp_steps=4 save_result=batch.sim.json\n",
    )
    .unwrap();
    run_ok(&dir, &["batch", "batch.txt"]);
    let batch_result = SimulationResult::load(&dir.join("batch.sim.json")).unwrap();
    assert_eq!(batch_result.summary.sewing_max_stage, 1);
    assert_eq!(batch_result.summary.sewing_ramp_steps, 4);

    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn darts_sewing_timing_quad_retopo_and_mtl_work() {
    let dir = temp_dir("v13");
    run_ok(&dir, &["new", "panel.muslin", "--template", "panel"]);
    run_ok(
        &dir,
        &[
            "add-dart",
            "panel.muslin",
            "--piece",
            "panel",
            "--id",
            "dart-1",
            "--apex",
            "0,120",
            "--leg-a=-15,280",
            "--leg-b",
            "15,280",
        ],
    );
    run_ok(
        &dir,
        &[
            "set-dart",
            "panel.muslin",
            "--piece",
            "panel",
            "--id",
            "dart-1",
            "--intake",
            "36",
        ],
    );
    let pattern = Pattern::load(&dir.join("panel.muslin")).unwrap();
    let line = &pattern.pieces[0].internal_lines[0];
    let dart = line.dart.expect("full dart geometry");
    assert!((dart.intake_mm() - 36.0).abs() < 1e-6, "{dart:?}");
    assert!((dart.length_mm() - 160.0).abs() < 1e-6, "{dart:?}");
    run_ok(
        &dir,
        &[
            "rotate-dart",
            "panel.muslin",
            "--piece",
            "panel",
            "--id",
            "dart-1",
            "--degrees",
            "30",
        ],
    );
    run_ok(
        &dir,
        &[
            "transfer-dart",
            "panel.muslin",
            "--piece",
            "panel",
            "--id",
            "dart-1",
            "--apex",
            "0,100",
            "--at",
            "0,250",
        ],
    );
    let pattern = Pattern::load(&dir.join("panel.muslin")).unwrap();
    let dart = pattern.pieces[0].internal_lines[0].dart.unwrap();
    assert!((dart.intake_mm() - 36.0).abs() < 1e-6);
    assert!(dart.apex.distance(muslin_core::Vec2::new(0.0, 100.0)) < 1e-6);
    assert!(
        dart.mouth_center()
            .distance(muslin_core::Vec2::new(0.0, 250.0))
            < 1e-6
    );
    run_ok(&dir, &["validate", "panel.muslin"]);
    let err = run_err(
        &dir,
        &[
            "add-dart",
            "panel.muslin",
            "--piece",
            "panel",
            "--id",
            "bad-dart",
            "--apex",
            "0,120",
            "--leg-a",
            "0,280",
            "--leg-b",
            "0,280",
        ],
    );
    assert!(err.contains("intake"), "{err}");

    run_ok(
        &dir,
        &[
            "new",
            "drape.muslin",
            "--template",
            "drape",
            "--name",
            "V13 drape",
        ],
    );
    run_ok(
        &dir,
        &[
            "set-sewing-timing",
            "drape.muslin",
            "--id",
            "centre-seam",
            "--start-step",
            "2",
            "--release-step",
            "9",
            "--output",
            "timed.muslin",
        ],
    );
    let pattern = Pattern::load(&dir.join("timed.muslin")).unwrap();
    assert_eq!(pattern.sewing[0].start_step, Some(2));
    assert_eq!(pattern.sewing[0].release_step, Some(9));
    run_ok(
        &dir,
        &[
            "set-pin-release",
            "timed.muslin",
            "--id",
            "pin-front-top",
            "--release-step",
            "5",
            "--output",
            "pinned.muslin",
        ],
    );
    let pinned = Pattern::load(&dir.join("pinned.muslin")).unwrap();
    assert_eq!(pinned.pins[0].release_step, Some(5));
    run_ok(
        &dir,
        &[
            "set-pin-release",
            "pinned.muslin",
            "--id",
            "pin-front-top",
            "--clear",
        ],
    );
    let cleared = Pattern::load(&dir.join("pinned.muslin")).unwrap();
    assert_eq!(cleared.pins[0].release_step, None);
    run_ok(&dir, &["new", "layered.muslin", "--template", "layered"]);
    run_ok(
        &dir,
        &[
            "set-tack-release",
            "layered.muslin",
            "--id",
            "tack-skirt-front-waist",
            "--release-step",
            "7",
        ],
    );
    let layered = Pattern::load(&dir.join("layered.muslin")).unwrap();
    assert_eq!(layered.tacks[0].release_step, Some(7));
    let err = run_err(
        &dir,
        &[
            "set-sewing-timing",
            "timed.muslin",
            "--id",
            "centre-seam",
            "--start-step",
            "9",
            "--release-step",
            "9",
        ],
    );
    assert!(err.contains("greater than start"), "{err}");
    run_ok(
        &dir,
        &[
            "simulate",
            "timed.muslin",
            "--steps",
            "12",
            "--spacing",
            "90",
            "--iterations",
            "3",
            "--save-result",
            "timed.sim.json",
        ],
    );
    let result: SimulationResult =
        serde_json::from_str(&fs::read_to_string(dir.join("timed.sim.json")).unwrap()).unwrap();
    assert_eq!(result.sewing[0].start_step, Some(2));
    assert_eq!(result.sewing[0].release_step, Some(9));

    run_ok(
        &dir,
        &[
            "simulate",
            "drape.muslin",
            "--steps",
            "10",
            "--spacing",
            "80",
            "--iterations",
            "3",
            "--save-result",
            "drape.sim.json",
        ],
    );
    run_ok(
        &dir,
        &[
            "export",
            "drape.sim.json",
            "--obj",
            "out/cloth.obj",
            "--obj-retopo",
            "out/cloth.retopo.obj",
            "--retopo-quads",
            "240",
        ],
    );
    let obj = fs::read_to_string(dir.join("out/cloth.obj")).unwrap();
    assert!(obj.contains("mtllib cloth.mtl"), "{obj}");
    let mtl = fs::read_to_string(dir.join("out/cloth.mtl")).unwrap();
    assert!(mtl.contains("newmtl fabric_"));
    assert!(mtl.contains("Kd "));
    assert!(mtl.contains("map_Kd cloth_fabric_"), "{mtl}");
    assert!(mtl.contains("map_Pr cloth_fabric_"), "{mtl}");
    let pngs: Vec<_> = fs::read_dir(dir.join("out"))
        .unwrap()
        .filter_map(|entry| entry.ok())
        .map(|entry| entry.file_name().to_string_lossy().into_owned())
        .filter(|name| name.starts_with("cloth_fabric_") && name.ends_with(".png"))
        .collect();
    assert!(
        pngs.iter().any(|name| name.ends_with("_diffuse.png")),
        "{pngs:?}"
    );
    assert!(
        pngs.iter().any(|name| name.ends_with("_roughness.png")),
        "{pngs:?}"
    );
    for name in &pngs {
        let bytes = fs::read(dir.join("out").join(name)).unwrap();
        assert!(
            bytes.starts_with(&[0x89, b'P', b'N', b'G']),
            "bad PNG {name}"
        );
    }
    let retopo = fs::read_to_string(dir.join("out/cloth.retopo.obj")).unwrap();
    assert!(retopo.contains("# quad only: true"), "{retopo}");
    assert!(retopo.contains("# leftover triangles: 0"), "{retopo}");
    let quad_faces = retopo
        .lines()
        .filter(|line| line.starts_with("f ") && line.split_whitespace().count() == 5)
        .count();
    assert!(
        quad_faces > 0 && quad_faces <= 240,
        "quad faces {quad_faces}"
    );
    assert!(!retopo
        .lines()
        .any(|line| line.starts_with("f ") && line.split_whitespace().count() == 4));
    let err = run_err(
        &dir,
        &[
            "export",
            "drape.sim.json",
            "--obj-retopo",
            "out/bad.retopo.obj",
            "--retopo-quads",
            "2",
        ],
    );
    assert!(err.contains("at least 4"), "{err}");
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn v14_fabric_library_search_and_show_work() {
    let dir = temp_dir("v14-fabric");
    let list = run_ok(&dir, &["fabric", "list", "--search", "wool winter"]);
    assert!(
        list.contains("3 fabric preset(s) matching 'wool winter'"),
        "{list}"
    );
    assert!(list.contains("tweed"), "{list}");
    let all = run_ok(&dir, &["fabric", "list", "--json"]);
    let parsed: Value = serde_json::from_str(&all).unwrap();
    assert_eq!(parsed.as_array().unwrap().len(), 20);
    let show = run_ok(&dir, &["fabric", "show", "linen"]);
    assert!(show.contains("Fabric preset: Linen"), "{show}");
    assert!(show.contains("summer, flax, shirt, shirting"), "{show}");
}

#[test]
fn v14_multilayer_stack_and_avatar_import_work_end_to_end() {
    let dir = temp_dir("v14-stack");
    let examples = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../examples");
    let pattern = dir.join("stack.muslin");
    run_ok(
        &dir,
        &["new", pattern.to_str().unwrap(), "--template", "stack"],
    );
    let summary = dir.join("stack-summary.json");
    let output = run_ok(
        &dir,
        &[
            "simulate",
            pattern.to_str().unwrap(),
            "--steps",
            "40",
            "--spacing",
            "55",
            "--summary",
            summary.to_str().unwrap(),
        ],
    );
    assert!(output.contains("Simulated 'Three-layer stack'"), "{output}");
    let report: Value = serde_json::from_str(&fs::read_to_string(&summary).unwrap()).unwrap();
    assert!(report["simulation"]["particle_count"].as_u64().unwrap() > 250);

    let result_path = dir.join("avatar-gltf.json");
    let gltf = examples.join("avatar-rigged.glb");
    let output = run_ok(
        &dir,
        &[
            "simulate",
            examples.join("tshirt.muslin").to_str().unwrap(),
            "--avatar-gltf",
            gltf.to_str().unwrap(),
            "--avatar-animation",
            "sway",
            "--steps",
            "20",
            "--spacing",
            "60",
            "--iterations",
            "6",
            "--frames",
            "10",
            "--save-result",
            result_path.to_str().unwrap(),
        ],
    );
    assert!(output.contains("Simulated 'T-shirt on avatar'"), "{output}");
    let result: Value = serde_json::from_str(&fs::read_to_string(&result_path).unwrap()).unwrap();
    assert_eq!(result["avatar_mesh"]["source_format"], "glb");
    let frames = result["frames"].as_array().unwrap();
    assert!(frames.len() >= 2);
    let first = frames[0]["body_positions_m"].as_array().unwrap();
    let last = frames.last().unwrap()["body_positions_m"]
        .as_array()
        .unwrap();
    let moved = first
        .iter()
        .zip(last)
        .any(|(a, b)| (a[0].as_f64().unwrap() - b[0].as_f64().unwrap()).abs() > 0.02);
    assert!(moved, "animated avatar frames did not move");

    let obj_result = dir.join("avatar-obj.json");
    let output = run_ok(
        &dir,
        &[
            "simulate",
            examples.join("tshirt.muslin").to_str().unwrap(),
            "--avatar-obj",
            examples.join("avatar-body.obj").to_str().unwrap(),
            "--steps",
            "20",
            "--spacing",
            "60",
            "--iterations",
            "6",
            "--save-result",
            obj_result.to_str().unwrap(),
        ],
    );
    assert!(output.contains("Y range"), "{output}");
    let result: Value = serde_json::from_str(&fs::read_to_string(&obj_result).unwrap()).unwrap();
    assert_eq!(result["avatar_mesh"]["source_format"], "obj");
    assert!(result["positions_m"].as_array().unwrap().len() > 100);
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn v15_trims_blocks_ensemble_and_pleats_work_end_to_end() {
    let dir = temp_dir("v15-flow");
    let pattern = dir.join("ensemble.muslin");
    let created = run_ok(
        &dir,
        &["new", pattern.to_str().unwrap(), "--template", "ensemble"],
    );
    assert!(created.contains("Pieces: 5"), "{created}");
    assert!(created.contains("pleats: 6 | trims: 3"), "{created}");

    let listed = run_ok(&dir, &["list-trims", pattern.to_str().unwrap(), "--json"]);
    let trims: Value = serde_json::from_str(&listed).unwrap();
    let trims = trims.as_array().unwrap();
    assert_eq!(trims.len(), 3);
    let zipper = trims.iter().find(|t| t["id"] == "front-zipper").unwrap();
    assert_eq!(zipper["kind"], "zipper");
    assert_eq!(zipper["attachment"], "internal_line");
    assert_eq!(zipper["line"], "centre_front");
    assert_eq!(zipper["material"], "denim");
    let piping = trims.iter().find(|t| t["id"] == "neck-piping").unwrap();
    assert_eq!(piping["attachment"], "seam");
    assert_eq!(piping["seam"], "neckline");

    let added = run_ok(
        &dir,
        &[
            "add-trim",
            pattern.to_str().unwrap(),
            "--id",
            "hem-pipe",
            "--kind",
            "piping",
            "--piece",
            "shirt_front",
            "--seam",
            "hem",
            "--spacing",
            "9",
            "--size",
            "7",
            "--offset",
            "2",
            "--start",
            "4",
            "--material",
            "silk",
        ],
    );
    assert!(added.contains("trims: 4"), "{added}");
    let moved = run_ok(
        &dir,
        &[
            "move-trim",
            pattern.to_str().unwrap(),
            "--id",
            "hem-pipe",
            "--offset",
            "10",
            "--start",
            "22",
            "--size",
            "8",
            "--material",
            "satin",
        ],
    );
    assert!(moved.contains("Moved trim 'hem-pipe'"), "{moved}");
    let listed = run_ok(&dir, &["list-trims", pattern.to_str().unwrap(), "--json"]);
    let trims: Value = serde_json::from_str(&listed).unwrap();
    let pipe = trims
        .as_array()
        .unwrap()
        .iter()
        .find(|t| t["id"] == "hem-pipe")
        .unwrap();
    assert_eq!(pipe["offset_mm"], 10.0);
    assert_eq!(pipe["start_mm"], 22.0);
    assert_eq!(pipe["size_mm"], 8.0);
    assert_eq!(pipe["material"], "satin");
    let removed = run_ok(
        &dir,
        &["remove-trim", pattern.to_str().unwrap(), "--id", "hem-pipe"],
    );
    assert!(removed.contains("trims: 3"), "{removed}");
    let bad = run_err(
        &dir,
        &[
            "add-trim",
            pattern.to_str().unwrap(),
            "--id",
            "bad",
            "--kind",
            "button",
            "--piece",
            "shirt_front",
            "--seam",
            "not-a-seam",
        ],
    );
    assert!(bad.contains("unknown seam"), "{bad}");

    let blocks = run_ok(&dir, &["blocks", "list", "--json"]);
    let blocks: Value = serde_json::from_str(&blocks).unwrap();
    assert_eq!(blocks.as_array().unwrap().len(), 15);
    let skirt = run_ok(&dir, &["blocks", "show", "--kind", "skirt", "--size", "m"]);
    assert!(
        skirt.contains("Skirt front") || skirt.contains("skirt_front"),
        "{skirt}"
    );
    assert!(skirt.contains("pieces:"), "{skirt}");
    let inserted = run_ok(
        &dir,
        &[
            "add-block",
            pattern.to_str().unwrap(),
            "--kind",
            "sleeve",
            "--size",
            "m",
            "--x",
            "1500",
            "--y",
            "0",
            "--prefix",
            "extra",
        ],
    );
    assert!(
        inserted.contains("Inserted sleeve block (M): extra_sleeve"),
        "{inserted}"
    );
    let open_json = run_ok(&dir, &["open", pattern.to_str().unwrap(), "--json"]);
    let summary: Value = serde_json::from_str(&open_json).unwrap();
    assert_eq!(summary["piece_count"], 6);
    assert_eq!(summary["trim_count"], 3);

    let pleat = run_ok(
        &dir,
        &[
            "add-pleat",
            pattern.to_str().unwrap(),
            "--id",
            "extra-box",
            "--piece",
            "skirt_front",
            "--start",
            "-275,180",
            "--end",
            "-275,-100",
            "--width",
            "40",
            "--depth",
            "16",
            "--kind",
            "box",
            "--count",
            "2",
        ],
    );
    assert!(pleat.contains("pleats: 7"), "{pleat}");
    let open_json = run_ok(&dir, &["open", pattern.to_str().unwrap(), "--json"]);
    let summary: Value = serde_json::from_str(&open_json).unwrap();
    assert_eq!(summary["pleat_count"], 7);

    let result = dir.join("ensemble.sim.json");
    let obj = dir.join("ensemble.obj");
    let glb = dir.join("ensemble.glb");
    let sim_summary = dir.join("ensemble.summary.json");
    let output = run_ok(
        &dir,
        &[
            "simulate",
            pattern.to_str().unwrap(),
            "--avatar",
            "--steps",
            "8",
            "--spacing",
            "70",
            "--iterations",
            "4",
            "--substeps",
            "1",
            "--fabric",
            "cotton_poplin",
            "--save-result",
            result.to_str().unwrap(),
            "--obj",
            obj.to_str().unwrap(),
            "--glb",
            glb.to_str().unwrap(),
            "--summary",
            sim_summary.to_str().unwrap(),
        ],
    );
    assert!(
        output.contains("Simulated 'Shirt and pleated skirt'"),
        "{output}"
    );
    let saved = SimulationResult::load(&result).unwrap();
    assert_eq!(saved.trims.len(), 3);
    assert_eq!(saved.summary.trim_count, 3);
    assert!(saved.trims.iter().all(|t| !t.vertices.is_empty()));
    let obj_text = fs::read_to_string(&obj).unwrap();
    assert!(
        obj_text.contains("g trim_front-zipper"),
        "OBJ trim group missing"
    );
    assert!(
        obj_text.contains("g trim_front-buttons"),
        "OBJ trim group missing"
    );
    assert!(
        obj_text.contains("g trim_neck-piping"),
        "OBJ trim group missing"
    );
    assert!(
        obj_text.contains("usemtl trim_thread"),
        "OBJ thread material missing"
    );
    let glb_bytes = fs::read(&glb).unwrap();
    assert_eq!(&glb_bytes[..4], b"glTF");
    let report: Value = serde_json::from_str(&fs::read_to_string(&sim_summary).unwrap()).unwrap();
    assert_eq!(report["simulation"]["trim_count"], 3);
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn v16_buttonholes_fastened_buttons_zipper_sewn_block_and_rig_work_end_to_end() {
    let dir = temp_dir("v16-flow");
    let pattern = dir.join("ensemble.muslin");
    let created = run_ok(
        &dir,
        &["new", pattern.to_str().unwrap(), "--template", "ensemble"],
    );
    assert!(created.contains("Pieces: 5"), "{created}");

    let added = run_ok(
        &dir,
        &[
            "add-buttonhole",
            pattern.to_str().unwrap(),
            "--id",
            "extra-hole",
            "--piece",
            "shirt_front",
            "--x",
            "120",
            "--y",
            "240",
            "--angle",
            "10",
            "--length",
            "20",
        ],
    );
    assert!(added.contains("Added buttonhole 'extra-hole'"), "{added}");
    let listed = run_ok(
        &dir,
        &["list-buttonholes", pattern.to_str().unwrap(), "--json"],
    );
    let holes: Value = serde_json::from_str(&listed).unwrap();
    let holes = holes.as_array().unwrap();
    assert_eq!(holes.len(), 6);
    assert!(holes.iter().any(|h| h["id"] == "extra-hole"));

    let fastened = run_ok(
        &dir,
        &[
            "fasten-button",
            pattern.to_str().unwrap(),
            "--trim",
            "front-buttons",
            "--buttonhole",
            "extra-hole",
        ],
    );
    assert!(
        fastened.contains("Fastened button 'front-buttons'"),
        "{fastened}"
    );
    let listed = run_ok(
        &dir,
        &["list-buttonholes", pattern.to_str().unwrap(), "--json"],
    );
    let holes: Value = serde_json::from_str(&listed).unwrap();
    assert_eq!(holes[4]["id"], "placket-hole-5");
    let unfastened = run_ok(
        &dir,
        &[
            "unfasten-button",
            pattern.to_str().unwrap(),
            "--trim",
            "front-buttons",
        ],
    );
    assert!(unfastened.contains("Unfastened button"), "{unfastened}");
    let listed = run_ok(&dir, &["list-buttonholes", pattern.to_str().unwrap()]);
    assert!(listed.contains("fastened=false"), "{listed}");
    let removed = run_ok(
        &dir,
        &[
            "remove-buttonhole",
            pattern.to_str().unwrap(),
            "--id",
            "extra-hole",
        ],
    );
    assert!(
        removed.contains("Removed buttonhole 'extra-hole'"),
        "{removed}"
    );

    let zipper = run_ok(
        &dir,
        &[
            "set-zipper",
            pattern.to_str().unwrap(),
            "--trim",
            "front-zipper",
            "--open",
            "0.5",
        ],
    );
    assert!(
        zipper.contains("Set zipper 'front-zipper' open fraction to 0.50"),
        "{zipper}"
    );

    let unsewn = run_ok(
        &dir,
        &[
            "unsew-block",
            pattern.to_str().unwrap(),
            "--piece",
            "sleeve",
        ],
    );
    assert!(
        unsewn.contains("Unsewed block 'sleeve': removed 3 relation(s)"),
        "{unsewn}"
    );
    let sewn = run_ok(
        &dir,
        &["sew-block", pattern.to_str().unwrap(), "--piece", "sleeve"],
    );
    assert!(
        sewn.contains("Sewed block 'sleeve' with 3 relation(s)"),
        "{sewn}"
    );
    assert!(sewn.contains("sewing: 9"), "{sewn}");

    let result = dir.join("rig.json");
    let glb = dir.join("rig.glb");
    let gltf = dir.join("rig.gltf");
    let rig_json = dir.join("rig-skeleton.json");
    let sim = run_ok(
        &dir,
        &[
            "simulate",
            pattern.to_str().unwrap(),
            "--avatar",
            "--steps",
            "10",
            "--spacing",
            "80",
            "--iterations",
            "4",
            "--substeps",
            "1",
            "--rig-animation",
            "--save-result",
            result.to_str().unwrap(),
            "--glb",
            glb.to_str().unwrap(),
        ],
    );
    assert!(sim.contains("Simulated 'Shirt and pleated skirt'"), "{sim}");
    let saved = SimulationResult::load(&result).unwrap();
    assert!(saved.rig.is_some());
    assert_eq!(saved.buttonholes.len(), 5);
    assert!(saved.summary.zipper_open_count > 0);
    assert!(saved.summary.zipper_open_count < saved.summary.zipper_constraint_count);
    assert!(
        saved
            .trims
            .iter()
            .find(|t| t.id == "front-zipper")
            .unwrap()
            .open_fraction
            > 0.4
    );
    assert_eq!(&fs::read(&glb).unwrap()[..4], b"glTF");

    let exported = run_ok(
        &dir,
        &[
            "export-rig",
            result.to_str().unwrap(),
            "--gltf",
            gltf.to_str().unwrap(),
            "--json",
            rig_json.to_str().unwrap(),
        ],
    );
    assert!(exported.contains("Rig: 13 joints"), "{exported}");
    assert!(exported.contains("clips: walk, turn"), "{exported}");
    let doc: Value = serde_json::from_str(&fs::read_to_string(&gltf).unwrap()).unwrap();
    assert_eq!(doc["skins"][0]["joints"].as_array().unwrap().len(), 13);
    let names: Vec<&str> = doc["animations"]
        .as_array()
        .unwrap()
        .iter()
        .map(|a| a["name"].as_str().unwrap())
        .collect();
    assert!(names.contains(&"walk") && names.contains(&"turn") && names.contains(&"cloth_baked"));
    let rig: Value = serde_json::from_str(&fs::read_to_string(&rig_json).unwrap()).unwrap();
    assert_eq!(rig["clips"].as_array().unwrap().len(), 2);
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn v19_grading_motion_and_edits_work_end_to_end() {
    let dir = temp_dir("v19");
    run_ok(&dir, &["new", "base.muslin", "--template", "ensemble"]);
    let table: Value = serde_json::from_str(&run_ok(&dir, &["grade", "table", "--json"])).unwrap();
    let rows = table.as_array().unwrap();
    assert_eq!(rows.len(), 6);
    assert_eq!(rows[0]["label"], "XS");
    assert_eq!(rows[5]["label"], "XXL");
    assert_eq!(rows[2]["bust_cm"], 94.0);
    assert_eq!(rows[2]["back_length_cm"], 41.0);
    let rules: Value =
        serde_json::from_str(&run_ok(&dir, &["grade", "rules", "--base", "m", "--json"])).unwrap();
    let rules = rules.as_array().unwrap();
    assert_eq!(rules.len(), 6);
    assert_eq!(rules[2]["to"], "m");
    assert_eq!(rules[2]["scale_x"], 1.0);
    let base = Pattern::load(&dir.join("base.muslin")).unwrap();

    let graded_json = run_ok(
        &dir,
        &[
            "grade",
            "apply",
            "base.muslin",
            "--base",
            "m",
            "--size",
            "xxl",
            "--output",
            "base-xxl.muslin",
            "--json",
        ],
    );
    let graded: Value = serde_json::from_str(&graded_json).unwrap();
    assert_eq!(graded["size"], "xxl");
    let xxl = Pattern::load(&dir.join("base-xxl.muslin")).unwrap();
    assert_eq!(xxl.pieces.len(), base.pieces.len());
    assert!(xxl.pieces[0].outline.flatten(0.5).len() >= 4);

    run_ok(
        &dir,
        &[
            "grade",
            "nest",
            "base.muslin",
            "--base",
            "m",
            "--spacing",
            "40",
            "--output",
            "nest.muslin",
        ],
    );
    let nest = Pattern::load(&dir.join("nest.muslin")).unwrap();
    assert_eq!(nest.pieces.len(), base.pieces.len() * 6);
    assert!(nest.pieces.iter().any(|p| p.id.ends_with("@xxl")));
    nest.validate().unwrap();

    run_ok(
        &dir,
        &["export-pattern", "base.muslin", "--output", "base.svg"],
    );
    run_ok(
        &dir,
        &["export-pattern", "base.muslin", "--output", "base.dxf"],
    );
    let svg = fs::read_to_string(dir.join("base.svg")).unwrap();
    assert!(svg.contains("muslin-"));
    let dxf = fs::read_to_string(dir.join("base.dxf")).unwrap();
    assert!(dxf.contains("MUSLIN_PIECE"));

    // Dart editing on a T-shirt front piece.
    run_ok(&dir, &["new", "edit.muslin", "--template", "tshirt"]);
    run_ok(
        &dir,
        &[
            "add-dart",
            "edit.muslin",
            "--piece",
            "front",
            "--id",
            "d1",
            "--apex",
            "0,200",
            "--leg-a",
            "-20,300",
            "--leg-b",
            "20,300",
        ],
    );
    run_ok(
        &dir,
        &[
            "move-dart",
            "edit.muslin",
            "--piece",
            "front",
            "--id",
            "d1",
            "--dx",
            "5",
            "--dy",
            "-3",
        ],
    );
    run_ok(
        &dir,
        &[
            "resize-dart",
            "edit.muslin",
            "--piece",
            "front",
            "--id",
            "d1",
            "--intake",
            "50",
            "--length",
            "120",
        ],
    );
    run_ok(
        &dir,
        &[
            "rotate-dart",
            "edit.muslin",
            "--piece",
            "front",
            "--id",
            "d1",
            "--degrees",
            "10",
        ],
    );
    let edited = Pattern::load(&dir.join("edit.muslin")).unwrap();
    let dart = edited
        .pieces
        .iter()
        .flat_map(|piece| piece.internal_lines.iter())
        .find(|line| line.id == "d1")
        .unwrap()
        .dart
        .unwrap();
    assert!(
        (dart.intake_mm() - 50.0).abs() < 0.01,
        "intake {}",
        dart.intake_mm()
    );
    assert!(
        (dart.length_mm() - 120.0).abs() < 0.01,
        "length {}",
        dart.length_mm()
    );
    run_ok(
        &dir,
        &[
            "remove-dart",
            "edit.muslin",
            "--piece",
            "front",
            "--id",
            "d1",
        ],
    );
    let removed = Pattern::load(&dir.join("edit.muslin")).unwrap();
    assert!(!removed
        .pieces
        .iter()
        .any(|p| p.internal_lines.iter().any(|l| l.id == "d1")));

    // Pleat editing: add, move, resize, spacing, fold.
    run_ok(
        &dir,
        &[
            "add-pleat",
            "edit.muslin",
            "--id",
            "p1",
            "--piece",
            "front",
            "--start",
            "0,100",
            "--end",
            "0,300",
            "--width",
            "60",
            "--depth",
            "20",
            "--kind",
            "knife",
            "--count",
            "3",
            "--spacing",
            "40",
            "--fold-direction",
            "-1",
        ],
    );
    let pleated = Pattern::load(&dir.join("edit.muslin")).unwrap();
    let pleat = &pleated.pleats[0];
    assert_eq!(pleat.count, 3);
    assert!((pleat.spacing_mm - 40.0).abs() < 1e-9);
    assert_eq!(pleat.fold_direction, -1);
    run_ok(
        &dir,
        &[
            "move-pleat",
            "edit.muslin",
            "--id",
            "p1",
            "--dx",
            "10",
            "--dy",
            "5",
        ],
    );
    run_ok(
        &dir,
        &[
            "resize-pleat",
            "edit.muslin",
            "--id",
            "p1",
            "--width",
            "70",
            "--depth",
            "25",
        ],
    );
    run_ok(
        &dir,
        &[
            "set-pleat-spacing",
            "edit.muslin",
            "--id",
            "p1",
            "--spacing",
            "50",
        ],
    );
    run_ok(
        &dir,
        &[
            "set-pleat-fold",
            "edit.muslin",
            "--id",
            "p1",
            "--kind",
            "box",
            "--fold-direction",
            "1",
        ],
    );
    let edited = Pattern::load(&dir.join("edit.muslin")).unwrap();
    let pleat = &edited.pleats[0];
    assert!((pleat.width_mm - 70.0).abs() < 1e-9);
    assert!((pleat.depth_mm - 25.0).abs() < 1e-9);
    assert!((pleat.spacing_mm - 50.0).abs() < 1e-9);
    assert_eq!(pleat.kind, muslin_core::PleatKind::Box);
    assert!((pleat.start.x - 10.0).abs() < 1e-9);
    assert_eq!(pleat.fold_direction, 1);
    run_ok(
        &dir,
        &[
            "add-dart",
            "edit.muslin",
            "--piece",
            "front",
            "--id",
            "d2",
            "--apex",
            "0,200",
            "--leg-a",
            "-20,300",
            "--leg-b",
            "20,300",
        ],
    );
    run_ok(
        &dir,
        &["export-pattern", "edit.muslin", "--output", "edit.svg"],
    );
    run_ok(
        &dir,
        &["export-pattern", "edit.muslin", "--output", "edit.dxf"],
    );
    let svg = fs::read_to_string(dir.join("edit.svg")).unwrap();
    assert!(
        svg.contains("d2") && svg.contains("p1"),
        "exported SVG lost dart/pleat"
    );
    let dxf = fs::read_to_string(dir.join("edit.dxf")).unwrap();
    assert!(
        dxf.contains("d2") && dxf.contains("p1"),
        "exported DXF lost dart/pleat"
    );

    // Motion import, retime, blend, and retarget onto a rig result.
    let examples = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../examples/motion");
    let bvh = examples.join("walk.bvh");
    let fbx = examples.join("wave.fbx");
    let imported = run_ok(
        &dir,
        &[
            "import-motion",
            bvh.to_str().unwrap(),
            "--speed",
            "2.0",
            "--output",
            "walk-fast.json",
            "--json",
        ],
    );
    let imported: Value = serde_json::from_str(&imported).unwrap();
    assert_eq!(imported["source_format"], "bvh");
    assert_eq!(imported["retimed"]["fps"], 30.0);
    assert!(
        imported["retimed"]["duration_s"].as_f64().unwrap()
            < imported["duration_s"].as_f64().unwrap()
    );
    run_ok(
        &dir,
        &[
            "retime-motion",
            bvh.to_str().unwrap(),
            "--output",
            "walk-slow.json",
            "--speed",
            "0.5",
            "--fps",
            "20",
        ],
    );
    let slow = muslin_core::load_motion_clip(&dir.join("walk-slow.json")).unwrap();
    assert_eq!(slow.fps, 20.0);
    run_ok(
        &dir,
        &[
            "blend-motion",
            bvh.to_str().unwrap(),
            fbx.to_str().unwrap(),
            "--weight",
            "0.4",
            "--name",
            "walk-wave",
            "--output",
            "blend.json",
        ],
    );
    let blend = muslin_core::load_motion_clip(&dir.join("blend.json")).unwrap();
    assert_eq!(blend.name, "walk-wave");
    assert!(blend.source_format.starts_with("blend"));
    assert!(blend.tracks.len() >= 13);

    run_ok(&dir, &["new", "rig.muslin", "--template", "tshirt"]);
    run_ok(
        &dir,
        &[
            "simulate",
            "rig.muslin",
            "--steps",
            "8",
            "--spacing",
            "80",
            "--substeps",
            "1",
            "--iterations",
            "4",
            "--rig-animation",
            "--save-result",
            "rig-result.json",
        ],
    );
    run_ok(
        &dir,
        &[
            "retarget-motion",
            bvh.to_str().unwrap(),
            "--rig-result",
            "rig-result.json",
            "--clip-name",
            "walk_mocap",
            "--speed",
            "1.5",
        ],
    );
    let result = SimulationResult::load(&dir.join("rig-result.json")).unwrap();
    let rig = result.rig.unwrap();
    assert!(rig
        .clips
        .iter()
        .any(|clip| clip.name == "walk_mocap" && !clip.tracks.is_empty()));
    let _ = fs::remove_dir_all(&dir);
}
