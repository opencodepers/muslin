use muslin_core::templates::{create_pattern, TemplateKind};
use muslin_mcp::{
    McpServer, LATEST_PROTOCOL_VERSION, SERVER_NAME, SUPPORTED_PROTOCOL_VERSIONS, TOOL_NAMES,
};
use serde_json::{json, Value};
use std::fs;
use std::io::Cursor;
use std::path::PathBuf;
use std::time::{SystemTime, UNIX_EPOCH};

fn temp_dir(tag: &str) -> PathBuf {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    let dir = std::env::temp_dir().join(format!("muslin-mcp-{tag}-{}-{nanos}", std::process::id()));
    fs::create_dir_all(&dir).unwrap();
    dir
}

fn request(server: &mut McpServer, id: u64, method: &str, params: Value) -> Value {
    let line = json!({
        "jsonrpc": "2.0",
        "id": id,
        "method": method,
        "params": params
    })
    .to_string();
    let response = server
        .handle_line(&line)
        .unwrap_or_else(|| panic!("expected a response for {method}"));
    let value: Value = serde_json::from_str(&response).unwrap();
    assert_eq!(value["jsonrpc"], "2.0");
    assert_eq!(value["id"], id);
    value
}

fn call_tool(server: &mut McpServer, id: u64, name: &str, arguments: Value) -> Value {
    let response = request(
        server,
        id,
        "tools/call",
        json!({ "name": name, "arguments": arguments }),
    );
    response["result"].clone()
}

fn ok_tool(server: &mut McpServer, id: u64, name: &str, arguments: Value) -> Value {
    let result = call_tool(server, id, name, arguments);
    assert_eq!(result["isError"], false, "tool {name} failed: {result}");
    let content = result["content"][0]["text"].as_str().unwrap();
    assert!(!content.is_empty());
    result["structuredContent"].clone()
}

fn tool_error(server: &mut McpServer, id: u64, name: &str, arguments: Value) -> String {
    let result = call_tool(server, id, name, arguments);
    assert_eq!(
        result["isError"], true,
        "tool {name} unexpectedly succeeded: {result}"
    );
    result["content"][0]["text"].as_str().unwrap().to_owned()
}

#[test]
fn initialize_negotiates_protocol_and_reports_server_info() {
    let mut server = McpServer::new();
    let response = request(
        &mut server,
        1,
        "initialize",
        json!({
            "protocolVersion": "2025-06-18",
            "capabilities": {},
            "clientInfo": { "name": "test-client", "version": "1.0" }
        }),
    );
    let result = &response["result"];
    assert_eq!(result["protocolVersion"], "2025-06-18");
    assert_eq!(result["serverInfo"]["name"], SERVER_NAME);
    assert_eq!(result["serverInfo"]["version"], env!("CARGO_PKG_VERSION"));
    assert_eq!(result["capabilities"]["tools"]["listChanged"], false);

    let old = request(
        &mut server,
        2,
        "initialize",
        json!({ "protocolVersion": "2024-11-05" }),
    );
    assert_eq!(old["result"]["protocolVersion"], "2024-11-05");

    let unknown = request(
        &mut server,
        3,
        "initialize",
        json!({ "protocolVersion": "2099-01-01" }),
    );
    assert_eq!(
        unknown["result"]["protocolVersion"],
        LATEST_PROTOCOL_VERSION
    );
    assert!(SUPPORTED_PROTOCOL_VERSIONS.contains(&"2024-11-05"));

    // Notifications and ping.
    let notification =
        json!({ "jsonrpc": "2.0", "method": "notifications/initialized" }).to_string();
    assert!(server.handle_line(&notification).is_none());
    let pong = request(&mut server, 4, "ping", json!({}));
    assert_eq!(pong["result"], json!({}));

    // Protocol errors.
    let unknown_method = request(&mut server, 5, "does/not/exist", json!({}));
    assert_eq!(unknown_method["error"]["code"], -32601);
    let parse_error: Value =
        serde_json::from_str(&server.handle_line("{not json").unwrap()).unwrap();
    assert_eq!(parse_error["error"]["code"], -32700);
    assert!(parse_error["id"].is_null());
    let invalid_request: Value =
        serde_json::from_str(&server.handle_line(r#"{"jsonrpc":"2.0","id":6}"#).unwrap()).unwrap();
    assert_eq!(invalid_request["error"]["code"], -32600);
}

#[test]
fn tools_list_exposes_expected_schemas() {
    let mut server = McpServer::new();
    let response = request(&mut server, 1, "tools/list", json!({}));
    let tools = response["result"]["tools"].as_array().unwrap();
    let names: Vec<&str> = tools.iter().map(|t| t["name"].as_str().unwrap()).collect();
    assert_eq!(names, TOOL_NAMES);
    for tool in tools {
        assert!(tool["description"].as_str().unwrap().len() > 20);
        assert_eq!(tool["inputSchema"]["type"], "object");
        assert!(tool["inputSchema"]["properties"].is_object());
        assert_eq!(tool["inputSchema"]["additionalProperties"], false);
    }
    let by_name = |name: &str| tools.iter().find(|t| t["name"] == name).unwrap();
    assert_eq!(
        by_name("add_panel")["inputSchema"]["required"],
        json!(["id", "width_mm", "height_mm"])
    );
    assert_eq!(
        by_name("create_pattern")["inputSchema"]["properties"]["template"]["enum"],
        json!(["drape", "panel", "tshirt", "layered", "stack", "ensemble"])
    );
}

#[test]
fn full_pattern_simulation_export_and_render_flow() {
    let dir = temp_dir("flow");
    let mut server = McpServer::new();

    let state = ok_tool(&mut server, 1, "get_state", json!({}));
    assert_eq!(state["pattern_loaded"], false);
    assert_eq!(state["simulation"]["available"], false);
    assert_eq!(state["server"]["name"], SERVER_NAME);

    let created = ok_tool(
        &mut server,
        2,
        "create_pattern",
        json!({ "template": "panel", "name": "MCP test panel" }),
    );
    assert_eq!(created["created"], true);
    assert_eq!(created["pattern"]["piece_count"], 1);
    assert_eq!(created["pattern"]["total_area_m2"], 0.12);

    let pattern = ok_tool(&mut server, 3, "get_pattern", json!({}));
    assert_eq!(pattern["pattern"]["pieces"][0]["id"], "panel");
    assert_eq!(
        pattern["pattern"]["pieces"][0]["outline"]["segments"]
            .as_array()
            .unwrap()
            .len(),
        4
    );
    assert_eq!(pattern["pattern"]["pins"][0]["target"]["kind"], "seam");

    let added = ok_tool(
        &mut server,
        4,
        "add_panel",
        json!({
            "id": "wing",
            "name": "Right wing",
            "width_mm": 300.0,
            "height_mm": 400.0,
            "x_mm": 150.0,
            "y_mm": 0.0
        }),
    );
    assert_eq!(added["pattern"]["piece_count"], 2);
    assert_eq!(added["piece"]["id"], "wing");

    let sewn = ok_tool(
        &mut server,
        5,
        "add_sewing",
        json!({
            "id": "side-seam",
            "name": "Side seam",
            "piece_a": "panel",
            "seam_a": "right",
            "piece_b": "wing",
            "seam_b": "left",
            "reverse_b": true
        }),
    );
    assert_eq!(sewn["pattern"]["sewing_count"], 1);
    assert_eq!(sewn["sewing"]["reverse_b"], true);

    let pattern_path = dir.join("edited.muslin");
    let saved = ok_tool(
        &mut server,
        6,
        "save_pattern",
        json!({ "path": pattern_path.to_string_lossy() }),
    );
    assert_eq!(saved["pattern"]["piece_count"], 2);
    assert!(pattern_path.exists());

    let opened = ok_tool(
        &mut server,
        7,
        "open_pattern",
        json!({ "path": pattern_path.to_string_lossy() }),
    );
    assert_eq!(opened["pattern"]["sewing_count"], 1);
    let state = ok_tool(&mut server, 8, "get_state", json!({}));
    assert_eq!(state["pattern_loaded"], true);
    assert_eq!(state["pattern"]["piece_count"], 2);
    assert_eq!(state["simulation"]["available"], false);

    let before_sim = tool_error(
        &mut server,
        9,
        "export_obj",
        json!({ "path": dir.join("x.obj").to_string_lossy() }),
    );
    assert!(before_sim.contains("No simulation result"), "{before_sim}");

    let simulated = ok_tool(
        &mut server,
        10,
        "run_simulation",
        json!({ "steps": 12, "spacing_mm": 40.0, "substeps": 1, "iterations": 4 }),
    );
    assert_eq!(simulated["stale"], false);
    let summary = &simulated["summary"];
    assert_eq!(summary["step_count"], 12);
    assert_eq!(summary["pattern_name"], "MCP test panel");
    assert!(summary["particle_count"].as_u64().unwrap() > 20);
    assert!(summary["triangle_count"].as_u64().unwrap() > 20);
    assert_eq!(summary["sewing_relation_count"], 1);
    assert!(summary["stitch_constraint_count"].as_u64().unwrap() > 0);
    let particle_count = summary["particle_count"].as_u64().unwrap();
    let triangle_count = summary["triangle_count"].as_u64().unwrap();

    let state = ok_tool(&mut server, 11, "get_state", json!({}));
    assert_eq!(state["simulation"]["available"], true);
    assert_eq!(state["simulation"]["stale"], false);
    assert_eq!(state["simulation"]["summary"]["step_count"], 12);

    let obj_path = dir.join("out").join("edited.obj");
    let exported = ok_tool(
        &mut server,
        12,
        "export_obj",
        json!({ "path": obj_path.to_string_lossy() }),
    );
    assert_eq!(exported["format"], "obj");
    assert_eq!(exported["vertices"], particle_count);
    assert_eq!(exported["triangles"], triangle_count);
    assert!(exported["bytes"].as_u64().unwrap() > 1000);
    assert_eq!(exported["stale"], false);
    let obj_text = fs::read_to_string(&obj_path).unwrap();
    assert!(obj_text.contains("o muslin_cloth"));
    assert!(obj_text.lines().any(|l| l == "g panel"));
    assert!(obj_text.lines().any(|l| l == "g wing"));
    assert_eq!(
        obj_text.lines().filter(|l| l.starts_with("f ")).count() as u64,
        triangle_count
    );

    let svg_path = dir.join("out").join("edited.svg");
    let rendered = ok_tool(
        &mut server,
        13,
        "render_preview",
        json!({ "path": svg_path.to_string_lossy(), "width": 480, "height": 320 }),
    );
    assert_eq!(rendered["format"], "svg");
    assert_eq!(rendered["width"], 480);
    assert_eq!(rendered["height"], 320);
    assert!(rendered["bytes"].as_u64().unwrap() > 1000);
    assert_eq!(rendered["stale"], false);
    let svg_text = fs::read_to_string(&svg_path).unwrap();
    assert!(svg_text.contains("<svg "));
    assert!(svg_text.contains("viewBox=\"0 0 480 320\""));
    assert!(svg_text.contains("MCP test panel"));

    // Editing after a simulation marks it stale but still allows exporting the old result.
    let added_again = ok_tool(
        &mut server,
        14,
        "add_panel",
        json!({ "id": "extra", "width_mm": 100.0, "height_mm": 100.0, "x_mm": 450.0 }),
    );
    assert_eq!(added_again["pattern"]["piece_count"], 3);
    let state = ok_tool(&mut server, 15, "get_state", json!({}));
    assert_eq!(state["simulation"]["available"], true);
    assert_eq!(state["simulation"]["stale"], true);
    let obj_path_2 = dir.join("out").join("stale.obj");
    let exported_again = ok_tool(
        &mut server,
        16,
        "export_obj",
        json!({ "path": obj_path_2.to_string_lossy() }),
    );
    assert_eq!(exported_again["stale"], true);

    // Creating a new pattern clears the simulation.
    let fresh = ok_tool(
        &mut server,
        17,
        "create_pattern",
        json!({ "template": "drape" }),
    );
    assert_eq!(fresh["pattern"]["piece_count"], 2);
    let state = ok_tool(&mut server, 18, "get_state", json!({}));
    assert_eq!(state["simulation"]["available"], false);
    assert_eq!(state["pattern"]["sewing_count"], 1);

    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn tool_and_argument_errors_are_explained() {
    let dir = temp_dir("errors");
    let mut server = McpServer::new();

    let no_pattern = tool_error(&mut server, 1, "run_simulation", json!({}));
    assert!(no_pattern.contains("No pattern is loaded"), "{no_pattern}");
    let no_pattern = tool_error(&mut server, 2, "get_pattern", json!({}));
    assert!(no_pattern.contains("No pattern is loaded"), "{no_pattern}");

    let unknown = request(
        &mut server,
        3,
        "tools/call",
        json!({ "name": "no_such_tool", "arguments": {} }),
    );
    assert_eq!(unknown["error"]["code"], -32602);
    assert!(unknown["error"]["message"]
        .as_str()
        .unwrap()
        .contains("Unknown tool"));

    let missing_name = request(&mut server, 4, "tools/call", json!({}));
    assert_eq!(missing_name["error"]["code"], -32602);

    // Invalid argument types and unknown arguments become tool errors, not crashes.
    let bad = tool_error(&mut server, 5, "create_pattern", json!({ "template": 5 }));
    assert!(
        bad.contains("Invalid arguments for tool 'create_pattern'"),
        "{bad}"
    );
    let bad = tool_error(&mut server, 6, "get_state", json!({ "extra": true }));
    assert!(bad.contains("Invalid arguments"), "{bad}");
    let bad = tool_error(
        &mut server,
        7,
        "create_pattern",
        json!({ "template": "jacket" }),
    );
    assert!(bad.contains("unknown template"), "{bad}");
    let bad = tool_error(&mut server, 8, "open_pattern", json!({ "path": "" }));
    assert!(bad.contains("must not be empty"), "{bad}");
    let missing = dir.join("does-not-exist.muslin");
    let bad = tool_error(
        &mut server,
        9,
        "open_pattern",
        json!({ "path": missing.to_string_lossy() }),
    );
    assert!(bad.contains("I/O error"), "{bad}");

    ok_tool(
        &mut server,
        10,
        "create_pattern",
        json!({ "template": "panel" }),
    );
    let bad = tool_error(
        &mut server,
        11,
        "add_panel",
        json!({ "id": "panel", "width_mm": 100.0, "height_mm": 100.0 }),
    );
    assert!(bad.contains("already exists"), "{bad}");
    let bad = tool_error(
        &mut server,
        12,
        "add_panel",
        json!({ "id": "x", "width_mm": "wide", "height_mm": 100.0 }),
    );
    assert!(bad.contains("Invalid arguments"), "{bad}");
    let bad = tool_error(
        &mut server,
        13,
        "add_sewing",
        json!({
            "id": "bad-seam",
            "piece_a": "panel",
            "seam_a": "right",
            "piece_b": "panel",
            "seam_b": "missing"
        }),
    );
    assert!(bad.contains("unknown seam 'missing'"), "{bad}");
    let state = ok_tool(&mut server, 14, "get_state", json!({}));
    assert_eq!(state["pattern"]["sewing_count"], 0);
    assert_eq!(state["pattern"]["piece_count"], 1);

    let bad = tool_error(&mut server, 15, "run_simulation", json!({ "steps": 0 }));
    assert!(bad.contains("steps must be between"), "{bad}");
    let bad = tool_error(
        &mut server,
        16,
        "run_simulation",
        json!({ "spacing_mm": 0.1 }),
    );
    assert!(bad.contains("spacing_mm"), "{bad}");
    let bad = tool_error(
        &mut server,
        17,
        "render_preview",
        json!({ "path": dir.join("x.svg").to_string_lossy(), "width": 320, "height": 240 }),
    );
    assert!(bad.contains("No simulation result"), "{bad}");

    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn stdio_stream_answers_requests_and_ignores_notifications() {
    let mut server = McpServer::new();
    let input = [
        json!({ "jsonrpc": "2.0", "id": 1, "method": "initialize", "params": { "protocolVersion": "2025-06-18" } }).to_string(),
        json!({ "jsonrpc": "2.0", "method": "notifications/initialized" }).to_string(),
        String::new(),
        json!({ "jsonrpc": "2.0", "id": 2, "method": "tools/list" }).to_string(),
        json!({ "jsonrpc": "2.0", "id": 3, "method": "tools/call", "params": { "name": "get_state", "arguments": {} } }).to_string(),
    ]
    .join("\n");
    let mut reader = Cursor::new(input.into_bytes());
    let mut output: Vec<u8> = Vec::new();
    server.serve(&mut reader, &mut output).unwrap();
    let text = String::from_utf8(output).unwrap();
    assert!(text.ends_with('\n'));
    let lines: Vec<&str> = text.lines().collect();
    assert_eq!(lines.len(), 3, "expected one line per request, got: {text}");
    let responses: Vec<Value> = lines
        .iter()
        .map(|line| serde_json::from_str(line).unwrap())
        .collect();
    assert_eq!(responses[0]["id"], 1);
    assert_eq!(responses[0]["result"]["serverInfo"]["name"], SERVER_NAME);
    assert_eq!(responses[1]["id"], 2);
    assert_eq!(
        responses[1]["result"]["tools"].as_array().unwrap().len(),
        TOOL_NAMES.len()
    );
    assert_eq!(responses[2]["id"], 3);
    assert_eq!(responses[2]["result"]["isError"], false);
    assert_eq!(
        responses[2]["result"]["structuredContent"]["pattern_loaded"],
        false
    );
}

#[test]
fn cli_can_preload_a_pattern_file_into_a_new_session() {
    let dir = temp_dir("preload");
    let path = dir.join("drape.muslin");
    create_pattern(TemplateKind::Drape, Some("Preloaded drape"))
        .save(&path)
        .unwrap();
    let mut server = McpServer::new();
    let summary = server.open_pattern_file(&path).unwrap();
    assert_eq!(summary.name, "Preloaded drape");
    assert_eq!(summary.piece_count, 2);
    assert!(server.pattern().is_some());
    assert!(server.last_result().is_none());
    let state = ok_tool(&mut server, 1, "get_state", json!({}));
    assert_eq!(state["pattern_loaded"], true);
    assert_eq!(state["pattern"]["name"], "Preloaded drape");
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn edit_piece_tshirt_avatar_and_render_viewport_flow() {
    let dir = temp_dir("edit-tshirt");
    let mut server = McpServer::new();
    let created = ok_tool(
        &mut server,
        1,
        "create_pattern",
        json!({ "template": "tshirt", "name": "MCP tee" }),
    );
    assert_eq!(created["pattern"]["piece_count"], 4);
    assert_eq!(created["pattern"]["sewing_count"], 10);

    let simulated = ok_tool(
        &mut server,
        2,
        "run_simulation",
        json!({
            "avatar": true, "steps": 60, "spacing_mm": 30.0, "substeps": 2, "iterations": 10
        }),
    );
    assert_eq!(simulated["stale"], false);
    let summary = &simulated["summary"];
    assert_eq!(summary["pattern_name"], "MCP tee");
    assert_eq!(summary["sewing_relation_count"], 10);
    assert!(summary["bounds_max_m"][1].as_f64().unwrap() > 1.2);
    assert!(summary["stitch_gap_max_mm"].as_f64().unwrap() < 5.0);

    let png_path = dir.join("viewport.png");
    let result = call_tool(
        &mut server,
        3,
        "render_viewport",
        json!({
            "path": png_path.to_string_lossy(), "width": 320, "height": 400,
            "yaw_deg": 20.0, "pitch_deg": 6.0
        }),
    );
    if result["isError"] == false {
        let rendered = result["structuredContent"].clone();
        assert_eq!(rendered["format"], "png");
        assert_eq!(rendered["width"], 320);
        assert_eq!(rendered["height"], 400);
        assert!(rendered["bytes"].as_u64().unwrap() > 5000);
        assert!(!rendered["adapter"].as_str().unwrap().is_empty());
        let png = fs::read(&png_path).unwrap();
        assert_eq!(&png[..8], b"\x89PNG\r\n\x1a\n");
    } else {
        let message = result["content"][0]["text"].as_str().unwrap();
        assert!(
            message.contains("no graphics adapter") || message.contains("creating wgpu renderer"),
            "render_viewport failed unexpectedly: {message}"
        );
    }

    let renamed = ok_tool(
        &mut server,
        4,
        "edit_piece",
        json!({ "piece": "front", "action": "rename", "name": "Front panel" }),
    );
    assert_eq!(renamed["detail"], "renamed to 'Front panel'");

    let moved = ok_tool(
        &mut server,
        5,
        "edit_piece",
        json!({
            "piece": "front", "action": "set_point", "segment": "side_left",
            "field": "to", "x": -470.0, "y": 390.0
        }),
    );
    assert!(moved["detail"].as_str().unwrap().contains("moved point"));

    let split = ok_tool(
        &mut server,
        6,
        "edit_piece",
        json!({ "piece": "front", "action": "add_point", "segment": "bottom", "t": 0.5 }),
    );
    assert!(split["detail"].as_str().unwrap().contains("bottom_1"));

    let cubic = ok_tool(
        &mut server,
        7,
        "edit_piece",
        json!({ "piece": "front", "action": "set_segment_kind", "segment": "bottom", "kind": "cubic" }),
    );
    assert!(cubic["detail"].as_str().unwrap().contains("Cubic"));

    let seam = ok_tool(
        &mut server,
        8,
        "edit_piece",
        json!({
            "piece": "front", "action": "add_seam", "seam_id": "hem",
            "seam_name": "Hem", "segments": ["bottom"]
        }),
    );
    assert!(seam["detail"].as_str().unwrap().contains("hem"));

    let line = ok_tool(
        &mut server,
        9,
        "edit_piece",
        json!({
            "piece": "front", "action": "add_internal_line", "line_id": "d1",
            "line_kind": "dart", "start_x": -240.0, "start_y": 100.0,
            "end_x": -240.0, "end_y": 220.0
        }),
    );
    assert!(line["detail"].as_str().unwrap().contains("d1"));
    ok_tool(
        &mut server,
        10,
        "edit_piece",
        json!({ "piece": "front", "action": "remove_internal_line", "line_id": "d1" }),
    );
    ok_tool(
        &mut server,
        11,
        "edit_piece",
        json!({ "piece": "front", "action": "remove_seam", "seam_id": "hem" }),
    );
    let removed = ok_tool(
        &mut server,
        12,
        "edit_piece",
        json!({ "piece": "front", "action": "remove_point", "segment": "bottom_1" }),
    );
    assert!(removed["detail"]
        .as_str()
        .unwrap()
        .contains("removed vertex"));

    let bad = tool_error(
        &mut server,
        13,
        "edit_piece",
        json!({ "piece": "front", "action": "explode" }),
    );
    assert!(bad.contains("unknown edit_piece action"), "{bad}");
    let bad = tool_error(
        &mut server,
        14,
        "edit_piece",
        json!({ "piece": "front", "action": "set_point", "field": "c1", "segment": "side_left", "x": 0.0, "y": 0.0 }),
    );
    assert!(bad.contains("convert it to cubic"), "{bad}");

    // Editing after a simulation marks it stale.
    let state = ok_tool(&mut server, 15, "get_state", json!({}));
    assert_eq!(state["simulation"]["stale"], true);
    let pattern = ok_tool(&mut server, 16, "get_pattern", json!({}));
    assert_eq!(pattern["pattern"]["pieces"][0]["name"], "Front panel");
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn v03_layered_physics_edits_and_exports_work() {
    let dir = temp_dir("v03-mcp");
    let mut server = McpServer::new();
    let created = ok_tool(
        &mut server,
        1,
        "create_pattern",
        json!({ "template": "layered", "name": "MCP layered" }),
    );
    assert_eq!(created["pattern"]["piece_count"], 8);
    assert_eq!(created["pattern"]["pleat_count"], 6);
    assert_eq!(created["pattern"]["tack_count"], 4);

    let simulated = ok_tool(
        &mut server,
        2,
        "run_simulation",
        json!({
            "avatar": true, "steps": 16, "spacing_mm": 65.0, "iterations": 5,
            "fabric": "wool", "self_collision": true, "layer_gap_mm": 3.0,
            "wind_speed_m_s": 4.0, "wind_direction": [1.0, 0.0, 0.0],
            "wind_gust_m_s": 1.0, "pressure_pa": 12.0,
            "pressure_pieces": ["jacket_front", "jacket_back"],
            "body_size": "l", "body_pose": "arms_down", "frame_stride": 8
        }),
    );
    assert_eq!(simulated["stale"], false, "{simulated}");
    assert_eq!(simulated["summary"]["fabric"], "wool");
    assert_eq!(simulated["summary"]["body_size"], "large");
    assert_eq!(simulated["summary"]["body_pose"], "arms_down");
    assert_eq!(simulated["summary"]["pressure_pa"], 12.0);
    assert!(simulated["frames_captured"].as_u64().unwrap() >= 2);

    let gltf_path = dir.join("cloth.gltf");
    let glb_path = dir.join("cloth.glb");
    let retopo_path = dir.join("cloth.retopo.obj");
    let cache_path = dir.join("cache.json");
    let frames_dir = dir.join("frames");
    for (id, format, path) in [
        (3, "gltf", &gltf_path),
        (4, "glb", &glb_path),
        (5, "retopo", &retopo_path),
        (6, "animation_cache", &cache_path),
        (7, "obj_frames", &frames_dir),
    ] {
        let exported = ok_tool(
            &mut server,
            id,
            "export_mesh",
            json!({ "path": path.to_string_lossy(), "format": format }),
        );
        assert!(
            exported["bytes"].as_u64().unwrap() > 100,
            "{format}: {exported}"
        );
    }
    assert_eq!(&fs::read(&glb_path).unwrap()[..4], b"glTF");
    let gltf: Value = serde_json::from_str(&fs::read_to_string(&gltf_path).unwrap()).unwrap();
    assert!(gltf["meshes"][0]["primitives"][0]["targets"].is_array());
    assert!(fs::read_to_string(&retopo_path).unwrap().contains("vt "));
    assert_eq!(
        serde_json::from_str::<Value>(&fs::read_to_string(&cache_path).unwrap()).unwrap()["format"],
        "muslin-animation-cache"
    );
    assert!(fs::read_dir(&frames_dir).unwrap().next().is_some());

    let layered_edit = ok_tool(
        &mut server,
        8,
        "edit_piece",
        json!({ "piece": "collar_front", "action": "set_layer", "layer": 5 }),
    );
    assert_eq!(layered_edit["detail"], "set layer to 5");
    let tack = ok_tool(
        &mut server,
        9,
        "edit_piece",
        json!({
            "piece": "skirt_front", "action": "add_tack", "tack_id": "mcp-tack",
            "point_x": -240.0, "point_y": 300.0, "target_piece": "shirt_front",
            "target_x": -240.0, "target_y": 300.0
        }),
    );
    assert_eq!(tack["detail"], "added tack 'mcp-tack'");
    let pleat = ok_tool(
        &mut server,
        10,
        "edit_piece",
        json!({
            "piece": "skirt_front", "action": "add_pleat", "pleat_id": "mcp-pleat",
            "start_x": -240.0, "start_y": 120.0, "end_x": -240.0, "end_y": 360.0,
            "width_mm": 40.0, "depth_mm": 12.0
        }),
    );
    assert_eq!(pleat["detail"], "added pleat 'mcp-pleat'");
    let removed = ok_tool(
        &mut server,
        11,
        "edit_piece",
        json!({ "piece": "collar_back", "action": "remove_piece" }),
    );
    assert!(removed["detail"]
        .as_str()
        .unwrap()
        .contains("removed piece"));
    assert_eq!(removed["pattern"]["piece_count"], 7);
    let bad = tool_error(
        &mut server,
        12,
        "export_mesh",
        json!({ "path": dir.join("x.txt").to_string_lossy(), "format": "step" }),
    );
    assert!(bad.contains("unknown format"), "{bad}");
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn v04_design_prompt_sketch_review_accept_loop_and_exports_work() {
    let dir = temp_dir("v04-mcp");
    let mut server = McpServer::new();

    // Without a draft, review and accept fail clearly.
    let bad = tool_error(&mut server, 1, "review_design", json!({}));
    assert!(bad.contains("No design draft"), "{bad}");
    let bad = tool_error(&mut server, 2, "accept_design", json!({}));
    assert!(bad.contains("No design draft"), "{bad}");

    // Prompt design creates a review draft only; the active pattern stays empty.
    let draft = ok_tool(
        &mut server,
        3,
        "design_from_prompt",
        json!({ "prompt": "pleated midi skirt in denim" }),
    );
    assert_eq!(draft["accepted"], false);
    assert_eq!(draft["pattern_summary"]["piece_count"], 2);
    assert_eq!(draft["pattern_summary"]["sewing_count"], 2);
    assert_eq!(draft["sewing_plan"]["pairs"].as_array().unwrap().len(), 2);
    assert_eq!(
        draft["sewing_plan"]["mismatches"].as_array().unwrap().len(),
        0
    );
    let summary = draft["understanding"]["summary"].as_str().unwrap();
    assert!(
        summary.contains("skirt") && summary.contains("denim"),
        "{summary}"
    );
    let fields = draft["understanding"]["fields"].as_array().unwrap();
    assert!(fields
        .iter()
        .any(|f| f["field"] == "fabric" && f["value"] == "denim"));
    assert!(fields
        .iter()
        .any(|f| f["field"] == "colour" && f["value"] == "indigo"));
    let state = ok_tool(&mut server, 4, "get_state", json!({}));
    assert_eq!(state["pattern_loaded"], false);

    let reviewed = ok_tool(&mut server, 5, "review_design", json!({}));
    assert_eq!(reviewed["pattern_summary"]["piece_count"], 2);
    assert!(reviewed["review"].as_array().unwrap().len() > 4);

    let accepted = ok_tool(
        &mut server,
        6,
        "accept_design",
        json!({ "name": "MCP pleated skirt" }),
    );
    assert_eq!(accepted["accepted"], true);
    assert_eq!(accepted["pattern"]["name"], "MCP pleated skirt");
    let state = ok_tool(&mut server, 7, "get_state", json!({}));
    assert_eq!(state["pattern_loaded"], true);
    assert_eq!(state["pattern"]["piece_count"], 2);

    let plan = ok_tool(
        &mut server,
        8,
        "propose_sewing",
        json!({ "tolerance_percent": 15.0, "apply": true }),
    );
    assert_eq!(plan["plan"]["pairs"].as_array().unwrap().len(), 2);
    assert_eq!(plan["stale"], false);

    let simulated = ok_tool(
        &mut server,
        9,
        "simulate_design",
        json!({
            "max_iterations": 1, "steps": 5, "spacing_mm": 95.0,
            "substeps": 1, "iterations": 2
        }),
    );
    assert_eq!(simulated["stale"], false);
    let iterations = simulated["fit_report"]["iterations"].as_array().unwrap();
    assert_eq!(iterations.len(), 2);
    assert!(simulated["fit_report"]["best_iteration"].as_u64().unwrap() < 2);
    assert!(simulated["fit_report"]["iterations"][1]["adjustment"]["reason"].is_string());
    assert!(simulated["summary"]["particle_count"].as_u64().unwrap() > 0);
    assert_eq!(simulated["pattern"]["name"], "MCP pleated skirt");

    let obj_path = dir.join("design.obj");
    let glb_path = dir.join("design.glb");
    let gltf_path = dir.join("design.gltf");
    let retopo_path = dir.join("design-retopo.obj");
    for (id, format, path) in [
        (10, "obj", &obj_path),
        (11, "gltf", &gltf_path),
        (12, "glb", &glb_path),
        (13, "retopo", &retopo_path),
    ] {
        let exported = ok_tool(
            &mut server,
            id,
            "export_mesh",
            json!({ "path": path.to_string_lossy(), "format": format }),
        );
        assert!(
            exported["bytes"].as_u64().unwrap() > 100,
            "{format}: {exported}"
        );
    }
    assert_eq!(&fs::read(&glb_path).unwrap()[..4], b"glTF");
    let gltf: Value = serde_json::from_str(&fs::read_to_string(&gltf_path).unwrap()).unwrap();
    assert!(gltf["meshes"][0]["primitives"][0]["attributes"]["TEXCOORD_0"].is_number());
    assert!(fs::read_to_string(&retopo_path).unwrap().contains("vt "));
    assert!(fs::read_to_string(&obj_path)
        .unwrap()
        .starts_with("# Muslin"));

    // Structured spec from an external agent.
    let spec = ok_tool(
        &mut server,
        14,
        "design_from_spec",
        json!({
            "spec": {
                "garment": "skirt", "length": "midi", "fit": "pleated", "pleats": 6,
                "fabric": "denim", "colour": "indigo", "ease_mm": 140.0, "length_scale": 1.0,
                "sleeves": "sleeveless", "neckline": "not_applicable", "collar": "none"
            }
        }),
    );
    assert_eq!(spec["spec"]["pleats"], 6);
    assert_eq!(spec["pattern_summary"]["pleat_count"], 6);
    assert_eq!(spec["validation"]["validated"], true);
    assert_eq!(spec["source"]["kind"], "spec");
    let aline = ok_tool(
        &mut server,
        20,
        "design_from_spec",
        json!({
            "spec": {
                "garment": "dress", "length": "midi", "fit": "aline", "pleats": 0,
                "fabric": "silk", "colour": "ivory", "ease_mm": 110.0, "length_scale": 1.0,
                "sleeves": "short", "neckline": "v_neck", "collar": "none"
            }
        }),
    );
    assert_eq!(aline["spec"]["fit"], "aline");
    assert_eq!(aline["validation"]["validated"], true);

    // Sketch design from the shipped PNG sample.
    let sketch_path = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../examples/sketch-dress.png");
    let sketch = ok_tool(
        &mut server,
        15,
        "design_from_sketch",
        json!({ "path": sketch_path.to_string_lossy() }),
    );
    assert_eq!(sketch["trace"]["format"], "png");
    assert_eq!(sketch["trace"]["back_proposed"], true);
    assert_eq!(sketch["pattern_summary"]["piece_count"], 2);
    let accepted_sketch = ok_tool(&mut server, 16, "accept_design", json!({}));
    assert_eq!(accepted_sketch["accepted"], true);
    let simulated = ok_tool(
        &mut server,
        17,
        "simulate_design",
        json!({ "max_iterations": 0, "steps": 4, "spacing_mm": 95.0, "substeps": 1, "iterations": 2 }),
    );
    assert_eq!(
        simulated["fit_report"]["iterations"]
            .as_array()
            .unwrap()
            .len(),
        1
    );
    assert!(simulated["summary"]["particle_count"].as_u64().unwrap() > 0);

    // Reject an unparseable prompt and a malformed sketch.
    let bad = tool_error(
        &mut server,
        18,
        "design_from_prompt",
        json!({ "prompt": "make me something nice" }),
    );
    assert!(bad.contains("garment"), "{bad}");
    let bad = tool_error(
        &mut server,
        19,
        "design_from_sketch",
        json!({ "path": dir.join("missing.png").to_string_lossy() }),
    );
    assert!(!bad.is_empty());
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn v05_custom_avatar_fabric_pressure_solver_and_regression_tool_work() {
    let dir = temp_dir("v05");
    let mut server = McpServer::new();
    ok_tool(
        &mut server,
        1,
        "create_pattern",
        json!({ "template": "tshirt", "name": "v05 tee" }),
    );
    let simulated = ok_tool(
        &mut server,
        2,
        "run_simulation",
        json!({
            "avatar": true,
            "steps": 6,
            "spacing_mm": 55.0,
            "substeps": 1,
            "iterations": 4,
            "avatar_measurements": {
                "height_cm": 182.0,
                "chest_cm": 104.0,
                "waist_cm": 88.0,
                "hip_cm": 106.0
            },
            "pose_blend": { "from": "a_pose", "to": "t_pose", "t": 0.25 },
            "piece_fabrics": { "front": "silk" },
            "pressure_pa": 150.0,
            "pressure_mode": "implicit",
            "solver": "xpbd"
        }),
    );
    assert_eq!(simulated["summary"]["pressure_mode"], "implicit");
    assert_eq!(simulated["summary"]["solver"], "xpbd");

    let bad = tool_error(
        &mut server,
        3,
        "run_simulation",
        json!({
            "steps": 4,
            "avatar_measurements": {
                "height_cm": 5.0,
                "chest_cm": 98.0,
                "waist_cm": 82.0,
                "hip_cm": 100.0
            }
        }),
    );
    assert!(
        bad.contains("height_cm") || bad.contains("measurement"),
        "{bad}"
    );
    let bad = tool_error(
        &mut server,
        4,
        "run_simulation",
        json!({ "steps": 4, "piece_fabrics": { "not_a_piece": "silk" } }),
    );
    assert!(bad.contains("not_a_piece"), "{bad}");

    let pattern_path = dir.join("tee.muslin");
    ok_tool(
        &mut server,
        5,
        "save_pattern",
        json!({ "path": pattern_path.to_string_lossy() }),
    );
    fs::write(
        dir.join("tee.scene.json"),
        json!({
            "name": "mcp_regression_scene",
            "description": "MCP regression check",
            "pattern": "tee.muslin",
            "config": {
                "avatar": false,
                "steps": 4,
                "spacing_mm": 55.0,
                "substeps": 1,
                "iterations": 4
            }
        })
        .to_string(),
    )
    .unwrap();
    let regression = ok_tool(
        &mut server,
        6,
        "run_regression",
        json!({ "dir": dir.to_string_lossy(), "runs": 2 }),
    );
    assert_eq!(regression["all_deterministic"], true);
    assert_eq!(regression["all_stable"], true);
    assert_eq!(regression["report"]["scenes"][0]["deterministic"], true);
    assert_eq!(
        regression["report"]["scenes"][0]["run_hashes"][0],
        regression["report"]["scenes"][0]["run_hashes"][1]
    );

    assert_eq!(
        regression["report"]["muslin_version"],
        env!("CARGO_PKG_VERSION")
    );
    let tools = ok_tool(&mut server, 7, "get_state", json!({}));
    assert_eq!(tools["server"]["version"], env!("CARGO_PKG_VERSION"));
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn render_viewport_studio_options_and_turntable_flow() {
    let dir = temp_dir("studio-render");
    let mut server = McpServer::new();
    ok_tool(
        &mut server,
        1,
        "create_pattern",
        json!({ "template": "tshirt", "name": "Studio tee" }),
    );
    ok_tool(
        &mut server,
        2,
        "run_simulation",
        json!({
            "avatar": true, "steps": 8, "spacing_mm": 55.0, "substeps": 1, "iterations": 4
        }),
    );
    let png_path = dir.join("studio.png");
    let result = call_tool(
        &mut server,
        3,
        "render_viewport",
        json!({
            "path": png_path.to_string_lossy(),
            "width": 240,
            "height": 300,
            "camera_preset": "front",
            "orthographic": true,
            "fit_to_garment": true,
            "lighting": "dusk",
            "background": "clean",
            "floor_style": "plain",
            "fabric": "denim",
            "overlays": ["all"],
            "selected_piece": 0
        }),
    );
    if result["isError"] == false {
        let rendered = result["structuredContent"].clone();
        assert_eq!(rendered["format"], "png");
        assert_eq!(rendered["width"], 240);
        assert_eq!(rendered["height"], 300);
        assert!(rendered["bytes"].as_u64().unwrap() > 2000);
        let png = fs::read(&png_path).unwrap();
        assert_eq!(&png[..8], b"\x89PNG\r\n\x1a\n");
    } else {
        let message = result["content"][0]["text"].as_str().unwrap();
        assert!(
            message.contains("no graphics adapter") || message.contains("creating wgpu renderer"),
            "render_viewport studio failed unexpectedly: {message}"
        );
    }

    let frames_dir = dir.join("frames");
    let first_path = dir.join("first.png");
    let result = call_tool(
        &mut server,
        4,
        "render_viewport",
        json!({
            "path": first_path.to_string_lossy(),
            "width": 160,
            "height": 200,
            "turntable_frames": 3,
            "turntable_dir": frames_dir.to_string_lossy(),
            "turntable_prefix": "turn"
        }),
    );
    if result["isError"] == false {
        let rendered = result["structuredContent"].clone();
        assert_eq!(rendered["frames"], 3);
        for index in 0..3 {
            assert!(frames_dir.join(format!("turn_{index:03}.png")).exists());
        }
        assert!(first_path.exists());
    } else {
        let message = result["content"][0]["text"].as_str().unwrap();
        assert!(
            message.contains("no graphics adapter") || message.contains("creating wgpu renderer"),
            "render_viewport turntable failed unexpectedly: {message}"
        );
    }
    let bad = tool_error(
        &mut server,
        5,
        "render_viewport",
        json!({ "path": png_path.to_string_lossy(), "overlays": ["bogus"] }),
    );
    assert!(bad.contains("unknown overlay"), "{bad}");
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn v07_fbx_decimate_materials_uv_modes_and_import_mesh_round_trip() {
    let dir = temp_dir("v07-mcp");
    let mut server = McpServer::new();
    ok_tool(
        &mut server,
        1,
        "create_pattern",
        json!({ "template": "drape" }),
    );
    ok_tool(
        &mut server,
        2,
        "run_simulation",
        json!({ "steps": 8, "spacing_mm": 60.0, "fabric": "denim" }),
    );
    let fbx_path = dir.join("cloth.fbx");
    let exported = ok_tool(
        &mut server,
        3,
        "export_mesh",
        json!({
            "path": fbx_path.to_string_lossy(),
            "format": "fbx",
            "uv_mode": "seam-aware",
            "decimate": 24
        }),
    );
    assert_eq!(exported["detail"]["uv_method"], "seam_aware");
    let fbx = fs::read_to_string(&fbx_path).unwrap();
    assert!(fbx.contains("FBXVersion: 7400"));
    assert!(fbx.contains("LayerElementUV"));
    assert!(fbx.contains("Material::fabric_denim"));

    let gltf_path = dir.join("cloth.gltf");
    ok_tool(
        &mut server,
        4,
        "export_mesh",
        json!({
            "path": gltf_path.to_string_lossy(),
            "format": "gltf",
            "decimate": 24,
            "include_materials": true
        }),
    );
    let gltf: Value = serde_json::from_str(&fs::read_to_string(&gltf_path).unwrap()).unwrap();
    assert!(gltf.get("animations").is_none());
    assert!(gltf["materials"][0]["extensions"]["KHR_materials_sheen"].is_object());
    assert_eq!(gltf["extensionsUsed"][0], "KHR_materials_sheen");

    let imported_path = dir.join("imported.json");
    let imported = ok_tool(
        &mut server,
        5,
        "import_mesh",
        json!({
            "path": fbx_path.to_string_lossy(),
            "output": imported_path.to_string_lossy()
        }),
    );
    assert_eq!(imported["output_format"], "json");
    assert_eq!(imported["document"]["source_format"], "fbx_ascii");
    assert!(imported["document"]["triangles"].as_u64().unwrap() > 0);
    assert!(
        imported["document"]["uvs"].as_bool().unwrap(),
        "import must keep UVs"
    );
    assert!(imported_path.is_file());
    let bad = tool_error(
        &mut server,
        6,
        "export_mesh",
        json!({ "path": fbx_path.to_string_lossy(), "format": "fbx", "uv_mode": "bogus" }),
    );
    assert!(bad.contains("unknown UV method"), "{bad}");
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn v10_validate_library_and_remove_sewing_tools_work() {
    let dir = temp_dir("v10-tools");
    let lib = dir.join("library");
    let lib_str = lib.display().to_string();
    let mut server = McpServer::new();

    let created = ok_tool(
        &mut server,
        1,
        "create_pattern",
        json!({ "template": "tshirt", "name": "MCP v10 tee" }),
    );
    assert_eq!(created["pattern"]["piece_count"], 4);

    let edited = ok_tool(
        &mut server,
        2,
        "edit_piece",
        json!({ "piece": "front", "action": "set_segment_kind", "segment": "bottom", "kind": "cubic" }),
    );
    assert!(edited["detail"].as_str().unwrap().contains("Cubic"));

    let added = ok_tool(
        &mut server,
        3,
        "add_sewing",
        json!({ "id": "extra", "piece_a": "front", "seam_a": "shoulder_right", "piece_b": "back", "seam_b": "shoulder_right" }),
    );
    assert_eq!(added["sewing"]["id"], "extra");
    let removed = ok_tool(&mut server, 4, "remove_sewing", json!({ "id": "extra" }));
    assert_eq!(removed["removed"], "extra");
    assert_eq!(removed["pattern"]["sewing_count"], 10);
    let missing = tool_error(&mut server, 5, "remove_sewing", json!({ "id": "extra" }));
    assert!(missing.contains("not found"), "{missing}");

    let valid = ok_tool(&mut server, 6, "validate_pattern", json!({}));
    assert_eq!(valid["valid"], true);
    assert_eq!(valid["issue_count"], 0);

    let saved = ok_tool(
        &mut server,
        7,
        "pattern_library",
        json!({ "action": "save", "name": "MCP v10 tee", "dir": lib_str }),
    );
    assert_eq!(saved["entry"]["file"], "mcp-v10-tee");
    let listed = ok_tool(
        &mut server,
        8,
        "pattern_library",
        json!({ "action": "list", "dir": lib_str }),
    );
    assert_eq!(listed["entries"].as_array().unwrap().len(), 1);
    let opened = ok_tool(
        &mut server,
        9,
        "pattern_library",
        json!({ "action": "open", "name": "mcp-v10-tee", "dir": lib_str }),
    );
    assert_eq!(opened["pattern"]["name"], "MCP v10 tee");
    let removed_lib = ok_tool(
        &mut server,
        10,
        "pattern_library",
        json!({ "action": "remove", "name": "mcp-v10-tee", "dir": lib_str }),
    );
    assert!(removed_lib["path"]
        .as_str()
        .unwrap()
        .ends_with("mcp-v10-tee.muslin"));
    let empty = ok_tool(
        &mut server,
        11,
        "pattern_library",
        json!({ "action": "list", "dir": lib_str }),
    );
    assert!(empty["entries"].as_array().unwrap().is_empty());
    let bad_action = tool_error(
        &mut server,
        12,
        "pattern_library",
        json!({ "action": "bogus", "dir": lib_str }),
    );
    assert!(
        bad_action.contains("unknown pattern_library action"),
        "{bad_action}"
    );

    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn v11_sewing_stage_and_auto_fit_tools_work() {
    let mut server = McpServer::new();
    ok_tool(
        &mut server,
        1,
        "create_pattern",
        json!({ "template": "tshirt", "name": "MCP v11 tee" }),
    );

    let staged = ok_tool(
        &mut server,
        2,
        "set_sewing_stage",
        json!({ "id": "side-left", "stage": 1 }),
    );
    assert_eq!(staged["stage"], 1);
    assert_eq!(staged["pattern"]["sewing_stage_count"], 2);
    let missing = tool_error(
        &mut server,
        3,
        "set_sewing_stage",
        json!({ "id": "missing", "stage": 1 }),
    );
    assert!(missing.contains("not found"), "{missing}");

    let added = ok_tool(
        &mut server,
        4,
        "add_sewing",
        json!({
            "id": "extra",
            "piece_a": "front",
            "seam_a": "shoulder_right",
            "piece_b": "back",
            "seam_b": "shoulder_right",
            "stage": 2
        }),
    );
    assert_eq!(added["sewing"]["stage"], 2);
    ok_tool(&mut server, 5, "remove_sewing", json!({ "id": "extra" }));

    let simulated = ok_tool(
        &mut server,
        6,
        "run_simulation",
        json!({
            "avatar": true,
            "steps": 8,
            "spacing_mm": 90.0,
            "substeps": 1,
            "iterations": 4,
            "sewing_ramp_steps": 4
        }),
    );
    assert_eq!(simulated["summary"]["sewing_max_stage"], 1);
    assert_eq!(simulated["summary"]["sewing_ramp_steps"], 4);

    let fitted = ok_tool(
        &mut server,
        7,
        "auto_fit_pattern",
        json!({
            "max_iterations": 1,
            "steps": 8,
            "spacing_mm": 90.0,
            "substeps": 1,
            "iterations": 4
        }),
    );
    assert_eq!(fitted["stale"], false);
    let iterations = fitted["fit_report"]["iterations"].as_array().unwrap();
    assert!(!iterations.is_empty());
    assert_eq!(
        iterations
            .iter()
            .filter(|iteration| iteration["selected_as_best"] == true)
            .count(),
        1
    );
    assert!(fitted["summary"]["particle_count"].as_u64().unwrap() > 0);
    let state = ok_tool(&mut server, 8, "get_state", json!({}));
    assert_eq!(state["pattern_loaded"], true);
    assert_eq!(state["simulation"]["available"], true);
    assert_eq!(state["simulation"]["stale"], false);
}

#[test]
fn dart_manipulation_sewing_timing_and_quad_retopo_tools_work() {
    let mut server = McpServer::new();
    ok_tool(
        &mut server,
        1,
        "create_pattern",
        json!({ "template": "panel", "name": "MCP v13 dart" }),
    );
    let added = ok_tool(
        &mut server,
        2,
        "edit_piece",
        json!({
            "piece": "panel",
            "action": "add_dart",
            "line_id": "d1",
            "line_name": "Waist dart",
            "apex_x": 0.0,
            "apex_y": 120.0,
            "leg_a_x": -15.0,
            "leg_a_y": 280.0,
            "leg_b_x": 15.0,
            "leg_b_y": 280.0
        }),
    );
    assert!(added["detail"]
        .as_str()
        .unwrap()
        .contains("added full dart"));
    let edited = ok_tool(
        &mut server,
        3,
        "edit_piece",
        json!({
            "piece": "panel",
            "action": "set_dart",
            "line_id": "d1",
            "intake_mm": 36.0
        }),
    );
    assert!(edited["detail"]
        .as_str()
        .unwrap()
        .contains("updated full dart"));
    let rotated = ok_tool(
        &mut server,
        4,
        "edit_piece",
        json!({
            "piece": "panel",
            "action": "rotate_dart",
            "line_id": "d1",
            "degrees": 30.0
        }),
    );
    assert!(rotated["detail"].as_str().unwrap().contains("rotated dart"));
    let transferred = ok_tool(
        &mut server,
        5,
        "edit_piece",
        json!({
            "piece": "panel",
            "action": "transfer_dart",
            "line_id": "d1",
            "apex_x": 0.0,
            "apex_y": 100.0,
            "mouth_x": 0.0,
            "mouth_y": 250.0
        }),
    );
    assert!(transferred["detail"]
        .as_str()
        .unwrap()
        .contains("transferred dart"));
    let bad = tool_error(
        &mut server,
        6,
        "edit_piece",
        json!({
            "piece": "panel",
            "action": "add_dart",
            "line_id": "bad",
            "apex_x": 0.0,
            "apex_y": 100.0,
            "leg_a_x": 0.0,
            "leg_a_y": 200.0,
            "leg_b_x": 0.0,
            "leg_b_y": 200.0
        }),
    );
    assert!(bad.contains("intake"), "{bad}");

    let tack_added = ok_tool(
        &mut server,
        100,
        "edit_piece",
        json!({
            "piece": "panel",
            "action": "add_tack",
            "tack_id": "t1",
            "point_x": 0.0,
            "point_y": 100.0,
            "target_piece": "panel",
            "target_x": 0.0,
            "target_y": 200.0,
            "release_step": 6
        }),
    );
    assert!(tack_added["detail"]
        .as_str()
        .unwrap()
        .contains("added tack"));
    let tack_set = ok_tool(
        &mut server,
        101,
        "edit_piece",
        json!({
            "piece": "panel",
            "action": "set_tack_release",
            "tack_id": "t1",
            "release_step": 9
        }),
    );
    assert!(tack_set["detail"]
        .as_str()
        .unwrap()
        .contains("updated tack"));
    let with_tack = ok_tool(&mut server, 102, "get_pattern", json!({}));
    assert_eq!(with_tack["pattern"]["tacks"][0]["release_step"], 9);
    let tack_cleared = ok_tool(
        &mut server,
        103,
        "edit_piece",
        json!({
            "piece": "panel",
            "action": "set_tack_release",
            "tack_id": "t1",
            "clear": true
        }),
    );
    assert!(tack_cleared["detail"]
        .as_str()
        .unwrap()
        .contains("updated tack"));
    let no_tack_release = ok_tool(&mut server, 104, "get_pattern", json!({}));
    assert!(no_tack_release["pattern"]["tacks"][0]
        .get("release_step")
        .is_none_or(|value| value.is_null()));

    ok_tool(
        &mut server,
        7,
        "create_pattern",
        json!({ "template": "drape", "name": "MCP v13 drape" }),
    );
    let timed = ok_tool(
        &mut server,
        8,
        "set_sewing_timing",
        json!({ "id": "centre-seam", "start_step": 2, "release_step": 8 }),
    );
    assert_eq!(timed["sewing"]["start_step"], 2);
    assert_eq!(timed["sewing"]["release_step"], 8);
    let bad_timing = tool_error(
        &mut server,
        9,
        "set_sewing_timing",
        json!({ "id": "centre-seam", "start_step": 8, "release_step": 8 }),
    );
    assert!(bad_timing.contains("greater than start"), "{bad_timing}");
    ok_tool(
        &mut server,
        10,
        "set_sewing_timing",
        json!({ "id": "centre-seam", "clear": true }),
    );
    let pin_set = ok_tool(
        &mut server,
        105,
        "edit_piece",
        json!({
            "piece": "front",
            "action": "set_pin_release",
            "pin_id": "pin-front-top",
            "release_step": 5
        }),
    );
    assert!(pin_set["detail"].as_str().unwrap().contains("updated pin"));
    let with_pin = ok_tool(&mut server, 106, "get_pattern", json!({}));
    assert_eq!(with_pin["pattern"]["pins"][0]["release_step"], 5);
    let pin_cleared = ok_tool(
        &mut server,
        107,
        "edit_piece",
        json!({
            "piece": "front",
            "action": "set_pin_release",
            "pin_id": "pin-front-top",
            "clear": true
        }),
    );
    assert!(pin_cleared["detail"]
        .as_str()
        .unwrap()
        .contains("updated pin"));
    let bad_pin = tool_error(
        &mut server,
        108,
        "edit_piece",
        json!({
            "piece": "front",
            "action": "set_pin_release",
            "pin_id": "pin-front-top"
        }),
    );
    assert!(bad_pin.contains("release_step"), "{bad_pin}");
    ok_tool(
        &mut server,
        11,
        "run_simulation",
        json!({ "steps": 12, "spacing_mm": 80.0, "iterations": 3 }),
    );

    let dir = temp_dir("v13");
    let obj_path = dir.join("cloth.obj");
    let retopo_path = dir.join("cloth.retopo.obj");
    let obj = ok_tool(
        &mut server,
        12,
        "export_mesh",
        json!({ "path": obj_path.display().to_string(), "format": "obj" }),
    );
    assert_eq!(obj["format"], "obj");
    assert!(fs::read_to_string(&obj_path)
        .unwrap()
        .contains("mtllib cloth.mtl"));
    assert!(fs::read_to_string(dir.join("cloth.mtl"))
        .unwrap()
        .contains("newmtl fabric_"));
    let retopo = ok_tool(
        &mut server,
        13,
        "export_mesh",
        json!({
            "path": retopo_path.display().to_string(),
            "format": "retopo",
            "retopo_quads": 240
        }),
    );
    assert_eq!(retopo["detail"]["quad_only"], true);
    assert_eq!(retopo["detail"]["triangles"], 0);
    assert!(retopo["detail"]["quads"].as_u64().unwrap() > 0);
    assert!(retopo["detail"]["quads"].as_u64().unwrap() <= 240);
    let text = fs::read_to_string(&retopo_path).unwrap();
    assert!(text.contains("# quad only: true"));
    assert!(text.contains("# leftover triangles: 0"));
    assert!(!text
        .lines()
        .any(|line| line.starts_with("f ") && line.split_whitespace().count() == 4));
    let bad_retopo = tool_error(
        &mut server,
        14,
        "export_mesh",
        json!({
            "path": dir.join("bad.retopo.obj").display().to_string(),
            "format": "retopo",
            "retopo_quads": 2
        }),
    );
    assert!(bad_retopo.contains("at least 4"), "{bad_retopo}");
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn v14_fabric_search_and_avatar_animation_tools_work() {
    let mut server = McpServer::new();
    let spot = ok_tool(
        &mut server,
        1,
        "search_fabrics",
        json!({ "query": "wool winter" }),
    );
    assert_eq!(spot["count"], 3);
    let all = ok_tool(&mut server, 2, "search_fabrics", json!({}));
    assert_eq!(all["count"], 20);
    let stack = ok_tool(
        &mut server,
        3,
        "create_pattern",
        json!({ "template": "stack" }),
    );
    assert_eq!(stack["pattern"]["piece_count"], 3);
    let drape = ok_tool(
        &mut server,
        4,
        "run_simulation",
        json!({ "steps": 12, "spacing_mm": 70, "iterations": 4, "substeps": 1 }),
    );
    assert!(drape["summary"]["particle_count"].as_u64().unwrap() > 50);
    let examples = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../examples");
    let gltf = examples.join("avatar-rigged.glb");
    let _ = ok_tool(
        &mut server,
        5,
        "create_pattern",
        json!({ "template": "tshirt" }),
    );
    let animated = ok_tool(
        &mut server,
        6,
        "run_simulation",
        json!({
            "avatar": true,
            "avatar_gltf": gltf.to_string_lossy(),
            "avatar_animation": "sway",
            "steps": 10,
            "spacing_mm": 75,
            "iterations": 4,
            "substeps": 1,
            "frame_stride": 4
        }),
    );
    assert_eq!(animated["avatar_mesh"]["source_format"], "glb");
    assert!(animated["frames_captured"].as_u64().unwrap() >= 2);
    assert_eq!(
        animated["body_frames"].as_u64().unwrap(),
        animated["frames_captured"].as_u64().unwrap()
    );
}

#[test]
fn v15_trim_and_block_tools_work() {
    let mut server = McpServer::new();
    assert_eq!(TOOL_NAMES.len(), 80);
    let ensemble = ok_tool(
        &mut server,
        1,
        "create_pattern",
        json!({ "template": "ensemble", "name": "MCP ensemble" }),
    );
    assert_eq!(ensemble["pattern"]["piece_count"], 5);
    assert_eq!(ensemble["pattern"]["pleat_count"], 6);
    assert_eq!(ensemble["pattern"]["trim_count"], 3);

    let blocks = ok_tool(&mut server, 2, "list_blocks", json!({ "kind": "skirt" }));
    assert_eq!(blocks["count"], 5);
    let bodice = ok_tool(
        &mut server,
        3,
        "list_blocks",
        json!({ "kind": "bodice", "size": "m" }),
    );
    assert_eq!(bodice["count"], 1);
    assert_eq!(bodice["blocks"][0]["pieces"], json!(["front", "back"]));

    let inserted = ok_tool(
        &mut server,
        4,
        "insert_block",
        json!({ "kind": "sleeve", "size": "m", "x_mm": 1400.0, "prefix": "extra" }),
    );
    assert_eq!(inserted["inserted"], json!(["extra_sleeve"]));
    assert_eq!(inserted["pattern"]["piece_count"], 6);
    assert_eq!(inserted["stale"], false);
    let dup = tool_error(
        &mut server,
        5,
        "insert_block",
        json!({ "kind": "sleeve", "size": "m", "prefix": "extra" }),
    );
    assert!(dup.contains("already exists"), "{dup}");

    let added = ok_tool(
        &mut server,
        6,
        "add_trim",
        json!({
            "id": "mcp-piping",
            "name": "MCP piping",
            "kind": "piping",
            "piece": "extra_sleeve",
            "seam": "hem",
            "spacing_mm": 9.0,
            "size_mm": 7.0,
            "offset_mm": 2.0,
            "start_mm": 3.0,
            "material": "silk"
        }),
    );
    assert_eq!(added["trim"]["kind"], "piping");
    assert_eq!(added["trim"]["attachment"], "seam");
    assert_eq!(added["pattern"]["trim_count"], 4);
    let button = ok_tool(
        &mut server,
        7,
        "add_trim",
        json!({
            "id": "mcp-buttons",
            "kind": "button",
            "piece": "shirt_front",
            "line": "button_placket",
            "spacing_mm": 80.0,
            "size_mm": 16.0,
            "material": "leather"
        }),
    );
    assert_eq!(button["pattern"]["trim_count"], 5);
    let bad = tool_error(
        &mut server,
        8,
        "add_trim",
        json!({
            "id": "bad",
            "kind": "zipper",
            "piece": "shirt_front",
            "seam": "missing"
        }),
    );
    assert!(bad.contains("unknown seam"), "{bad}");
    let both = tool_error(
        &mut server,
        9,
        "add_trim",
        json!({
            "id": "both",
            "kind": "zipper",
            "piece": "shirt_front",
            "seam": "hem",
            "line": "centre_front"
        }),
    );
    assert!(both.contains("only one"), "{both}");

    let listed = ok_tool(
        &mut server,
        10,
        "list_trims",
        json!({ "piece": "extra_sleeve" }),
    );
    assert_eq!(listed["count"], 1);
    assert_eq!(listed["trims"][0]["id"], "mcp-piping");
    let moved = ok_tool(
        &mut server,
        11,
        "move_trim",
        json!({
            "id": "mcp-piping",
            "offset_mm": -4.0,
            "start_mm": 18.0,
            "spacing_mm": 6.0,
            "size_mm": 9.0,
            "material": "velvet"
        }),
    );
    assert_eq!(moved["trim"]["offset_mm"], -4.0);
    assert_eq!(moved["trim"]["start_mm"], 18.0);
    assert_eq!(moved["trim"]["material"], "velvet");
    let removed = ok_tool(
        &mut server,
        12,
        "remove_trim",
        json!({ "id": "mcp-buttons" }),
    );
    assert_eq!(removed["pattern"]["trim_count"], 4);

    let pleat = ok_tool(
        &mut server,
        13,
        "edit_piece",
        json!({
            "piece": "skirt_front",
            "action": "add_pleat",
            "pleat_id": "mcp-box",
            "start_x": -275.0,
            "start_y": 180.0,
            "end_x": -275.0,
            "end_y": -100.0,
            "width_mm": 40.0,
            "depth_mm": 16.0,
            "pleat_kind": "box",
            "pleat_count": 2
        }),
    );
    assert_eq!(pleat["pattern"]["pleat_count"], 7);
    let invalid = tool_error(
        &mut server,
        14,
        "edit_piece",
        json!({
            "piece": "skirt_front",
            "action": "add_pleat",
            "pleat_id": "bad-count",
            "start_x": -275.0,
            "start_y": 180.0,
            "end_x": -275.0,
            "end_y": -100.0,
            "width_mm": 40.0,
            "depth_mm": 16.0,
            "pleat_kind": "box",
            "pleat_count": 0
        }),
    );
    assert!(invalid.contains("count"), "{invalid}");
    let pattern = ok_tool(&mut server, 15, "get_pattern", json!({}));
    let trims = pattern["pattern"]["trims"].as_array().unwrap();
    assert_eq!(trims.len(), 4);
    let box_pleat = pattern["pattern"]["pleats"]
        .as_array()
        .unwrap()
        .iter()
        .find(|p| p["id"] == "mcp-box")
        .unwrap();
    assert_eq!(box_pleat["kind"], "box");
    assert_eq!(box_pleat["count"], 2);

    let sim = ok_tool(
        &mut server,
        16,
        "run_simulation",
        json!({
            "avatar": true,
            "steps": 6,
            "spacing_mm": 75.0,
            "substeps": 1,
            "iterations": 4
        }),
    );
    assert_eq!(sim["summary"]["trim_count"], 4);
    let _ = pattern;
}

#[test]
fn v16_buttonholes_fastened_buttons_zipper_sew_and_rig_tools_work() {
    let mut server = McpServer::new();
    ok_tool(
        &mut server,
        1,
        "create_pattern",
        json!({ "template": "ensemble", "name": "MCP v16" }),
    );
    let hole = ok_tool(
        &mut server,
        2,
        "add_buttonhole",
        json!({
            "id": "mcp-hole",
            "name": "MCP hole",
            "piece": "shirt_front",
            "x_mm": 120.0,
            "y_mm": 240.0,
            "angle_deg": 0.0,
            "length_mm": 22.0
        }),
    );
    assert_eq!(hole["buttonhole"]["id"], "mcp-hole");
    assert_eq!(hole["pattern"]["buttonhole_count"], 6);
    let list = ok_tool(
        &mut server,
        3,
        "list_buttonholes",
        json!({ "piece": "shirt_front" }),
    );
    assert_eq!(list["count"], 6);
    let fastened = ok_tool(
        &mut server,
        4,
        "fasten_button",
        json!({ "trim": "front-buttons", "buttonhole": "mcp-hole" }),
    );
    assert_eq!(fastened["trim"]["buttonhole"], "mcp-hole");
    assert_eq!(fastened["trim"]["fastened"], true);
    let unfastened = ok_tool(
        &mut server,
        5,
        "unfasten_button",
        json!({ "trim": "front-buttons" }),
    );
    assert_eq!(unfastened["trim"]["fastened"], false);
    let removed = ok_tool(
        &mut server,
        6,
        "remove_buttonhole",
        json!({ "id": "mcp-hole" }),
    );
    assert_eq!(removed["pattern"]["buttonhole_count"], 5);
    let refastened = ok_tool(
        &mut server,
        11,
        "fasten_button",
        json!({ "trim": "front-buttons", "buttonhole": "placket-hole-1" }),
    );
    assert_eq!(refastened["trim"]["buttonhole"], "placket-hole-1");
    assert_eq!(refastened["trim"]["fastened"], true);
    let zipper = ok_tool(
        &mut server,
        7,
        "set_zipper",
        json!({ "trim": "front-zipper", "open_fraction": 0.5 }),
    );
    assert_eq!(zipper["trim"]["open_fraction"], 0.5);
    let unsewn = ok_tool(&mut server, 8, "unsew_block", json!({ "piece": "sleeve" }));
    assert_eq!(unsewn["removed"].as_array().unwrap().len(), 3);
    let sewn = ok_tool(&mut server, 9, "sew_block", json!({ "piece": "sleeve" }));
    assert_eq!(sewn["created"].as_array().unwrap().len(), 3);
    assert_eq!(sewn["pattern"]["sewing_count"], 9);
    let sim = ok_tool(
        &mut server,
        10,
        "run_simulation",
        json!({
            "avatar": true,
            "steps": 8,
            "spacing_mm": 75.0,
            "substeps": 1,
            "iterations": 4,
            "rig_animation": true
        }),
    );
    assert_eq!(sim["rig"]["joints"], 13);
    assert_eq!(sim["rig"]["clips"], json!(["walk", "turn"]));
    assert_eq!(sim["summary"]["buttonhole_count"], 5);
    assert!(sim["summary"]["fastened_button_count"].as_u64().unwrap() >= 1);
    assert!(sim["summary"]["zipper_open_count"].as_u64().unwrap() > 0);
    assert!(sim["frames_captured"].as_u64().unwrap() >= 2);
}

#[test]
fn v19_grading_edit_motion_tools_work() {
    let mut server = McpServer::new();
    let dir = temp_dir("v19");
    let table = ok_tool(&mut server, 1, "grade_table", json!({}));
    assert_eq!(table["sizes"].as_array().unwrap().len(), 6);
    assert_eq!(table["sizes"][0]["label"], "XS");
    assert_eq!(table["sizes"][5]["label"], "XXL");
    assert_eq!(table["sizes"][5]["bust_cm"], 118.0);

    ok_tool(
        &mut server,
        2,
        "create_pattern",
        json!({ "template": "ensemble", "name": "MCP graded tee" }),
    );
    let rules = ok_tool(&mut server, 3, "grade_rules", json!({ "base": "m" }));
    assert_eq!(rules["rules"].as_array().unwrap().len(), 6);
    assert_eq!(rules["rules"][5]["to"], "xxl");
    let xs = ok_tool(
        &mut server,
        4,
        "grade_pattern",
        json!({ "base": "m", "size": "xs", "save_path": dir.join("tee-xs.muslin").to_string_lossy() }),
    );
    assert_eq!(xs["targets"], json!(["xs"]));
    assert!(xs["rule"]["scale_x"].as_f64().unwrap() < 1.0);
    assert!(dir.join("tee-xs.muslin").exists());
    let nest = ok_tool(
        &mut server,
        5,
        "grade_pattern",
        json!({
            "base": "m",
            "as_nest": true,
            "save_path": dir.join("tee-nest.muslin").to_string_lossy(),
            "export_path": dir.join("tee-nest.svg").to_string_lossy()
        }),
    );
    assert_eq!(nest["nest"], true);
    assert_eq!(nest["targets"].as_array().unwrap().len(), 6);
    assert!(nest["pattern"]["piece_count"].as_u64().unwrap() >= 24);
    assert!(dir.join("tee-nest.svg").exists());
    let dxf = ok_tool(
        &mut server,
        6,
        "export_pattern",
        json!({ "path": dir.join("tee.dxf").to_string_lossy() }),
    );
    assert_eq!(dxf["format"], "dxf");
    assert!(dxf["pleats"].as_u64().unwrap() >= 1);

    ok_tool(
        &mut server,
        7,
        "create_pattern",
        json!({ "template": "panel" }),
    );
    let dart = ok_tool(
        &mut server,
        8,
        "edit_piece",
        json!({
            "action": "add_dart", "piece": "panel", "line_id": "d1", "line_name": "Bust dart",
            "apex_x": 20.0, "apex_y": 240.0, "leg_a_x": -10.0, "leg_a_y": 420.0,
            "leg_b_x": 50.0, "leg_b_y": 420.0
        }),
    );
    assert_eq!(dart["action"], "add_dart");
    ok_tool(
        &mut server,
        9,
        "edit_piece",
        json!({ "action": "move_dart", "piece": "panel", "line_id": "d1", "dx_mm": 10.0, "dy_mm": -5.0 }),
    );
    ok_tool(
        &mut server,
        10,
        "edit_piece",
        json!({ "action": "resize_dart", "piece": "panel", "line_id": "d1", "intake_mm": 30.0, "length_mm": 150.0 }),
    );
    let pleat = ok_tool(
        &mut server,
        11,
        "edit_piece",
        json!({
            "action": "add_pleat", "piece": "panel", "pleat_id": "p1", "pleat_name": "Skirt pleat",
            "start_x": -50.0, "start_y": 420.0, "end_x": -50.0, "end_y": 180.0,
            "width_mm": 40.0, "depth_mm": 15.0, "pleat_kind": "knife",
            "pleat_count": 3, "pleat_spacing": 45.0, "pleat_fold_direction": 1
        }),
    );
    assert_eq!(pleat["action"], "add_pleat");
    ok_tool(
        &mut server,
        12,
        "edit_piece",
        json!({ "action": "move_pleat", "piece": "panel", "pleat_id": "p1", "dx_mm": 5.0, "dy_mm": 0.0 }),
    );
    ok_tool(
        &mut server,
        13,
        "edit_piece",
        json!({ "action": "resize_pleat", "piece": "panel", "pleat_id": "p1", "width_mm": 38.0, "depth_mm": 18.0 }),
    );
    ok_tool(
        &mut server,
        14,
        "edit_piece",
        json!({ "action": "set_pleat_spacing", "piece": "panel", "pleat_id": "p1", "spacing_mm": 50.0 }),
    );
    ok_tool(
        &mut server,
        15,
        "edit_piece",
        json!({ "action": "set_pleat_fold", "piece": "panel", "pleat_id": "p1", "pleat_kind": "box", "pleat_fold_direction": 0 }),
    );
    let pattern = ok_tool(&mut server, 16, "get_pattern", json!({}));
    assert_eq!(pattern["pattern"]["pleats"][0]["spacing_mm"], 50.0);
    assert_eq!(pattern["pattern"]["pleats"][0]["kind"], "box");
    ok_tool(
        &mut server,
        17,
        "edit_piece",
        json!({ "action": "remove_dart", "piece": "panel", "line_id": "d1" }),
    );
    let after = ok_tool(&mut server, 18, "get_pattern", json!({}));
    let darts = after["pattern"]["pieces"][0]["internal_lines"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|line| line["kind"] == "dart")
        .count();
    assert_eq!(darts, 0);

    let motion_path =
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../examples/motion/walk.bvh");
    let imported = ok_tool(
        &mut server,
        19,
        "import_motion",
        json!({ "path": motion_path.to_string_lossy(), "speed": 1.5 }),
    );
    assert_eq!(imported["clip"]["source_format"], "bvh");
    assert_eq!(imported["clip"]["keys"], 31);
    assert!(
        imported["retimed"]["duration_s"].as_f64().unwrap()
            < imported["clip"]["duration_s"].as_f64().unwrap()
    );
    let retimed_path = dir.join("walk-retimed.json");
    let retimed = ok_tool(
        &mut server,
        20,
        "retime_motion",
        json!({
            "input": motion_path.to_string_lossy(),
            "output": retimed_path.to_string_lossy(),
            "speed": 2.0, "start_s": 0.1, "sample_fps": 30.0
        }),
    );
    assert_eq!(retimed["clip"]["fps"], 30.0);
    assert!(retimed_path.exists());
    let fbxp = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../examples/motion/wave.fbx");
    let blend_path = dir.join("blend.json");
    let blended = ok_tool(
        &mut server,
        21,
        "blend_motion",
        json!({
            "path_a": retimed_path.to_string_lossy(),
            "path_b": fbxp.to_string_lossy(),
            "weight": 0.5, "name": "walk_wave", "output": blend_path.to_string_lossy()
        }),
    );
    assert_eq!(blended["clip"]["name"], "walk_wave");
    assert!(blend_path.exists());

    let pattern = create_pattern(TemplateKind::Tshirt, Some("Rig tee"));
    let config = muslin_core::SimConfig {
        steps: 10,
        spacing_mm: 75.0,
        iterations: 4,
        substeps: 1,
        avatar: true,
        rig_animation: true,
        ..Default::default()
    };
    let result = muslin_core::simulate_with_frames(&pattern, &config, 4, |_| {}).unwrap();
    assert!(result.rig.is_some());
    let result_path = dir.join("result.json");
    result.save(&result_path).unwrap();
    let output_path = dir.join("result-motion.json");
    let applied = ok_tool(
        &mut server,
        22,
        "apply_motion_to_rig",
        json!({
            "motion_path": motion_path.to_string_lossy(),
            "result_path": result_path.to_string_lossy(),
            "output_path": output_path.to_string_lossy(),
            "clip_name": "mocap_walk", "speed": 1.25
        }),
    );
    assert_eq!(applied["rig_clip"]["name"], "mocap_walk");
    assert!(applied["rig_clip"]["tracks"].as_u64().unwrap() >= 1);
    assert!(output_path.exists());
    let loaded = muslin_core::SimulationResult::load(&output_path).unwrap();
    let rig = loaded.rig.unwrap();
    assert!(rig.clips.iter().any(|clip| clip.name == "mocap_walk"));
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn v20_generate_garment_exports_textured_meshes_end_to_end() {
    let dir = temp_dir("v20-generate");
    let mut server = McpServer::new();

    let no_prompt = tool_error(&mut server, 1, "generate_garment", json!({}));
    assert!(
        no_prompt.contains("requires 'prompt' or 'spec'"),
        "{no_prompt}"
    );
    let both = tool_error(
        &mut server,
        2,
        "generate_garment",
        json!({
            "prompt": "a-line midi dress in silk",
            "spec": { "garment": "skirt" }
        }),
    );
    assert!(both.contains("exactly one of 'prompt' or 'spec'"), "{both}");

    let generated = ok_tool(
        &mut server,
        3,
        "generate_garment",
        json!({
            "prompt": "a-line midi dress in silk",
            "steps": 6,
            "spacing_mm": 50.0,
            "substeps": 1,
            "iterations": 4,
            "fit_iterations": 0,
            "target_edge_mm": 50.0,
            "texture_pattern": "checks",
            "texture_size": 128
        }),
    );
    assert_eq!(generated["source_kind"], "prompt");
    let ids: Vec<&str> = generated["steps"]
        .as_array()
        .unwrap()
        .iter()
        .map(|step| step["id"].as_str().unwrap())
        .collect();
    assert_eq!(
        ids,
        vec!["input", "pattern", "sew", "simulate", "retopo", "uv", "texture", "export"]
    );
    for step in generated["steps"].as_array().unwrap() {
        assert!(!step["summary"].as_str().unwrap().is_empty());
        assert!(!step["metrics"].as_array().unwrap().is_empty());
        if step["id"] == "export" {
            assert_eq!(step["status"], "ready");
        } else {
            assert_eq!(step["status"], "done");
        }
    }
    assert_eq!(generated["spec"]["garment"], "dress");
    assert_eq!(generated["spec"]["fabric"], "silk");
    assert!(generated["pattern"]["piece_count"].as_u64().unwrap() >= 1);
    assert!(generated["pattern"]["sewing_count"].as_u64().unwrap() >= 1);
    assert_eq!(generated["retopo"]["target_edge_mm"], 50.0);
    assert!(generated["retopo"]["quads"].as_u64().unwrap() > 0);
    assert_eq!(generated["retopo"]["triangles"], 0);
    assert_eq!(generated["retopo"]["quad_only"], true);
    assert_eq!(generated["uv"]["overlap_free"], true);
    assert_eq!(generated["uv"]["overlapping_pairs"], 0);
    assert_eq!(generated["texture"]["pattern"], "checks");
    assert_eq!(generated["texture"]["width"], 128);
    assert_eq!(generated["texture"]["height"], 128);
    assert!(generated["texture"]["png_bytes"].as_u64().unwrap() > 100);
    assert!(generated["texture"]["covered_fraction"].as_f64().unwrap() > 0.0);
    assert!(generated["total_ms"].as_f64().unwrap() > 0.0);

    let state = ok_tool(&mut server, 4, "get_state", json!({}));
    assert_eq!(state["pattern_loaded"], true);
    assert_eq!(state["simulation"]["available"], true);
    assert_eq!(state["generated"]["available"], true);
    assert_eq!(state["generated"]["step_count"], 8);
    assert_eq!(state["retopo"]["available"], true);
    assert_eq!(state["uv_layout"]["available"], true);
    assert_eq!(state["baked_texture"]["available"], true);

    // GLB: embedded PNG image, texture, baseColorTexture, TEXCOORD_0.
    let glb_path = dir.join("generated.glb");
    let glb = ok_tool(
        &mut server,
        5,
        "export_textured_mesh",
        json!({ "path": glb_path.to_string_lossy(), "format": "glb" }),
    );
    assert_eq!(glb["files"][0], glb_path.to_string_lossy().as_ref());
    let bytes = fs::read(&glb_path).unwrap();
    assert!(bytes.starts_with(b"glTF"));
    let json_len = u32::from_le_bytes(bytes[12..16].try_into().unwrap()) as usize;
    let document: Value = serde_json::from_slice(&bytes[20..20 + json_len]).unwrap();
    assert_eq!(document["images"].as_array().unwrap().len(), 1);
    assert_eq!(document["images"][0]["mimeType"], "image/png");
    assert_eq!(document["textures"].as_array().unwrap().len(), 1);
    assert!(document["materials"][0]["pbrMetallicRoughness"]["baseColorTexture"].is_object());
    let mut has_texcoord = false;
    for mesh in document["meshes"].as_array().unwrap() {
        for primitive in mesh["primitives"].as_array().unwrap() {
            if primitive["attributes"]["TEXCOORD_0"].is_number() {
                has_texcoord = true;
            }
        }
    }
    assert!(has_texcoord, "textured GLB needs TEXCOORD_0");

    // glTF: embedded PNG data URI and baseColorTexture.
    let gltf_path = dir.join("generated.gltf");
    ok_tool(
        &mut server,
        6,
        "export_textured_mesh",
        json!({ "path": gltf_path.to_string_lossy(), "format": "gltf" }),
    );
    let gltf: Value = serde_json::from_str(&fs::read_to_string(&gltf_path).unwrap()).unwrap();
    assert_eq!(gltf["images"][0]["mimeType"], "image/png");
    assert!(gltf["images"][0]["bufferView"].is_number());
    assert!(gltf["materials"][0]["pbrMetallicRoughness"]["baseColorTexture"].is_object());

    // OBJ + MTL + PNG.
    let obj_path = dir.join("generated.obj");
    let obj = ok_tool(
        &mut server,
        7,
        "export_textured_mesh",
        json!({ "path": obj_path.to_string_lossy(), "format": "obj" }),
    );
    assert_eq!(obj["files"].as_array().unwrap().len(), 3);
    let obj_text = fs::read_to_string(&obj_path).unwrap();
    assert!(obj_text.contains("mtllib "));
    assert!(obj_text.contains("usemtl muslin_fabric_paint"));
    assert!(obj_text.contains("\nvt "));
    let mtl_text = fs::read_to_string(dir.join("generated.mtl")).unwrap();
    assert!(mtl_text.contains("map_Kd generated_texture.png"));
    let png_path = dir.join("generated_texture.png");
    assert!(fs::read(&png_path)
        .unwrap()
        .starts_with(&[0x89, b'P', b'N', b'G']));

    // Textured retopo OBJ with target edge.
    let retopo_path = dir.join("generated_retopo.obj");
    let retopo = ok_tool(
        &mut server,
        8,
        "export_textured_mesh",
        json!({
            "path": retopo_path.to_string_lossy(),
            "format": "retopo",
            "target_edge_mm": 40.0
        }),
    );
    assert_eq!(retopo["retopo"]["target_edge_mm"], 40.0);
    assert_eq!(retopo["retopo"]["triangles"], 0);
    assert_eq!(retopo["uv"]["overlap_free"], true);
    let retopo_text = fs::read_to_string(&retopo_path).unwrap();
    assert!(retopo_text.contains("mtllib generated_retopo.mtl"));
    assert!(retopo_text.contains("usemtl muslin_fabric_paint"));
    assert!(fs::read_to_string(dir.join("generated_retopo.mtl"))
        .unwrap()
        .contains("map_Kd generated_retopo_texture.png"));
    assert!(fs::read(dir.join("generated_retopo_texture.png"))
        .unwrap()
        .starts_with(&[0x89, b'P', b'N', b'G']));

    // Textured ASCII FBX + sidecar PNG.
    let fbx_path = dir.join("generated.fbx");
    let fbx = ok_tool(
        &mut server,
        9,
        "export_textured_mesh",
        json!({ "path": fbx_path.to_string_lossy(), "format": "fbx" }),
    );
    let fbx_text = fs::read_to_string(&fbx_path).unwrap();
    assert!(fbx_text.contains("RelativeFilename: \"muslin_fabric_texture.png\""));
    assert!(fbx["texture_file"]
        .as_str()
        .unwrap()
        .ends_with("muslin_fabric_texture.png"));
    assert!(fs::read(dir.join("muslin_fabric_texture.png"))
        .unwrap()
        .starts_with(&[0x89, b'P', b'N', b'G']));

    let unknown = tool_error(
        &mut server,
        10,
        "export_textured_mesh",
        json!({ "path": dir.join("bad.stl").to_string_lossy(), "format": "stl" }),
    );
    assert!(unknown.contains("unknown format 'stl'"), "{unknown}");

    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn v20_generate_from_sketch_two_contour_sheet_and_structured_spec() {
    let dir = temp_dir("v20-sketch");
    let svg = r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 600 500" width="600" height="500">
      <path d="M 100 40 L 220 40 L 260 460 L 60 460 Z"/>
      <path d="M 400 40 L 520 40 L 560 460 L 360 460 Z"/>
    </svg>"#;
    let sketch_path = dir.join("front-back.svg");
    fs::write(&sketch_path, svg).unwrap();
    let mut server = McpServer::new();
    let generated = ok_tool(
        &mut server,
        1,
        "generate_from_sketch",
        json!({
            "path": sketch_path.to_string_lossy(),
            "target_mm": 400.0,
            "steps": 6,
            "spacing_mm": 50.0,
            "substeps": 1,
            "iterations": 4,
            "fit_iterations": 0,
            "target_edge_mm": 50.0,
            "texture_pattern": "stripes",
            "texture_size": 128
        }),
    );
    assert_eq!(generated["source_kind"], "sketch");
    assert_eq!(generated["trace"]["front_back_sheet"], true);
    assert_eq!(generated["trace"]["piece_count"], 2);
    assert_eq!(generated["trace"]["back_proposed"], false);
    assert_eq!(generated["pattern"]["piece_count"], 2);
    let ids: Vec<&str> = generated["pattern"]["pieces"]
        .as_array()
        .unwrap()
        .iter()
        .map(|piece| piece["id"].as_str().unwrap())
        .collect();
    assert_eq!(ids, vec!["front", "back"]);
    assert!(generated["pattern"]["sewing_count"].as_u64().unwrap() >= 1);
    assert!(generated["retopo"]["quads"].as_u64().unwrap() > 0);
    assert_eq!(generated["uv"]["overlap_free"], true);
    assert_eq!(generated["texture"]["pattern"], "stripes");
    let input = generated["steps"]
        .as_array()
        .unwrap()
        .iter()
        .find(|step| step["id"] == "input")
        .unwrap();
    assert!(input["metrics"].as_array().unwrap().iter().any(|metric| {
        metric["label"] == "Sheet" && metric["value"].as_str().unwrap().contains("front + back")
    }));

    // Structured spec input takes the same pipeline path.
    let mut spec_server = McpServer::new();
    let spec_generated = ok_tool(
        &mut spec_server,
        2,
        "generate_garment",
        json!({
            "spec": {
                "garment": "skirt",
                "fit": "pleated",
                "pleats": 6,
                "fabric": "denim"
            },
            "steps": 6,
            "spacing_mm": 50.0,
            "substeps": 1,
            "iterations": 4,
            "fit_iterations": 0,
            "target_edge_mm": 50.0,
            "texture_pattern": "denim_twill",
            "texture_size": 128
        }),
    );
    assert_eq!(spec_generated["source_kind"], "spec");
    assert_eq!(spec_generated["spec"]["garment"], "skirt");
    assert_eq!(spec_generated["texture"]["pattern"], "denim_twill");
    assert!(spec_generated["pattern"]["sewing_count"].as_u64().unwrap() >= 1);
    assert_eq!(spec_generated["uv"]["overlap_free"], true);

    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn v20_retopo_uv_and_texture_tools_work_on_a_simulation() {
    let mut empty = McpServer::new();
    for (id, tool, args) in [
        (1, "retopologize_mesh", json!({})),
        (2, "unwrap_uv", json!({})),
        (3, "bake_fabric_texture", json!({ "pattern": "plain" })),
        (
            4,
            "export_textured_mesh",
            json!({ "path": "/tmp/x.obj", "format": "obj" }),
        ),
    ] {
        let err = tool_error(&mut empty, id, tool, args);
        assert!(err.contains("No simulation result"), "{tool}: {err}");
    }

    let mut server = McpServer::new();
    ok_tool(
        &mut server,
        1,
        "create_pattern",
        json!({ "template": "tshirt", "name": "MCP v20 tee" }),
    );
    ok_tool(
        &mut server,
        2,
        "run_simulation",
        json!({
            "avatar": true,
            "steps": 6,
            "spacing_mm": 50.0,
            "substeps": 1,
            "iterations": 4
        }),
    );

    let coarse = ok_tool(
        &mut server,
        3,
        "retopologize_mesh",
        json!({ "target_edge_mm": 40.0 }),
    );
    let fine = ok_tool(
        &mut server,
        4,
        "retopologize_mesh",
        json!({ "target_edge_mm": 25.0 }),
    );
    assert_eq!(coarse["retopo"]["target_edge_mm"], 40.0);
    assert_eq!(fine["retopo"]["target_edge_mm"], 25.0);
    assert_eq!(coarse["retopo"]["triangles"], 0);
    assert_eq!(coarse["retopo"]["quad_only"], true);
    assert!(coarse["retopo"]["quads"].as_u64().unwrap() > 0);
    let coarse_edge = coarse["retopo"]["mean_edge_mm"].as_f64().unwrap();
    let fine_edge = fine["retopo"]["mean_edge_mm"].as_f64().unwrap();
    assert!(
        fine_edge < coarse_edge,
        "25 mm mean {fine_edge} should be below 40 mm mean {coarse_edge}"
    );
    assert!(coarse_edge > 20.0 && coarse_edge < 70.0, "{coarse_edge}");
    assert_eq!(coarse["uv"]["overlap_free"], true);
    assert_eq!(coarse["uv"]["overlapping_pairs"], 0);
    let budget = ok_tool(
        &mut server,
        5,
        "retopologize_mesh",
        json!({ "target_quads": 120, "uv_method": "seam_aware" }),
    );
    assert_eq!(budget["retopo"]["quad_only"], true);
    assert!(budget["retopo"]["quads"].as_u64().unwrap() > 0);
    assert!(budget["uv"]["island_count"].as_u64().unwrap() > 0);

    let unwrapped = ok_tool(
        &mut server,
        6,
        "unwrap_uv",
        json!({ "uv_method": "seam_aware" }),
    );
    assert_eq!(unwrapped["uv"]["method"], "seam_aware");
    assert_eq!(unwrapped["uv"]["overlap_free"], true);
    assert_eq!(unwrapped["overlap"]["overlapping_pairs"], 0);
    assert!(unwrapped["uv"]["island_count"].as_u64().unwrap() > 0);
    assert!(
        unwrapped["uv"]["seam_cut_edges"].as_u64().unwrap() > 0
            || unwrapped["uv"]["island_count"].as_u64().unwrap() >= 1
    );
    let shelf = ok_tool(&mut server, 7, "unwrap_uv", json!({ "uv_method": "shelf" }));
    assert_eq!(shelf["uv"]["method"], "shelf");

    let plain = ok_tool(
        &mut server,
        8,
        "bake_fabric_texture",
        json!({ "pattern": "plain", "size": 64, "uv_method": "seam_aware" }),
    );
    let stripes = ok_tool(
        &mut server,
        9,
        "bake_fabric_texture",
        json!({
            "pattern": "stripes",
            "size": 64,
            "base_color": "#223344",
            "accent_color": "eecc88",
            "uv_method": "seam_aware"
        }),
    );
    let checks = ok_tool(
        &mut server,
        10,
        "bake_fabric_texture",
        json!({ "pattern": "checks", "size": 64 }),
    );
    let twill = ok_tool(
        &mut server,
        11,
        "bake_fabric_texture",
        json!({ "pattern": "denim_twill", "size": 64 }),
    );
    assert_eq!(plain["width"], 64);
    assert_eq!(plain["height"], 64);
    assert!(plain["png_bytes"].as_u64().unwrap() > 100);
    assert!(plain["covered_fraction"].as_f64().unwrap() > 0.0);
    assert_eq!(plain["pattern"], "plain");
    assert_eq!(stripes["pattern"], "stripes");
    assert_eq!(stripes["base_color"], json!([34, 51, 68]));
    assert_eq!(stripes["accent_color"], json!([238, 204, 136]));
    assert_eq!(checks["pattern"], "checks");
    assert_eq!(twill["pattern"], "denim_twill");
    assert!(stripes["png_bytes"].as_u64().unwrap() > 100);
    assert_ne!(stripes["png_checksum"], checks["png_checksum"]);
    assert_ne!(checks["png_checksum"], twill["png_checksum"]);
    assert_ne!(plain["png_checksum"], stripes["png_checksum"]);

    let bad_color = tool_error(
        &mut server,
        12,
        "bake_fabric_texture",
        json!({ "pattern": "stripes", "base_color": "blue" }),
    );
    assert!(bad_color.contains("Invalid color"), "{bad_color}");
    let bad_edge = tool_error(
        &mut server,
        13,
        "retopologize_mesh",
        json!({ "target_edge_mm": 0.5 }),
    );
    assert!(bad_edge.contains("target_edge_mm"), "{bad_edge}");
    let bad_pattern = tool_error(
        &mut server,
        14,
        "bake_fabric_texture",
        json!({ "pattern": "tartan" }),
    );
    assert!(
        bad_pattern.contains("unknown fabric pattern"),
        "{bad_pattern}"
    );
}

#[test]
fn v21_manual_uv_notches_seam_allowance_and_field_retopo_tools_work() {
    let mut empty = McpServer::new();
    for (id, tool, args) in [
        (1, "uv_list_islands", json!({})),
        (2, "uv_overlap", json!({})),
        (
            3,
            "uv_move_island",
            json!({ "island": 0, "dx": 0.1, "dy": 0.0 }),
        ),
        (4, "uv_mark_seam", json!({ "a": 0, "b": 1 })),
        (5, "uv_repack", json!({})),
    ] {
        let err = tool_error(&mut empty, id, tool, args);
        assert!(err.contains("No simulation result"), "{tool}: {err}");
    }
    let err = tool_error(&mut empty, 6, "list_notches", json!({}));
    assert!(err.contains("No pattern"), "{err}");

    let mut server = McpServer::new();
    ok_tool(
        &mut server,
        1,
        "create_pattern",
        json!({ "template": "tshirt", "name": "MCP v21 tee" }),
    );
    ok_tool(
        &mut server,
        2,
        "run_simulation",
        json!({
            "avatar": true,
            "steps": 4,
            "spacing_mm": 60.0,
            "substeps": 1,
            "iterations": 3
        }),
    );

    // Manual UV island list, transforms, repack, overlap badge, and undo/redo.
    let listed = ok_tool(&mut server, 3, "uv_list_islands", json!({}));
    assert!(listed["island_count"].as_u64().unwrap() > 0);
    assert_eq!(listed["overlap_badge"], "overlap-free");
    assert_eq!(listed["overlap"]["overlap_free"], true);
    assert_eq!(listed["changed"], false);
    let island_count = listed["island_count"].as_u64().unwrap();
    assert_eq!(
        listed["islands"].as_array().unwrap().len() as u64,
        island_count
    );
    assert_eq!(listed["islands"][0]["transform"]["scale"], 1.0);

    let bad_edge = tool_error(
        &mut server,
        4,
        "uv_mark_seam",
        json!({ "a": 0, "b": 999_999 }),
    );
    assert!(bad_edge.contains("outside the mesh"), "{bad_edge}");
    let bad_island = tool_error(
        &mut server,
        5,
        "uv_move_island",
        json!({ "island": 999, "dx": 0.01, "dy": 0.0 }),
    );
    assert!(bad_island.contains("does not exist"), "{bad_island}");

    let moved = ok_tool(
        &mut server,
        6,
        "uv_move_island",
        json!({ "island": 0, "dx": 0.02, "dy": 0.01 }),
    );
    assert_eq!(moved["changed"], true);
    assert_eq!(
        moved["islands"][0]["transform"]["offset"],
        json!([0.02, 0.01])
    );
    assert!(moved["overlap_badge"].is_string());
    let rotated = ok_tool(
        &mut server,
        7,
        "uv_rotate_island",
        json!({ "island": 0, "degrees": 15.0 }),
    );
    assert_eq!(rotated["changed"], true);
    assert_eq!(rotated["islands"][0]["transform"]["rotation_deg"], 15.0);
    let scaled = ok_tool(
        &mut server,
        8,
        "uv_scale_island",
        json!({ "island": 0, "factor": 0.9 }),
    );
    assert_eq!(scaled["changed"], true);
    assert!((scaled["islands"][0]["transform"]["scale"].as_f64().unwrap() - 0.9).abs() < 1e-9);
    assert!(scaled["undo_depth"].as_u64().unwrap() >= 3);
    let undone = ok_tool(&mut server, 9, "uv_undo", json!({}));
    assert_eq!(undone["changed"], true);
    assert_eq!(undone["redo_depth"], 1);
    let redone = ok_tool(&mut server, 10, "uv_redo", json!({}));
    assert_eq!(redone["changed"], true);
    let repacked = ok_tool(&mut server, 11, "uv_repack", json!({}));
    assert_eq!(repacked["changed"], true);
    assert_eq!(
        repacked["islands"][0]["transform"]["offset"],
        json!([0.0, 0.0])
    );
    assert_eq!(repacked["islands"][0]["transform"]["scale"], 1.0);
    let overlap = ok_tool(&mut server, 12, "uv_overlap", json!({}));
    assert_eq!(overlap["overlap"]["overlap_free"], true);
    assert_eq!(overlap["overlap_badge"], "overlap-free");

    // The UV edit document is stored in the pattern document and saved with it.
    let dir = temp_dir("v21");
    let saved_path = dir.join("v21-uv.muslin");
    ok_tool(
        &mut server,
        13,
        "save_pattern",
        json!({ "path": saved_path.display().to_string() }),
    );
    let saved_text = fs::read_to_string(&saved_path).unwrap();
    assert!(
        saved_text.contains("\"uv_edit\""),
        "uv_edit is saved in the .muslin JSON"
    );
    assert!(saved_text.contains("\"transforms\""));
    assert!(saved_text.contains("\"undo\""));

    // Notches and seam allowance.
    let pattern = ok_tool(&mut server, 14, "get_pattern", json!({}));
    let piece = pattern["pattern"]["pieces"][0]["id"]
        .as_str()
        .unwrap()
        .to_owned();
    let segment = pattern["pattern"]["pieces"][0]["outline"]["segments"][0]["id"]
        .as_str()
        .unwrap()
        .to_owned();
    let other_segment = pattern["pattern"]["pieces"][0]["outline"]["segments"][1]["id"]
        .as_str()
        .unwrap()
        .to_owned();
    let added = ok_tool(
        &mut server,
        15,
        "add_notch",
        json!({
            "piece": piece,
            "segment": segment,
            "t": 0.5,
            "kind": "double",
            "depth_mm": 9.0,
            "label": "cf"
        }),
    );
    assert_eq!(added["notch"]["id"], "notch-1");
    assert_eq!(added["notch"]["kind"], "double");
    assert_eq!(added["markings"]["notch_count"], 1);
    let second = ok_tool(
        &mut server,
        16,
        "add_notch",
        json!({ "piece": piece, "segment": other_segment, "t": 0.25, "kind": "v", "depth_mm": 6.0 }),
    );
    assert_eq!(second["notch"]["id"], "notch-2");
    assert_eq!(second["notch"]["kind"], "v");
    let listed_notches = ok_tool(&mut server, 17, "list_notches", json!({}));
    assert_eq!(listed_notches["count"], 2);
    let moved_notch = ok_tool(
        &mut server,
        18,
        "set_notch",
        json!({ "id": "notch-1", "t": 0.4, "kind": "single", "depth_mm": 11.0 }),
    );
    assert_eq!(moved_notch["notch"]["kind"], "single");
    assert_eq!(moved_notch["notch"]["depth_mm"], 11.0);
    assert_eq!(moved_notch["notch"]["t"], 0.4);
    let bad_notch = tool_error(
        &mut server,
        19,
        "add_notch",
        json!({ "piece": piece, "segment": "missing", "t": 0.5 }),
    );
    assert!(bad_notch.contains("no outline segment"), "{bad_notch}");
    let removed = ok_tool(&mut server, 20, "remove_notch", json!({ "id": "notch-2" }));
    assert_eq!(removed["removed"]["id"], "notch-2");
    assert_eq!(removed["markings"]["notch_count"], 1);

    let piece_allowance = ok_tool(
        &mut server,
        21,
        "set_seam_allowance",
        json!({ "piece": piece, "allow_mm": 10.0 }),
    );
    assert_eq!(piece_allowance["markings"]["seam_allowance_count"], 1);
    assert_eq!(piece_allowance["stale"], true);
    let edge_allowance = ok_tool(
        &mut server,
        22,
        "set_seam_allowance",
        json!({ "piece": piece, "segment": segment, "allow_mm": 18.0 }),
    );
    assert_eq!(edge_allowance["markings"]["seam_allowance_count"], 2);
    let listed_allowances = ok_tool(&mut server, 23, "list_seam_allowances", json!({}));
    assert_eq!(listed_allowances["count"], 2);
    let cleared_edge = ok_tool(
        &mut server,
        24,
        "set_seam_allowance",
        json!({ "piece": piece, "segment": segment, "allow_mm": 0.0 }),
    );
    assert_eq!(cleared_edge["markings"]["seam_allowance_count"], 1);
    let cleared_piece = ok_tool(
        &mut server,
        25,
        "set_seam_allowance",
        json!({ "piece": piece, "allow_mm": 0.0 }),
    );
    assert_eq!(cleared_piece["markings"]["seam_allowance_count"], 0);

    // Field-aligned edge-loop retopology and target-edge option.
    let field = ok_tool(
        &mut server,
        26,
        "retopologize_mesh",
        json!({ "mode": "field_aligned", "target_edge_mm": 40.0, "relax_iterations": 2 }),
    );
    assert_eq!(field["retopo"]["mode"], "field_aligned");
    assert_eq!(field["retopo"]["quad_ratio"], 1.0);
    assert!(field["retopo"]["loop_count"].as_u64().unwrap() > 0);
    assert!(field["retopo"]["boundary_edges"].as_u64().unwrap() > 0);
    let mean = field["retopo"]["surface_distance_mean_mm"]
        .as_f64()
        .unwrap();
    let max = field["retopo"]["surface_distance_max_mm"].as_f64().unwrap();
    assert!(mean.is_finite() && mean >= 0.0 && max >= mean);
    let alignment = field["retopo"]["field_alignment_deg"].as_f64().unwrap();
    assert!(alignment.is_finite() && (0.0..=45.0).contains(&alignment));
    let target = ok_tool(
        &mut server,
        27,
        "retopologize_mesh",
        json!({ "target_edge_mm": 40.0 }),
    );
    assert_eq!(target["retopo"]["mode"], "target_edge");
    assert_eq!(target["retopo"]["quad_ratio"], 1.0);
    let bad_mode = tool_error(
        &mut server,
        28,
        "retopologize_mesh",
        json!({ "mode": "bogus" }),
    );
    assert!(bad_mode.contains("unknown retopo mode"), "{bad_mode}");
    let bad_generate_mode = tool_error(
        &mut server,
        29,
        "generate_garment",
        json!({ "prompt": "tee", "retopo_mode": "bogus" }),
    );
    assert!(
        bad_generate_mode.contains("unknown retopo mode"),
        "{bad_generate_mode}"
    );

    // Reopen the saved pattern: the UV edit document is restored in the pattern file.
    ok_tool(
        &mut server,
        30,
        "open_pattern",
        json!({ "path": saved_path.display().to_string() }),
    );
    let reopened = ok_tool(&mut server, 31, "get_pattern", json!({}));
    assert!(reopened["pattern"]["uv_edit"].is_object());
    assert_eq!(reopened["pattern"]["uv_edit"]["format"], "muslin-uv-edit");
    assert_eq!(reopened["pattern"]["uv_edit"]["version"], 1);
    assert!(
        reopened["pattern"]["uv_edit"]["island_count"]
            .as_u64()
            .unwrap()
            > 0
    );

    let _ = fs::remove_dir_all(&dir);
}
