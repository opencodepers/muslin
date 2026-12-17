//! Model Context Protocol (MCP) server for Muslin.
//!
//! The server speaks newline-delimited JSON-RPC 2.0 over stdio. It exposes the pattern model,
//! the cloth solver, OBJ export, and the software SVG preview as MCP tools. It uses the same
//! `muslin-core` crate as the CLI.

use muslin_core::export::{write_obj, write_preview_svg, PreviewOptions};
use muslin_core::templates::{add_rectangular_panel, create_pattern};
use muslin_core::{
    simulate, Pattern, PatternSummary, Result, SeamRef, SewingRelation, SimConfig,
    SimulationResult, TemplateKind, VERSION,
};
use serde::de::DeserializeOwned;
use serde::Deserialize;
use serde_json::{json, Map, Value};
use std::io::{self, BufRead, BufWriter, Write};
use std::path::Path;

/// MCP server name reported during `initialize`.
pub const SERVER_NAME: &str = "muslin";
/// Latest MCP protocol version implemented by this server (newline-delimited JSON-RPC over stdio).
pub const LATEST_PROTOCOL_VERSION: &str = "2025-06-18";
/// Protocol versions accepted from clients during `initialize`.
pub const SUPPORTED_PROTOCOL_VERSIONS: &[&str] = &["2025-06-18", "2025-03-26", "2024-11-05"];

const JSONRPC_VERSION: &str = "2.0";
const PARSE_ERROR: i64 = -32700;
const INVALID_REQUEST: i64 = -32600;
const METHOD_NOT_FOUND: i64 = -32601;
const INVALID_PARAMS: i64 = -32602;

/// Tool names in the order returned by `tools/list`.
pub const TOOL_NAMES: &[&str] = &[
    "get_state",
    "create_pattern",
    "open_pattern",
    "save_pattern",
    "get_pattern",
    "add_panel",
    "add_sewing",
    "run_simulation",
    "export_obj",
    "render_preview",
];

/// Stateful MCP server session. One instance serves one stdio connection.
#[derive(Default)]
pub struct McpServer {
    pattern: Option<Pattern>,
    last_result: Option<SimulationResult>,
    simulation_stale: bool,
}

impl McpServer {
    /// Create an empty session with no pattern loaded.
    pub fn new() -> Self {
        Self::default()
    }

    /// Borrow the current pattern, if any.
    pub fn pattern(&self) -> Option<&Pattern> {
        self.pattern.as_ref()
    }

    /// Borrow the most recent simulation result, if any.
    pub fn last_result(&self) -> Option<&SimulationResult> {
        self.last_result.as_ref()
    }

    /// Load and validate a pattern file into the session. Clears any previous simulation.
    pub fn open_pattern_file(&mut self, path: &Path) -> Result<PatternSummary> {
        let pattern = Pattern::load(path)?;
        let summary = pattern.summary()?;
        self.pattern = Some(pattern);
        self.last_result = None;
        self.simulation_stale = false;
        Ok(summary)
    }

    /// Handle one newline-delimited message. Returns a serialised JSON-RPC response, if any.
    pub fn handle_line(&mut self, line: &str) -> Option<String> {
        if line.trim().is_empty() {
            return None;
        }
        match serde_json::from_str::<Value>(line) {
            Ok(value) => self
                .handle_message(value)
                .map(|response| response.to_string()),
            Err(err) => Some(
                error_response(Value::Null, PARSE_ERROR, format!("Parse error: {err}")).to_string(),
            ),
        }
    }

    /// Handle one JSON-RPC message. Returns `None` for notifications.
    pub fn handle_message(&mut self, message: Value) -> Option<Value> {
        let Some(object) = message.as_object() else {
            return Some(error_response(
                Value::Null,
                INVALID_REQUEST,
                "JSON-RPC message must be an object",
            ));
        };
        let id_present = object.contains_key("id");
        let id = object.get("id").cloned().unwrap_or(Value::Null);

        let Some(method) = object.get("method").and_then(Value::as_str) else {
            return if id_present {
                Some(error_response(
                    id,
                    INVALID_REQUEST,
                    "JSON-RPC request must contain a string 'method'",
                ))
            } else {
                None
            };
        };

        // Notifications never receive a response. All MCP calls in this server are requests.
        if !id_present {
            return None;
        }

        let params = object.get("params");
        match method {
            "initialize" => {
                let requested = params
                    .and_then(|p| p.get("protocolVersion"))
                    .and_then(Value::as_str);
                let version = requested
                    .filter(|v| SUPPORTED_PROTOCOL_VERSIONS.contains(v))
                    .unwrap_or(LATEST_PROTOCOL_VERSION);
                Some(success_response(
                    id,
                    json!({
                        "protocolVersion": version,
                        "capabilities": { "tools": { "listChanged": false } },
                        "serverInfo": { "name": SERVER_NAME, "version": VERSION },
                        "instructions": "Muslin v0.1.0 MCP server. Create or open a pattern, edit it with add_panel and add_sewing, run a headless cloth simulation, then export OBJ or render an SVG preview. v0.1.0 has no GUI."
                    }),
                ))
            }
            "notifications/initialized" | "notifications/cancelled" => None,
            "ping" => Some(success_response(id, json!({}))),
            "tools/list" => Some(success_response(id, json!({ "tools": tool_definitions() }))),
            "tools/call" => Some(self.handle_tools_call(id, params)),
            other => Some(error_response(
                id,
                METHOD_NOT_FOUND,
                format!("Method not found: {other}"),
            )),
        }
    }

    /// Serve a stream of newline-delimited JSON-RPC messages until EOF.
    ///
    /// Responses are written one per line and flushed immediately. Non-protocol output is never
    /// written to `writer`.
    pub fn serve<R: BufRead, W: Write>(&mut self, mut reader: R, writer: &mut W) -> io::Result<()> {
        let mut line = String::new();
        loop {
            line.clear();
            let read = reader.read_line(&mut line)?;
            if read == 0 {
                break;
            }
            if let Some(response) = self.handle_line(&line) {
                writer.write_all(response.as_bytes())?;
                writer.write_all(b"\n")?;
                writer.flush()?;
            }
        }
        writer.flush()
    }

    /// Run the MCP server on the process's stdin and stdout.
    pub fn serve_stdio(&mut self) -> io::Result<()> {
        let stdin = io::stdin();
        let stdout = io::stdout();
        let mut writer = BufWriter::new(stdout.lock());
        self.serve(stdin.lock(), &mut writer)
    }

    fn handle_tools_call(&mut self, id: Value, params: Option<&Value>) -> Value {
        let Some(params_object) = params.and_then(Value::as_object) else {
            return error_response(
                id,
                INVALID_PARAMS,
                "tools/call requires an object 'params' with a string 'name'",
            );
        };
        let Some(name) = params_object.get("name").and_then(Value::as_str) else {
            return error_response(id, INVALID_PARAMS, "tools/call requires a string 'name'");
        };
        let arguments = params_object.get("arguments");
        match self.dispatch_tool(name, arguments) {
            Ok(value) => success_response(id, tool_success(&value)),
            Err(ToolFailure::UnknownTool) => {
                error_response(id, INVALID_PARAMS, format!("Unknown tool: {name}"))
            }
            Err(ToolFailure::Tool(message)) => success_response(id, tool_error_result(&message)),
        }
    }

    fn dispatch_tool(
        &mut self,
        name: &str,
        arguments: Option<&Value>,
    ) -> std::result::Result<Value, ToolFailure> {
        match name {
            "get_state" => {
                let _: NoArgs = parse_tool_args(name, arguments)?;
                self.get_state()
            }
            "create_pattern" => {
                let args: CreatePatternArgs = parse_tool_args(name, arguments)?;
                let kind = match args.template.as_deref() {
                    None => TemplateKind::Drape,
                    Some(template) => template
                        .parse::<TemplateKind>()
                        .map_err(|err| ToolFailure::Tool(err.to_string()))?,
                };
                let candidate = create_pattern(kind, args.name.as_deref());
                let summary = candidate
                    .summary()
                    .map_err(|err| ToolFailure::Tool(err.to_string()))?;
                self.pattern = Some(candidate);
                self.clear_simulation();
                Ok(json!({ "created": true, "pattern": summary }))
            }
            "open_pattern" => {
                let args: OpenPatternArgs = parse_tool_args(name, arguments)?;
                require_non_empty(name, "path", &args.path)?;
                let mut candidate_server = McpServer::new();
                let summary = candidate_server
                    .open_pattern_file(Path::new(&args.path))
                    .map_err(|err| ToolFailure::Tool(err.to_string()))?;
                self.pattern = candidate_server.pattern.take();
                self.clear_simulation();
                Ok(json!({ "opened": args.path, "pattern": summary }))
            }
            "save_pattern" => {
                let args: SavePatternArgs = parse_tool_args(name, arguments)?;
                require_non_empty(name, "path", &args.path)?;
                let pattern = self.require_pattern()?;
                let summary = pattern
                    .summary()
                    .map_err(|err| ToolFailure::Tool(err.to_string()))?;
                pattern
                    .save(Path::new(&args.path))
                    .map_err(|err| ToolFailure::Tool(err.to_string()))?;
                Ok(json!({ "saved": args.path, "pattern": summary }))
            }
            "get_pattern" => {
                let _: NoArgs = parse_tool_args(name, arguments)?;
                let pattern = self.require_pattern()?;
                let summary = pattern
                    .summary()
                    .map_err(|err| ToolFailure::Tool(err.to_string()))?;
                Ok(json!({ "pattern": pattern, "summary": summary }))
            }
            "add_panel" => {
                let args: AddPanelArgs = parse_tool_args(name, arguments)?;
                require_non_empty(name, "id", &args.id)?;
                let x_mm = args.x_mm.unwrap_or(0.0);
                let y_mm = args.y_mm.unwrap_or(0.0);
                let pattern = self
                    .pattern
                    .as_mut()
                    .ok_or_else(|| ToolFailure::Tool(NO_PATTERN_MESSAGE.to_owned()))?;
                add_rectangular_panel(
                    pattern,
                    &args.id,
                    args.name.as_deref(),
                    args.width_mm,
                    args.height_mm,
                    x_mm,
                    y_mm,
                )
                .map_err(|err| ToolFailure::Tool(err.to_string()))?;
                let summary = pattern
                    .summary()
                    .map_err(|err| ToolFailure::Tool(err.to_string()))?;
                self.mark_simulation_stale();
                Ok(json!({
                    "piece": {
                        "id": args.id,
                        "name": args.name.unwrap_or_else(|| args.id.clone()),
                        "width_mm": args.width_mm,
                        "height_mm": args.height_mm,
                        "x_mm": x_mm,
                        "y_mm": y_mm
                    },
                    "pattern": summary
                }))
            }
            "add_sewing" => {
                let args: AddSewingArgs = parse_tool_args(name, arguments)?;
                require_non_empty(name, "id", &args.id)?;
                for (field, value) in [
                    ("piece_a", &args.piece_a),
                    ("seam_a", &args.seam_a),
                    ("piece_b", &args.piece_b),
                    ("seam_b", &args.seam_b),
                ] {
                    require_non_empty(name, field, value)?;
                }
                let relation = SewingRelation {
                    id: args.id.clone(),
                    name: args.name.unwrap_or_else(|| args.id.clone()),
                    a: SeamRef {
                        piece: args.piece_a,
                        seam: args.seam_a,
                    },
                    b: SeamRef {
                        piece: args.piece_b,
                        seam: args.seam_b,
                    },
                    reverse_b: args.reverse_b.unwrap_or(false),
                };
                let pattern = self
                    .pattern
                    .as_mut()
                    .ok_or_else(|| ToolFailure::Tool(NO_PATTERN_MESSAGE.to_owned()))?;
                pattern.sewing.push(relation.clone());
                if let Err(err) = pattern.validate() {
                    pattern.sewing.pop();
                    return Err(ToolFailure::Tool(err.to_string()));
                }
                let summary = pattern
                    .summary()
                    .map_err(|err| ToolFailure::Tool(err.to_string()))?;
                self.mark_simulation_stale();
                Ok(json!({ "sewing": relation, "pattern": summary }))
            }
            "run_simulation" => {
                let args: RunSimulationArgs = parse_tool_args(name, arguments)?;
                let mut config = SimConfig::default();
                if let Some(value) = args.steps {
                    config.steps = value;
                }
                if let Some(value) = args.spacing_mm {
                    config.spacing_mm = value;
                }
                if let Some(value) = args.substeps {
                    config.substeps = value;
                }
                if let Some(value) = args.iterations {
                    config.iterations = value;
                }
                if let Some(value) = args.friction {
                    config.friction = value;
                }
                if let Some(value) = args.bend_stiffness {
                    config.bend_stiffness = value;
                }
                if let Some(value) = args.drop_height_m {
                    config.drop_height_m = value;
                }
                config
                    .validate()
                    .map_err(|err| ToolFailure::Tool(err.to_string()))?;
                let pattern = self.require_pattern()?;
                let result =
                    simulate(pattern, &config).map_err(|err| ToolFailure::Tool(err.to_string()))?;
                let response = json!({
                    "pattern_name": result.pattern_name,
                    "summary": result.summary,
                    "sewing": result.sewing,
                    "stale": false
                });
                self.last_result = Some(result);
                self.simulation_stale = false;
                Ok(response)
            }
            "export_obj" => {
                let args: ExportObjArgs = parse_tool_args(name, arguments)?;
                require_non_empty(name, "path", &args.path)?;
                let result = self.require_result()?;
                let bytes = write_obj(result, Path::new(&args.path))
                    .map_err(|err| ToolFailure::Tool(err.to_string()))?;
                Ok(json!({
                    "path": args.path,
                    "format": "obj",
                    "units": "metres",
                    "vertices": result.positions_m.len(),
                    "triangles": result.triangles.len(),
                    "bytes": bytes,
                    "stale": self.simulation_stale
                }))
            }
            "render_preview" => {
                let args: RenderPreviewArgs = parse_tool_args(name, arguments)?;
                require_non_empty(name, "path", &args.path)?;
                let options = PreviewOptions {
                    width: args.width.unwrap_or(1200),
                    height: args.height.unwrap_or(800),
                };
                options
                    .validate()
                    .map_err(|err| ToolFailure::Tool(err.to_string()))?;
                let result = self.require_result()?;
                let bytes = write_preview_svg(result, Path::new(&args.path), &options)
                    .map_err(|err| ToolFailure::Tool(err.to_string()))?;
                Ok(json!({
                    "path": args.path,
                    "format": "svg",
                    "width": options.width,
                    "height": options.height,
                    "bytes": bytes,
                    "stale": self.simulation_stale
                }))
            }
            _ => Err(ToolFailure::UnknownTool),
        }
    }

    fn get_state(&self) -> std::result::Result<Value, ToolFailure> {
        let pattern_summary = match &self.pattern {
            Some(pattern) => Some(
                pattern
                    .summary()
                    .map_err(|err| ToolFailure::Tool(err.to_string()))?,
            ),
            None => None,
        };
        let simulation = match &self.last_result {
            Some(result) => json!({
                "available": true,
                "stale": self.simulation_stale,
                "summary": result.summary
            }),
            None => json!({ "available": false, "stale": false }),
        };
        Ok(json!({
            "server": { "name": SERVER_NAME, "version": VERSION },
            "protocol": {
                "latest": LATEST_PROTOCOL_VERSION,
                "supported": SUPPORTED_PROTOCOL_VERSIONS
            },
            "pattern_loaded": self.pattern.is_some(),
            "pattern": pattern_summary,
            "simulation": simulation
        }))
    }

    fn require_pattern(&self) -> std::result::Result<&Pattern, ToolFailure> {
        self.pattern
            .as_ref()
            .ok_or_else(|| ToolFailure::Tool(NO_PATTERN_MESSAGE.to_owned()))
    }

    fn require_result(&self) -> std::result::Result<&SimulationResult, ToolFailure> {
        self.last_result
            .as_ref()
            .ok_or_else(|| ToolFailure::Tool(NO_SIMULATION_MESSAGE.to_owned()))
    }

    fn clear_simulation(&mut self) {
        self.last_result = None;
        self.simulation_stale = false;
    }

    fn mark_simulation_stale(&mut self) {
        if self.last_result.is_some() {
            self.simulation_stale = true;
        }
    }
}

const NO_PATTERN_MESSAGE: &str = "No pattern is loaded. Call create_pattern or open_pattern first.";
const NO_SIMULATION_MESSAGE: &str = "No simulation result is available. Call run_simulation first.";

enum ToolFailure {
    UnknownTool,
    Tool(String),
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct NoArgs {}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct CreatePatternArgs {
    #[serde(default)]
    template: Option<String>,
    #[serde(default)]
    name: Option<String>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct OpenPatternArgs {
    path: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct SavePatternArgs {
    path: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct AddPanelArgs {
    id: String,
    #[serde(default)]
    name: Option<String>,
    width_mm: f64,
    height_mm: f64,
    #[serde(default)]
    x_mm: Option<f64>,
    #[serde(default)]
    y_mm: Option<f64>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct AddSewingArgs {
    id: String,
    #[serde(default)]
    name: Option<String>,
    piece_a: String,
    seam_a: String,
    piece_b: String,
    seam_b: String,
    #[serde(default)]
    reverse_b: Option<bool>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RunSimulationArgs {
    #[serde(default)]
    steps: Option<usize>,
    #[serde(default)]
    spacing_mm: Option<f64>,
    #[serde(default)]
    substeps: Option<usize>,
    #[serde(default)]
    iterations: Option<usize>,
    #[serde(default)]
    friction: Option<f64>,
    #[serde(default)]
    bend_stiffness: Option<f64>,
    #[serde(default)]
    drop_height_m: Option<f64>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ExportObjArgs {
    path: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RenderPreviewArgs {
    path: String,
    #[serde(default)]
    width: Option<u32>,
    #[serde(default)]
    height: Option<u32>,
}

fn parse_tool_args<T: DeserializeOwned>(
    tool: &str,
    arguments: Option<&Value>,
) -> std::result::Result<T, ToolFailure> {
    let value = match arguments {
        None | Some(Value::Null) => Value::Object(Map::new()),
        Some(value) if value.is_object() => value.clone(),
        Some(_) => {
            return Err(ToolFailure::Tool(format!(
                "Invalid arguments for tool '{tool}': 'arguments' must be an object"
            )))
        }
    };
    serde_json::from_value(value)
        .map_err(|err| ToolFailure::Tool(format!("Invalid arguments for tool '{tool}': {err}")))
}

fn require_non_empty(tool: &str, field: &str, value: &str) -> std::result::Result<(), ToolFailure> {
    if value.trim().is_empty() {
        Err(ToolFailure::Tool(format!(
            "Invalid arguments for tool '{tool}': '{field}' must not be empty"
        )))
    } else {
        Ok(())
    }
}

fn success_response(id: Value, result: Value) -> Value {
    json!({ "jsonrpc": JSONRPC_VERSION, "id": id, "result": result })
}

fn error_response(id: Value, code: i64, message: impl Into<String>) -> Value {
    json!({
        "jsonrpc": JSONRPC_VERSION,
        "id": id,
        "error": { "code": code, "message": message.into() }
    })
}

fn tool_success(value: &Value) -> Value {
    let text = serde_json::to_string_pretty(value).unwrap_or_else(|_| "{}".to_owned());
    json!({
        "content": [ { "type": "text", "text": text } ],
        "structuredContent": value,
        "isError": false
    })
}

fn tool_error_result(message: &str) -> Value {
    json!({
        "content": [ { "type": "text", "text": message } ],
        "isError": true
    })
}

fn object_schema(properties: Value, required: &[&str]) -> Value {
    let mut schema = Map::new();
    schema.insert("type".to_owned(), json!("object"));
    schema.insert("properties".to_owned(), properties);
    schema.insert("additionalProperties".to_owned(), json!(false));
    if !required.is_empty() {
        schema.insert("required".to_owned(), json!(required));
    }
    Value::Object(schema)
}

/// JSON Schemas for every tool, in the order of [`TOOL_NAMES`].
pub fn tool_definitions() -> Vec<Value> {
    vec![
        json!({
            "name": "get_state",
            "description": "Query the current MCP session: loaded pattern summary, last simulation summary, staleness, and server version.",
            "inputSchema": object_schema(json!({}), &[])
        }),
        json!({
            "name": "create_pattern",
            "description": "Create a new in-memory pattern from a built-in template ('drape' with two sewn panels, or 'panel' with one pinned panel). Replaces the current pattern and clears any simulation.",
            "inputSchema": object_schema(json!({
                "template": { "type": "string", "enum": ["drape", "panel"], "default": "drape", "description": "Template to create." },
                "name": { "type": "string", "description": "Optional pattern name." }
            }), &[])
        }),
        json!({
            "name": "open_pattern",
            "description": "Load and validate a .muslin pattern JSON file from disk. Replaces the current pattern and clears any simulation.",
            "inputSchema": object_schema(json!({
                "path": { "type": "string", "description": "Path to the .muslin pattern file." }
            }), &["path"])
        }),
        json!({
            "name": "save_pattern",
            "description": "Validate and save the current pattern to a .muslin JSON file. Parent directories are created as needed.",
            "inputSchema": object_schema(json!({
                "path": { "type": "string", "description": "Destination path for the .muslin pattern file." }
            }), &["path"])
        }),
        json!({
            "name": "get_pattern",
            "description": "Return the full current pattern (pieces, Bezier outlines, seam lines, internal lines, sewing relations, pins) and its summary.",
            "inputSchema": object_schema(json!({}), &[])
        }),
        json!({
            "name": "add_panel",
            "description": "Add a straight rectangular panel with seam lines 'bottom', 'right', 'top', and 'left' to the current pattern. Marks any existing simulation as stale.",
            "inputSchema": object_schema(json!({
                "id": { "type": "string", "description": "Unique piece identifier." },
                "name": { "type": "string", "description": "Display name. Defaults to the id." },
                "width_mm": { "type": "number", "exclusiveMinimum": 0, "description": "Panel width in millimetres." },
                "height_mm": { "type": "number", "exclusiveMinimum": 0, "description": "Panel height in millimetres." },
                "x_mm": { "type": "number", "default": 0, "description": "Left edge X in pattern millimetres." },
                "y_mm": { "type": "number", "default": 0, "description": "Bottom edge Y in pattern millimetres." }
            }), &["id", "width_mm", "height_mm"])
        }),
        json!({
            "name": "add_sewing",
            "description": "Sew two seam lines together. Seam A maps to seam B start-to-start unless reverse_b is true. Marks any existing simulation as stale.",
            "inputSchema": object_schema(json!({
                "id": { "type": "string", "description": "Unique sewing relation identifier." },
                "name": { "type": "string", "description": "Display name. Defaults to the id." },
                "piece_a": { "type": "string", "description": "First piece identifier." },
                "seam_a": { "type": "string", "description": "Seam line identifier on piece_a." },
                "piece_b": { "type": "string", "description": "Second piece identifier." },
                "seam_b": { "type": "string", "description": "Seam line identifier on piece_b." },
                "reverse_b": { "type": "boolean", "default": false, "description": "Reverse seam B before pairing points." }
            }), &["id", "piece_a", "seam_a", "piece_b", "seam_b"])
        }),
        json!({
            "name": "run_simulation",
            "description": "Run the headless cloth solver on the current pattern with default settings optionally overridden. Stores the result for export_obj and render_preview.",
            "inputSchema": object_schema(json!({
                "steps": { "type": "integer", "minimum": 1, "description": "Number of time steps (default 180)." },
                "spacing_mm": { "type": "number", "minimum": 2, "maximum": 200, "description": "Mesh target spacing in millimetres (default 25)." },
                "substeps": { "type": "integer", "minimum": 1, "description": "Solver substeps per step (default 2)." },
                "iterations": { "type": "integer", "minimum": 1, "description": "Constraint iterations per substep (default 8)." },
                "friction": { "type": "number", "minimum": 0, "maximum": 1, "description": "Ground friction factor (default 0.35)." },
                "bend_stiffness": { "type": "number", "minimum": 0, "maximum": 1, "description": "Bend projection stiffness (default 0.15)." },
                "drop_height_m": { "type": "number", "description": "Initial flat layout height in metres (default 0.22)." }
            }), &[])
        }),
        json!({
            "name": "export_obj",
            "description": "Write the most recent simulation mesh as Wavefront OBJ (metres, Y up, smooth normals, one group per piece). Fails if no simulation has been run.",
            "inputSchema": object_schema(json!({
                "path": { "type": "string", "description": "Destination .obj path." }
            }), &["path"])
        }),
        json!({
            "name": "render_preview",
            "description": "Render the most recent simulation as a headless, shaded orthographic SVG preview. This is a software preview, not the future wgpu viewport.",
            "inputSchema": object_schema(json!({
                "path": { "type": "string", "description": "Destination .svg path." },
                "width": { "type": "integer", "minimum": 320, "maximum": 4096, "description": "Output width in pixels (default 1200)." },
                "height": { "type": "integer", "minimum": 240, "maximum": 4096, "description": "Output height in pixels (default 800)." }
            }), &["path"])
        }),
    ]
}
