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
    assert_eq!(result["serverInfo"]["version"], "0.1.0");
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
        json!(["drape", "panel"])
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
