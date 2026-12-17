use muslin_core::{Pattern, SimulationResult};
use serde_json::{json, Value};
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};
use std::time::{SystemTime, UNIX_EPOCH};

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
    assert_eq!(version.trim(), "muslin 0.2.0");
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
        "set-segment",
        "add-seam",
        "add-internal-line",
        "add-sewing",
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
    assert_eq!(summary["muslin_version"], "0.2.0");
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
    assert!(obj.starts_with("# Muslin 0.2.0 cloth mesh\n"));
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
    assert!(svg.contains("SOFTWARE PREVIEW / v0.2.0"));

    // Export and render from the saved result must reproduce the same files.
    let export_out = run_ok(
        &dir,
        &["export", "out/drape.sim.json", "--obj", "out/exported.obj"],
    );
    assert!(export_out.contains("Exported OBJ: out/exported.obj"));
    assert_eq!(
        fs::read_to_string(dir.join("out/exported.obj")).unwrap(),
        obj,
        "export from the saved result must match the direct OBJ output"
    );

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
        fs::read_to_string(dir.join("out/drape.obj")).unwrap(),
        fs::read_to_string(dir.join("out/exported.obj")).unwrap()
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
    assert_eq!(responses[0]["result"]["serverInfo"]["version"], "0.2.0");
    assert_eq!(responses[0]["result"]["protocolVersion"], "2025-06-18");
    assert_eq!(
        responses[1]["result"]["tools"].as_array().unwrap().len(),
        12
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
            "120",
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
            "120",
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
        fs::read_to_string(dir.join("tshirt.obj")).unwrap(),
        fs::read_to_string(dir.join("exported.obj")).unwrap()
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
