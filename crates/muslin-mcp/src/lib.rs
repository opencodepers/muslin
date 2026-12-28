//! Model Context Protocol (MCP) server for Muslin.
//!
//! The server speaks newline-delimited JSON-RPC 2.0 over stdio. It exposes the pattern model,
//! the cloth solver, OBJ export, and the software SVG preview as MCP tools. It uses the same
//! `muslin-core` crate as the CLI.
#![recursion_limit = "512"]

use muslin_core::export::{
    write_animation_cache, write_obj_frames, write_preview_svg, PreviewOptions,
};
use muslin_core::templates::{add_rectangular_panel, create_pattern};
use muslin_core::{
    add_buttonhole, add_dart, add_ik_handle, add_internal_line, add_joint, add_pleat, add_point,
    add_seam, add_tack, add_trim, apply_ik_handle, apply_sewing_plan, auto_fit_pattern,
    export_fbx_string, export_obj_document, fasten_button, get_block, import_mesh_file,
    import_pattern_file, insert_block, list_blocks, mesh_document_summary, move_joint,
    propose_sewing, propose_sewing_with_tolerance, remove_buttonhole, remove_internal_line,
    remove_joint, remove_piece, remove_pleat, remove_point, remove_seam, remove_sewing,
    remove_tack, remove_trim, rename_joint, rename_piece, retarget_clip, rotate_dart, run_pipeline,
    run_regression_dir, set_dart_intake, set_joint_parent, set_outline_point, set_piece_layer,
    set_pin_release, set_segment_kind, set_sewing_stage, set_sewing_timing, set_tack_edge_target,
    set_tack_release, set_trim, set_zipper_open, sew_block, sew_seams, simulate,
    simulate_with_frames, sketch_to_draft, transfer_dart, unsew_block, unsew_seams, update_dart,
    write_fbx_with_options, write_glb, write_gltf, write_mesh_document_json, write_obj,
    write_obj_with_options, write_retopo_obj_with_options, AutoFitOptions, AvatarMeasurements,
    BlockKind, BlockSize, BodyMotion, BodyPose, BodySize, Buttonhole, DesignDraft,
    DesignFlowOptions, DesignSource, DesignUnderstanding, FabricKind, GarmentSpec, GltfOptions,
    InternalLineKind, LayerSetting, MeshProcessOptions, MeshState, ObjOptions, Pattern,
    PatternSummary, Pleat, PleatKind, PointField, PoseBlend, PressureMode, RemeshMode, Result,
    RetopoOptions, SeamRef, SegmentKind, SewingRelation, SimConfig, SimulationResult,
    SketchOptions, SolverKind, Tack, TackTarget, TemplateKind, Trim, TrimAttachment, TrimKind,
    UvMethod, ValidationReport, Vec2, Vec3, VERSION,
};
use muslin_core::{
    add_notch, bake_fabric_texture, export_fbx_with_texture, field_aligned_retopology,
    generate_from_prompt, generate_from_sketch, generate_from_spec, markings_summary, remove_notch,
    retopologize_with_edge_length, set_edge_seam_allowance, set_notch, set_piece_seam_allowance,
    uv_overlap_report, write_glb_with_texture, write_gltf_with_texture, write_obj_with_texture,
    write_texture_png, write_textured_retopo_obj, BakedTexture, FabricPaint, FabricPattern,
    FieldRetopoOptions, GenerateOptions, GeneratedDesign, NotchKind, RetopoMesh, RetopoMode,
    UvEditDocument, UvLayout, UvOverlapReport,
};
use muslin_core::{
    blend_motion_clips, duplicate_piece, grade_nest, grade_pattern, grade_set, grading_rule,
    grading_rules, import_motion_file, load_motion_clip, measurement_table, mirror_piece,
    move_dart, move_pleat, remove_dart, resize_dart, resize_pleat, retarget_motion_to_rig,
    retime_motion_clip, set_pleat_fold, set_pleat_spacing, write_motion_clip, write_pattern_file,
    GradeSize, MotionRetime,
};
use serde::de::DeserializeOwned;
use serde::Deserialize;
use serde_json::{json, Map, Value};
use std::collections::BTreeMap;
use std::io::{self, BufRead, BufWriter, Write};
use std::path::Path;

fn rig_joint_index(rig: &muslin_core::RigData, joint: &str) -> Result<usize> {
    if let Ok(index) = joint.parse::<usize>() {
        if index < rig.joints.len() {
            return Ok(index);
        }
    }
    rig.joints
        .iter()
        .position(|candidate| candidate.name == joint)
        .ok_or_else(|| {
            muslin_core::MuslinError::Simulation(format!("rig joint '{joint}' not found"))
        })
}

fn write_text_file(path: &Path, text: &str) -> Result<usize> {
    if let Some(parent) = path.parent() {
        if !parent.as_os_str().is_empty() {
            std::fs::create_dir_all(parent).map_err(|err| {
                muslin_core::MuslinError::Export(format!(
                    "cannot create directory {}: {err}",
                    parent.display()
                ))
            })?;
        }
    }
    std::fs::write(path, text).map_err(|err| {
        muslin_core::MuslinError::Export(format!("cannot write {}: {err}", path.display()))
    })?;
    Ok(text.len())
}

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
    "edit_piece",
    "add_sewing",
    "remove_sewing",
    "set_sewing_stage",
    "set_sewing_timing",
    "validate_pattern",
    "pattern_library",
    "design_from_prompt",
    "design_from_spec",
    "design_from_sketch",
    "review_design",
    "accept_design",
    "propose_sewing",
    "simulate_design",
    "auto_fit_pattern",
    "run_simulation",
    "export_obj",
    "export_mesh",
    "import_mesh",
    "render_preview",
    "render_viewport",
    "run_regression",
    "search_fabrics",
    "add_trim",
    "list_trims",
    "move_trim",
    "remove_trim",
    "list_blocks",
    "insert_block",
    "add_buttonhole",
    "list_buttonholes",
    "remove_buttonhole",
    "fasten_button",
    "unfasten_button",
    "set_zipper",
    "sew_block",
    "sew_seams",
    "unsew_seams",
    "list_sewing",
    "edit_rig",
    "retarget_rig",
    "export_rig",
    "unsew_block",
    "import_pattern",
    "grade_table",
    "grade_rules",
    "grade_pattern",
    "export_pattern",
    "import_motion",
    "retime_motion",
    "blend_motion",
    "apply_motion_to_rig",
    "generate_garment",
    "generate_from_sketch",
    "retopologize_mesh",
    "unwrap_uv",
    "bake_fabric_texture",
    "export_textured_mesh",
    "uv_mark_seam",
    "uv_unmark_seam",
    "uv_move_island",
    "uv_rotate_island",
    "uv_scale_island",
    "uv_repack",
    "uv_undo",
    "uv_redo",
    "uv_list_islands",
    "uv_overlap",
    "add_notch",
    "set_notch",
    "remove_notch",
    "list_notches",
    "set_seam_allowance",
    "list_seam_allowances",
];

/// Stateful MCP server session. One instance serves one stdio connection.
#[derive(Default)]
pub struct McpServer {
    pattern: Option<Pattern>,
    last_result: Option<SimulationResult>,
    simulation_stale: bool,
    draft: Option<DesignDraft>,
    generated: Option<GeneratedDesign>,
    retopo: Option<RetopoMesh>,
    uv_layout: Option<UvLayout>,
    baked_texture: Option<BakedTexture>,
    baked_paint: Option<FabricPaint>,
    uv_edit: Option<UvEditDocument>,
    uv_edit_layout: Option<UvLayout>,
    uv_edit_overlap: Option<UvOverlapReport>,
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
        self.draft = None;
        self.clear_derived();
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
                        "instructions": "Muslin v2.1.0 offline MCP server. Generate a complete garment locally from one text prompt or structured spec with generate_garment, or from a clean SVG/PNG front-and-back line sketch with generate_from_sketch: parsed intents or traced contours become pattern pieces, sewing, an avatar try-on simulation, target-edge quad retopology, a seam-aware UV unwrap checked for overlaps, and a baked fabric-paint texture atlas (plain, stripes, checks, denim twill). No network, API key, or runtime model download is used; the generator is deterministic and procedural, not a neural image-to-pattern model. Refine the mesh with retopologize_mesh (mode target-edge or field-aligned), unwrap_uv, and bake_fabric_texture, then write textured OBJ/MTL, retopo OBJ, ASCII FBX, glTF, or GLB with export_textured_mesh. v2.1.0 adds manual UV seam and packing tools (uv_mark_seam, uv_unmark_seam, uv_move_island, uv_rotate_island, uv_scale_island, uv_repack, uv_undo, uv_redo, uv_list_islands, uv_overlap) and pattern notch/seam-allowance tools (add_notch, set_notch, remove_notch, list_notches, set_seam_allowance, list_seam_allowances). Existing design_from_prompt/design_from_spec/design_from_sketch, simulate_design, run_simulation, export_mesh, render_preview, render_viewport, and regression tools remain available."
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
            "search_fabrics" => {
                let args: SearchFabricsArgs = parse_tool_args(name, arguments)?;
                let query = args.query.unwrap_or_default();
                let fabrics: Vec<_> = muslin_core::search_fabrics(&query)
                    .into_iter()
                    .map(|info| {
                        json!({
                            "id": info.id,
                            "name": info.name,
                            "category": info.category,
                            "description": info.description,
                            "tags": info.tags,
                            "params": info.params,
                            "material": info.material
                        })
                    })
                    .collect();
                Ok(json!({ "query": query, "count": fabrics.len(), "fabrics": fabrics }))
            }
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
                self.draft = None;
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
            "edit_piece" => {
                let args: EditPieceArgs = parse_tool_args(name, arguments)?;
                require_non_empty(name, "action", &args.action)?;
                if args.action != "grade_set" {
                    require_non_empty(name, "piece", &args.piece)?;
                }
                let pattern = self
                    .pattern
                    .as_mut()
                    .ok_or_else(|| ToolFailure::Tool(NO_PATTERN_MESSAGE.to_owned()))?;
                let detail = apply_edit_piece(pattern, &args)
                    .map_err(|err| ToolFailure::Tool(err.to_string()))?;
                let summary = pattern
                    .summary()
                    .map_err(|err| ToolFailure::Tool(err.to_string()))?;
                self.mark_simulation_stale();
                Ok(json!({
                    "piece": args.piece,
                    "action": args.action,
                    "detail": detail,
                    "pattern": summary
                }))
            }
            "add_trim" => {
                let args: AddTrimArgs = parse_tool_args(name, arguments)?;
                require_non_empty(name, "id", &args.id)?;
                require_non_empty(name, "piece", &args.piece)?;
                let kind = parse_trim_kind(args.kind.as_deref().unwrap_or("button"))?;
                let attachment = match (args.seam, args.line) {
                    (Some(seam), None) => TrimAttachment::Seam { seam },
                    (None, Some(line)) => TrimAttachment::InternalLine { line },
                    (None, None) => {
                        return Err(ToolFailure::Tool(
                            "add_trim requires 'seam' or 'line'".to_owned(),
                        ))
                    }
                    (Some(_), Some(_)) => {
                        return Err(ToolFailure::Tool(
                            "add_trim accepts only one of 'seam' or 'line'".to_owned(),
                        ))
                    }
                };
                let material = match &args.material {
                    Some(value) => value
                        .parse::<FabricKind>()
                        .map_err(|err| ToolFailure::Tool(err.to_string()))?,
                    None => FabricKind::CottonPoplin,
                };
                let trim = Trim {
                    id: args.id.clone(),
                    name: args.name.unwrap_or_else(|| args.id.clone()),
                    piece: args.piece,
                    kind,
                    attachment,
                    spacing_mm: args.spacing_mm.unwrap_or(60.0),
                    size_mm: args.size_mm.unwrap_or(18.0),
                    offset_mm: args.offset_mm.unwrap_or(0.0),
                    start_mm: args.start_mm.unwrap_or(0.0),
                    material,
                    buttonhole: None,
                    fastened: true,
                    open_fraction: 0.0,
                };
                let pattern = self
                    .pattern
                    .as_mut()
                    .ok_or_else(|| ToolFailure::Tool(NO_PATTERN_MESSAGE.to_owned()))?;
                let added =
                    add_trim(pattern, trim).map_err(|err| ToolFailure::Tool(err.to_string()))?;
                let summary = pattern
                    .summary()
                    .map_err(|err| ToolFailure::Tool(err.to_string()))?;
                self.mark_simulation_stale();
                Ok(json!({ "trim": added, "pattern": summary, "stale": self.simulation_stale }))
            }
            "list_trims" => {
                let args: ListTrimsArgs = parse_tool_args(name, arguments)?;
                let pattern = self.require_pattern()?;
                let trims: Vec<Trim> = pattern
                    .trims
                    .iter()
                    .filter(|trim| {
                        args.piece
                            .as_deref()
                            .is_none_or(|piece| trim.piece == piece)
                    })
                    .cloned()
                    .collect();
                Ok(json!({ "count": trims.len(), "trims": trims }))
            }
            "move_trim" => {
                let args: MoveTrimArgs = parse_tool_args(name, arguments)?;
                require_non_empty(name, "id", &args.id)?;
                if args.offset_mm.is_none()
                    && args.start_mm.is_none()
                    && args.spacing_mm.is_none()
                    && args.size_mm.is_none()
                    && args.material.is_none()
                {
                    return Err(ToolFailure::Tool(
                        "move_trim needs at least one of offset_mm, start_mm, spacing_mm, size_mm, or material"
                            .to_owned(),
                    ));
                }
                let material = match &args.material {
                    Some(value) => Some(
                        value
                            .parse::<FabricKind>()
                            .map_err(|err| ToolFailure::Tool(err.to_string()))?,
                    ),
                    None => None,
                };
                let pattern = self
                    .pattern
                    .as_mut()
                    .ok_or_else(|| ToolFailure::Tool(NO_PATTERN_MESSAGE.to_owned()))?;
                let mut trim = pattern
                    .trims
                    .iter()
                    .find(|trim| trim.id == args.id)
                    .cloned()
                    .ok_or_else(|| ToolFailure::Tool(format!("trim '{}' not found", args.id)))?;
                if let Some(value) = args.offset_mm {
                    trim.offset_mm = value;
                }
                if let Some(value) = args.start_mm {
                    trim.start_mm = value;
                }
                if let Some(value) = args.spacing_mm {
                    trim.spacing_mm = value;
                }
                if let Some(value) = args.size_mm {
                    trim.size_mm = value;
                }
                if let Some(value) = material {
                    trim.material = value;
                }
                let updated = trim.clone();
                set_trim(pattern, trim).map_err(|err| ToolFailure::Tool(err.to_string()))?;
                let summary = pattern
                    .summary()
                    .map_err(|err| ToolFailure::Tool(err.to_string()))?;
                self.mark_simulation_stale();
                Ok(json!({ "trim": updated, "pattern": summary, "stale": self.simulation_stale }))
            }
            "remove_trim" => {
                let args: RemoveTrimArgs = parse_tool_args(name, arguments)?;
                require_non_empty(name, "id", &args.id)?;
                let pattern = self
                    .pattern
                    .as_mut()
                    .ok_or_else(|| ToolFailure::Tool(NO_PATTERN_MESSAGE.to_owned()))?;
                remove_trim(pattern, &args.id).map_err(|err| ToolFailure::Tool(err.to_string()))?;
                let summary = pattern
                    .summary()
                    .map_err(|err| ToolFailure::Tool(err.to_string()))?;
                self.mark_simulation_stale();
                Ok(
                    json!({ "removed": args.id, "pattern": summary, "stale": self.simulation_stale }),
                )
            }
            "add_buttonhole" => {
                let args: AddButtonholeArgs = parse_tool_args(name, arguments)?;
                require_non_empty(name, "id", &args.id)?;
                require_non_empty(name, "piece", &args.piece)?;
                let hole = Buttonhole {
                    id: args.id.clone(),
                    name: args.name.unwrap_or_else(|| args.id.clone()),
                    piece: args.piece,
                    at: muslin_core::Vec2::new(args.x_mm, args.y_mm),
                    angle_deg: args.angle_deg.unwrap_or(0.0),
                    length_mm: args.length_mm.unwrap_or(22.0),
                };
                let pattern = self
                    .pattern
                    .as_mut()
                    .ok_or_else(|| ToolFailure::Tool(NO_PATTERN_MESSAGE.to_owned()))?;
                let added = add_buttonhole(pattern, hole)
                    .map_err(|err| ToolFailure::Tool(err.to_string()))?;
                let summary = pattern
                    .summary()
                    .map_err(|err| ToolFailure::Tool(err.to_string()))?;
                self.mark_simulation_stale();
                Ok(
                    json!({ "buttonhole": added, "pattern": summary, "stale": self.simulation_stale }),
                )
            }
            "list_buttonholes" => {
                let args: ListButtonholesArgs = parse_tool_args(name, arguments)?;
                let pattern = self.require_pattern()?;
                let holes: Vec<Buttonhole> = pattern
                    .buttonholes
                    .iter()
                    .filter(|hole| {
                        args.piece
                            .as_deref()
                            .is_none_or(|piece| hole.piece == piece)
                    })
                    .cloned()
                    .collect();
                Ok(json!({ "count": holes.len(), "buttonholes": holes }))
            }
            "remove_buttonhole" => {
                let args: RemoveButtonholeArgs = parse_tool_args(name, arguments)?;
                require_non_empty(name, "id", &args.id)?;
                let pattern = self
                    .pattern
                    .as_mut()
                    .ok_or_else(|| ToolFailure::Tool(NO_PATTERN_MESSAGE.to_owned()))?;
                remove_buttonhole(pattern, &args.id)
                    .map_err(|err| ToolFailure::Tool(err.to_string()))?;
                let summary = pattern
                    .summary()
                    .map_err(|err| ToolFailure::Tool(err.to_string()))?;
                self.mark_simulation_stale();
                Ok(
                    json!({ "removed": args.id, "pattern": summary, "stale": self.simulation_stale }),
                )
            }
            "fasten_button" => {
                let args: FastenButtonArgs = parse_tool_args(name, arguments)?;
                require_non_empty(name, "trim", &args.trim)?;
                require_non_empty(name, "buttonhole", &args.buttonhole)?;
                let pattern = self
                    .pattern
                    .as_mut()
                    .ok_or_else(|| ToolFailure::Tool(NO_PATTERN_MESSAGE.to_owned()))?;
                let trim = fasten_button(pattern, &args.trim, Some(&args.buttonhole), true)
                    .map_err(|err| ToolFailure::Tool(err.to_string()))?;
                let summary = pattern
                    .summary()
                    .map_err(|err| ToolFailure::Tool(err.to_string()))?;
                self.mark_simulation_stale();
                Ok(json!({ "trim": trim, "pattern": summary, "stale": self.simulation_stale }))
            }
            "unfasten_button" => {
                let args: UnfastenButtonArgs = parse_tool_args(name, arguments)?;
                require_non_empty(name, "trim", &args.trim)?;
                let pattern = self
                    .pattern
                    .as_mut()
                    .ok_or_else(|| ToolFailure::Tool(NO_PATTERN_MESSAGE.to_owned()))?;
                let trim = fasten_button(pattern, &args.trim, None, false)
                    .map_err(|err| ToolFailure::Tool(err.to_string()))?;
                let summary = pattern
                    .summary()
                    .map_err(|err| ToolFailure::Tool(err.to_string()))?;
                self.mark_simulation_stale();
                Ok(json!({ "trim": trim, "pattern": summary, "stale": self.simulation_stale }))
            }
            "set_zipper" => {
                let args: SetZipperArgs = parse_tool_args(name, arguments)?;
                require_non_empty(name, "trim", &args.trim)?;
                let pattern = self
                    .pattern
                    .as_mut()
                    .ok_or_else(|| ToolFailure::Tool(NO_PATTERN_MESSAGE.to_owned()))?;
                let trim = set_zipper_open(pattern, &args.trim, args.open_fraction)
                    .map_err(|err| ToolFailure::Tool(err.to_string()))?;
                let summary = pattern
                    .summary()
                    .map_err(|err| ToolFailure::Tool(err.to_string()))?;
                self.mark_simulation_stale();
                Ok(json!({ "trim": trim, "pattern": summary, "stale": self.simulation_stale }))
            }
            "sew_block" => {
                let args: SewBlockArgs = parse_tool_args(name, arguments)?;
                require_non_empty(name, "piece", &args.piece)?;
                let pattern = self
                    .pattern
                    .as_mut()
                    .ok_or_else(|| ToolFailure::Tool(NO_PATTERN_MESSAGE.to_owned()))?;
                let created = sew_block(pattern, &args.piece, args.target.as_deref())
                    .map_err(|err| ToolFailure::Tool(err.to_string()))?;
                let summary = pattern
                    .summary()
                    .map_err(|err| ToolFailure::Tool(err.to_string()))?;
                self.mark_simulation_stale();
                Ok(
                    json!({ "piece": args.piece, "created": created, "pattern": summary, "stale": self.simulation_stale }),
                )
            }
            "unsew_block" => {
                let args: UnsewBlockArgs = parse_tool_args(name, arguments)?;
                require_non_empty(name, "piece", &args.piece)?;
                let pattern = self
                    .pattern
                    .as_mut()
                    .ok_or_else(|| ToolFailure::Tool(NO_PATTERN_MESSAGE.to_owned()))?;
                let removed = unsew_block(pattern, &args.piece)
                    .map_err(|err| ToolFailure::Tool(err.to_string()))?;
                let summary = pattern
                    .summary()
                    .map_err(|err| ToolFailure::Tool(err.to_string()))?;
                self.mark_simulation_stale();
                Ok(
                    json!({ "piece": args.piece, "removed": removed, "pattern": summary, "stale": self.simulation_stale }),
                )
            }
            "grade_table" => {
                let _: NoArgs = parse_tool_args(name, arguments)?;
                Ok(json!({ "sizes": measurement_table() }))
            }
            "grade_rules" => {
                let args: GradeRulesArgs = parse_tool_args(name, arguments)?;
                require_non_empty(name, "base", &args.base)?;
                let base: GradeSize = args
                    .base
                    .parse()
                    .map_err(|err: muslin_core::MuslinError| ToolFailure::Tool(err.to_string()))?;
                Ok(json!({ "base": base, "rules": grading_rules(base) }))
            }
            "grade_pattern" => {
                let args: GradePatternArgs = parse_tool_args(name, arguments)?;
                require_non_empty(name, "base", &args.base)?;
                let base: GradeSize = args
                    .base
                    .parse()
                    .map_err(|err: muslin_core::MuslinError| ToolFailure::Tool(err.to_string()))?;
                let pattern = self.require_pattern()?.clone();
                let nest_layout = args.as_nest.unwrap_or(false) || args.sizes.is_some();
                let (graded, rule, targets) = if nest_layout {
                    let sizes: Vec<GradeSize> = match &args.sizes {
                        Some(list) if !list.is_empty() => list
                            .iter()
                            .map(|s| {
                                s.parse::<GradeSize>()
                                    .map_err(|err| ToolFailure::Tool(err.to_string()))
                            })
                            .collect::<std::result::Result<Vec<_>, _>>()?,
                        _ => GradeSize::ALL.to_vec(),
                    };
                    let spacing = args.spacing_mm.unwrap_or(40.0);
                    let nest = grade_nest(&pattern, base, &sizes, spacing)
                        .map_err(|err| ToolFailure::Tool(err.to_string()))?;
                    (
                        nest,
                        grading_rule(base, base)
                            .map_err(|err| ToolFailure::Tool(err.to_string()))?,
                        sizes,
                    )
                } else {
                    let size = args.size.as_deref().ok_or_else(|| {
                        ToolFailure::Tool(
                            "grade_pattern requires 'size' or 'sizes' (nest layout)".to_owned(),
                        )
                    })?;
                    require_non_empty(name, "size", size)?;
                    let target: GradeSize =
                        size.parse().map_err(|err: muslin_core::MuslinError| {
                            ToolFailure::Tool(err.to_string())
                        })?;
                    let rule = grading_rule(base, target)
                        .map_err(|err| ToolFailure::Tool(err.to_string()))?;
                    let graded = grade_pattern(&pattern, base, target)
                        .map_err(|err| ToolFailure::Tool(err.to_string()))?;
                    (graded, rule, vec![target])
                };
                graded
                    .validate()
                    .map_err(|err| ToolFailure::Tool(err.to_string()))?;
                let summary = graded
                    .summary()
                    .map_err(|err| ToolFailure::Tool(err.to_string()))?;
                let mut saved: Option<Value> = None;
                if let Some(path) = &args.save_path {
                    require_non_empty(name, "save_path", path)?;
                    graded
                        .save(Path::new(path))
                        .map_err(|err| ToolFailure::Tool(err.to_string()))?;
                    saved = Some(json!({ "kind": "muslin", "path": path }));
                }
                if let Some(path) = &args.export_path {
                    require_non_empty(name, "export_path", path)?;
                    let bytes = write_pattern_file(Path::new(path), &graded)
                        .map_err(|err| ToolFailure::Tool(err.to_string()))?;
                    saved = Some(json!({ "kind": "pattern", "path": path, "bytes": bytes }));
                }
                let applied = args.apply.unwrap_or(false);
                if applied {
                    self.pattern = Some(graded.clone());
                    self.clear_simulation();
                }
                Ok(json!({
                    "base": base,
                    "targets": targets,
                    "rule": rule,
                    "nest": nest_layout,
                    "pattern": summary,
                    "saved": saved,
                    "applied": applied,
                }))
            }
            "export_pattern" => {
                let args: ExportPatternArgs = parse_tool_args(name, arguments)?;
                require_non_empty(name, "path", &args.path)?;
                let pattern = self.require_pattern()?;
                let path = Path::new(&args.path);
                let format = args
                    .format
                    .as_deref()
                    .map(str::to_ascii_lowercase)
                    .or_else(|| {
                        path.extension()
                            .and_then(|ext| ext.to_str())
                            .map(str::to_ascii_lowercase)
                    })
                    .ok_or_else(|| {
                        ToolFailure::Tool(
                            "export_pattern needs a .svg or .dxf path or format".to_owned(),
                        )
                    })?;
                if format != "svg" && format != "dxf" {
                    return Err(ToolFailure::Tool(format!(
                        "unsupported pattern export format '{format}' (expected svg or dxf)"
                    )));
                }
                let extension = path
                    .extension()
                    .and_then(|ext| ext.to_str())
                    .map(str::to_ascii_lowercase)
                    .unwrap_or_default();
                if !extension.is_empty() && extension != format {
                    return Err(ToolFailure::Tool(format!(
                        "export path extension '.{extension}' does not match format '{format}'"
                    )));
                }
                let bytes = write_pattern_file(path, pattern)
                    .map_err(|err| ToolFailure::Tool(err.to_string()))?;
                let dart_count = pattern
                    .pieces
                    .iter()
                    .flat_map(|piece| piece.internal_lines.iter())
                    .filter(|line| line.dart.is_some())
                    .count();
                Ok(json!({
                    "path": args.path,
                    "format": format,
                    "bytes": bytes,
                    "pieces": pattern.pieces.len(),
                    "darts": dart_count,
                    "pleats": pattern.pleats.len(),
                }))
            }
            "import_motion" => {
                let args: ImportMotionArgs = parse_tool_args(name, arguments)?;
                require_non_empty(name, "path", &args.path)?;
                let clip = import_motion_file(Path::new(&args.path), args.name.as_deref())
                    .map_err(|err| ToolFailure::Tool(err.to_string()))?;
                let retime = MotionRetime {
                    speed: args.speed.unwrap_or(1.0),
                    start_s: args.start_s.unwrap_or(0.0),
                    duration_s: args.duration_s,
                    sample_fps: args.sample_fps.unwrap_or(clip.fps),
                };
                let retimed = retime_motion_clip(&clip, &retime)
                    .map_err(|err| ToolFailure::Tool(err.to_string()))?;
                let mut saved: Option<Value> = None;
                if let Some(path) = &args.save_path {
                    require_non_empty(name, "save_path", path)?;
                    let bytes = write_motion_clip(&retimed, Path::new(path))
                        .map_err(|err| ToolFailure::Tool(err.to_string()))?;
                    saved = Some(json!({ "path": path, "bytes": bytes }));
                }
                let mut rig_clip: Option<Value> = None;
                if let Some(result_path) = &args.result_path {
                    require_non_empty(name, "result_path", result_path)?;
                    let mut result = SimulationResult::load(Path::new(result_path))
                        .map_err(|err| ToolFailure::Tool(err.to_string()))?;
                    let rig = result.rig.as_mut().ok_or_else(|| {
                        ToolFailure::Tool(
                            "result has no rig; run_simulation with rig_animation first".to_owned(),
                        )
                    })?;
                    let clip =
                        retarget_motion_to_rig(rig, &clip, &retime, args.clip_name.as_deref())
                            .map_err(|err| ToolFailure::Tool(err.to_string()))?;
                    let clip_name = clip.name.clone();
                    let tracks = clip.tracks.len();
                    let keys = clip.times_s.len();
                    let duration = muslin_core::rig_clip_duration(&clip);
                    let clips: Vec<String> = rig.clips.iter().map(|c| c.name.clone()).collect();
                    result
                        .validate()
                        .map_err(|err| ToolFailure::Tool(err.to_string()))?;
                    let destination = args.output_path.as_deref().unwrap_or(result_path.as_str());
                    result
                        .save(Path::new(destination))
                        .map_err(|err| ToolFailure::Tool(err.to_string()))?;
                    rig_clip = Some(json!({
                        "name": clip_name,
                        "tracks": tracks,
                        "keys": keys,
                        "duration_s": duration,
                        "path": destination,
                        "clips": clips,
                    }));
                }
                Ok(json!({
                    "clip": motion_summary(&clip),
                    "retimed": motion_summary(&retimed),
                    "retime": retime,
                    "saved": saved,
                    "rig_clip": rig_clip,
                }))
            }
            "retime_motion" => {
                let args: RetimeMotionArgs = parse_tool_args(name, arguments)?;
                require_non_empty(name, "input", &args.input)?;
                require_non_empty(name, "output", &args.output)?;
                let clip = load_motion_path(Path::new(&args.input))?;
                let retime = MotionRetime {
                    speed: args.speed.unwrap_or(1.0),
                    start_s: args.start_s.unwrap_or(0.0),
                    duration_s: args.duration_s,
                    sample_fps: args.sample_fps.unwrap_or(clip.fps),
                };
                let retimed = retime_motion_clip(&clip, &retime)
                    .map_err(|err| ToolFailure::Tool(err.to_string()))?;
                let bytes = write_motion_clip(&retimed, Path::new(&args.output))
                    .map_err(|err| ToolFailure::Tool(err.to_string()))?;
                Ok(json!({
                    "input": args.input,
                    "output": args.output,
                    "bytes": bytes,
                    "clip": motion_summary(&retimed),
                    "retime": retime,
                }))
            }
            "blend_motion" => {
                let args: BlendMotionArgs = parse_tool_args(name, arguments)?;
                require_non_empty(name, "path_a", &args.path_a)?;
                require_non_empty(name, "path_b", &args.path_b)?;
                let a = load_motion_path(Path::new(&args.path_a))?;
                let b = load_motion_path(Path::new(&args.path_b))?;
                let name = args.name.as_deref().unwrap_or("blend");
                let blended = blend_motion_clips(&a, &b, args.weight, name)
                    .map_err(|err| ToolFailure::Tool(err.to_string()))?;
                let mut bytes: Option<usize> = None;
                if let Some(output) = &args.output {
                    require_non_empty(name, "output", output)?;
                    bytes = Some(
                        write_motion_clip(&blended, Path::new(output))
                            .map_err(|err| ToolFailure::Tool(err.to_string()))?,
                    );
                }
                Ok(json!({
                    "weight": args.weight,
                    "output": args.output,
                    "bytes": bytes,
                    "clip": motion_summary(&blended),
                }))
            }
            "apply_motion_to_rig" => {
                let args: ApplyMotionArgs = parse_tool_args(name, arguments)?;
                require_non_empty(name, "motion_path", &args.motion_path)?;
                require_non_empty(name, "result_path", &args.result_path)?;
                let clip = import_motion_file(Path::new(&args.motion_path), None)
                    .map_err(|err| ToolFailure::Tool(err.to_string()))?;
                let retime = MotionRetime {
                    speed: args.speed.unwrap_or(1.0),
                    start_s: args.start_s.unwrap_or(0.0),
                    duration_s: args.duration_s,
                    sample_fps: args.sample_fps.unwrap_or(clip.fps),
                };
                let mut result = SimulationResult::load(Path::new(&args.result_path))
                    .map_err(|err| ToolFailure::Tool(err.to_string()))?;
                let rig = result.rig.as_mut().ok_or_else(|| {
                    ToolFailure::Tool(
                        "result has no rig; run_simulation with rig_animation first".to_owned(),
                    )
                })?;
                let rig_clip =
                    retarget_motion_to_rig(rig, &clip, &retime, args.clip_name.as_deref())
                        .map_err(|err| ToolFailure::Tool(err.to_string()))?;
                let clip_name = rig_clip.name.clone();
                let tracks = rig_clip.tracks.len();
                let keys = rig_clip.times_s.len();
                let duration = muslin_core::rig_clip_duration(&rig_clip);
                let clips: Vec<String> = rig.clips.iter().map(|c| c.name.clone()).collect();
                result
                    .validate()
                    .map_err(|err| ToolFailure::Tool(err.to_string()))?;
                let destination = args
                    .output_path
                    .as_deref()
                    .unwrap_or(args.result_path.as_str());
                result
                    .save(Path::new(destination))
                    .map_err(|err| ToolFailure::Tool(err.to_string()))?;
                Ok(json!({
                    "destination": destination,
                    "rig_clip": {
                        "name": clip_name,
                        "tracks": tracks,
                        "keys": keys,
                        "duration_s": duration,
                    },
                    "clips": clips,
                    "clip": motion_summary(&clip),
                    "retime": retime,
                }))
            }
            "import_pattern" => {
                let args: ImportPatternArgs = parse_tool_args(name, arguments)?;
                require_non_empty(name, "path", &args.path)?;
                let options = muslin_core::PatternImportOptions {
                    scale: args.scale.unwrap_or(1.0),
                    layer: args.layer.unwrap_or(0),
                    sew_matching_edges: args.sew_matching_edges.unwrap_or(true),
                };
                let (mut pattern, report) = import_pattern_file(Path::new(&args.path), &options)
                    .map_err(|err| ToolFailure::Tool(err.to_string()))?;
                if let Some(new_name) = &args.name {
                    pattern.name = new_name.clone();
                }
                pattern
                    .validate()
                    .map_err(|err| ToolFailure::Tool(err.to_string()))?;
                let summary = pattern
                    .summary()
                    .map_err(|err| ToolFailure::Tool(err.to_string()))?;
                if let Some(output) = &args.output {
                    pattern
                        .save(Path::new(output))
                        .map_err(|err| ToolFailure::Tool(err.to_string()))?;
                }
                self.pattern = Some(pattern);
                self.last_result = None;
                self.simulation_stale = false;
                self.clear_derived();
                Ok(json!({ "report": report, "pattern": summary, "output": args.output }))
            }
            "sew_seams" => {
                let args: SewSeamsArgs = parse_tool_args(name, arguments)?;
                for (field, value) in [
                    ("piece_a", &args.piece_a),
                    ("seam_a", &args.seam_a),
                    ("piece_b", &args.piece_b),
                    ("seam_b", &args.seam_b),
                ] {
                    require_non_empty(name, field, value)?;
                }
                let pattern = self
                    .pattern
                    .as_mut()
                    .ok_or_else(|| ToolFailure::Tool(NO_PATTERN_MESSAGE.to_owned()))?;
                let relation = sew_seams(
                    pattern,
                    &args.piece_a,
                    &args.seam_a,
                    &args.piece_b,
                    &args.seam_b,
                    args.name.as_deref(),
                    args.reverse_b.unwrap_or(false),
                )
                .map_err(|err| ToolFailure::Tool(err.to_string()))?;
                let summary = pattern
                    .summary()
                    .map_err(|err| ToolFailure::Tool(err.to_string()))?;
                self.mark_simulation_stale();
                Ok(
                    json!({ "sewing": relation, "pattern": summary, "stale": self.simulation_stale }),
                )
            }
            "unsew_seams" => {
                let args: UnsewSeamsArgs = parse_tool_args(name, arguments)?;
                require_non_empty(name, "id", &args.id)?;
                let pattern = self
                    .pattern
                    .as_mut()
                    .ok_or_else(|| ToolFailure::Tool(NO_PATTERN_MESSAGE.to_owned()))?;
                unsew_seams(pattern, &args.id).map_err(|err| ToolFailure::Tool(err.to_string()))?;
                let summary = pattern
                    .summary()
                    .map_err(|err| ToolFailure::Tool(err.to_string()))?;
                self.mark_simulation_stale();
                Ok(
                    json!({ "removed": args.id, "pattern": summary, "stale": self.simulation_stale }),
                )
            }
            "list_sewing" => {
                let pattern = self
                    .pattern
                    .as_ref()
                    .ok_or_else(|| ToolFailure::Tool(NO_PATTERN_MESSAGE.to_owned()))?;
                let seams: Vec<Value> = pattern
                    .sewing
                    .iter()
                    .map(|relation| {
                        let found = |reference: &SeamRef| -> bool {
                            pattern.pieces.iter().any(|piece| {
                                piece.id == reference.piece && piece.seam(&reference.seam).is_some()
                            })
                        };
                        json!({
                            "id": relation.id,
                            "name": relation.name,
                            "a": relation.a,
                            "b": relation.b,
                            "reverse_b": relation.reverse_b,
                            "stage": relation.stage,
                            "start_step": relation.start_step,
                            "release_step": relation.release_step,
                            "seams_present": found(&relation.a) && found(&relation.b),
                        })
                    })
                    .collect();
                Ok(json!({ "count": seams.len(), "sewing": seams }))
            }
            "edit_rig" => {
                let args: EditRigArgs = parse_tool_args(name, arguments)?;
                let result = self
                    .last_result
                    .as_mut()
                    .ok_or_else(|| ToolFailure::Tool(NO_SIMULATION_MESSAGE.to_owned()))?;
                if result.rig.is_none() {
                    if result.frames.len() < 2 {
                        return Err(ToolFailure::Tool(
                            "result has no rig and fewer than two captured frames; run_simulation with frames first"
                                .to_owned(),
                        ));
                    }
                    result.rig = Some(muslin_core::generate_rig(result));
                }
                let rig = result.rig.as_mut().expect("rig ensured");
                let action = args.action.as_str();
                let message = match action {
                    "list" => "listed rig".to_owned(),
                    "add_joint" => {
                        let joint_name = args.name.as_deref().ok_or_else(|| {
                            ToolFailure::Tool("name is required for add_joint".to_owned())
                        })?;
                        let index = add_joint(
                            rig,
                            joint_name,
                            args.parent,
                            [
                                args.x.unwrap_or(0.0),
                                args.y.unwrap_or(0.0),
                                args.z.unwrap_or(0.0),
                            ],
                        )
                        .map_err(|err| ToolFailure::Tool(err.to_string()))?;
                        format!("added joint [{index}] '{joint_name}'")
                    }
                    "remove_joint" => {
                        let joint = args.joint.as_deref().ok_or_else(|| {
                            ToolFailure::Tool("joint is required for remove_joint".to_owned())
                        })?;
                        let index = rig_joint_index(rig, joint)
                            .map_err(|err| ToolFailure::Tool(err.to_string()))?;
                        let joint_name = rig.joints[index].name.clone();
                        remove_joint(rig, index)
                            .map_err(|err| ToolFailure::Tool(err.to_string()))?;
                        format!("removed joint [{index}] '{joint_name}'")
                    }
                    "move_joint" => {
                        let joint = args.joint.as_deref().ok_or_else(|| {
                            ToolFailure::Tool("joint is required for move_joint".to_owned())
                        })?;
                        let x = args.x.ok_or_else(|| {
                            ToolFailure::Tool("x is required for move_joint".to_owned())
                        })?;
                        let y = args.y.ok_or_else(|| {
                            ToolFailure::Tool("y is required for move_joint".to_owned())
                        })?;
                        let z = args.z.unwrap_or(0.0);
                        move_joint(rig, joint, [x, y, z])
                            .map_err(|err| ToolFailure::Tool(err.to_string()))?;
                        format!("moved joint '{joint}' to ({x:.3}, {y:.3}, {z:.3})")
                    }
                    "rename_joint" => {
                        let joint = args.joint.as_deref().ok_or_else(|| {
                            ToolFailure::Tool("joint is required for rename_joint".to_owned())
                        })?;
                        let joint_name = args.name.as_deref().ok_or_else(|| {
                            ToolFailure::Tool("name is required for rename_joint".to_owned())
                        })?;
                        rename_joint(rig, joint, joint_name)
                            .map_err(|err| ToolFailure::Tool(err.to_string()))?;
                        format!("renamed joint '{joint}' to '{joint_name}'")
                    }
                    "set_parent" => {
                        let joint = args.joint.as_deref().ok_or_else(|| {
                            ToolFailure::Tool("joint is required for set_parent".to_owned())
                        })?;
                        let parent = if args.root.unwrap_or(false) {
                            None
                        } else {
                            Some(args.parent.ok_or_else(|| {
                                ToolFailure::Tool(
                                    "parent or root is required for set_parent".to_owned(),
                                )
                            })?)
                        };
                        set_joint_parent(rig, joint, parent)
                            .map_err(|err| ToolFailure::Tool(err.to_string()))?;
                        format!("set parent of joint '{joint}' to {parent:?}")
                    }
                    "add_ik" => {
                        let id = args.id.as_deref().ok_or_else(|| {
                            ToolFailure::Tool("id is required for add_ik".to_owned())
                        })?;
                        let joint = args.joint.as_deref().ok_or_else(|| {
                            ToolFailure::Tool("joint is required for add_ik".to_owned())
                        })?;
                        let handle = add_ik_handle(
                            rig,
                            id,
                            joint,
                            [
                                args.x.unwrap_or(0.0),
                                args.y.unwrap_or(0.0),
                                args.z.unwrap_or(0.0),
                            ],
                            args.chain_root,
                        )
                        .map_err(|err| ToolFailure::Tool(err.to_string()))?;
                        format!(
                            "added IK handle '{}' on joint {} chain root {}",
                            handle.id, handle.joint, handle.chain_root
                        )
                    }
                    "solve_ik" => {
                        let id = args.id.as_deref().ok_or_else(|| {
                            ToolFailure::Tool("id is required for solve_ik".to_owned())
                        })?;
                        let clip = apply_ik_handle(rig, id, args.clip.as_deref())
                            .map_err(|err| ToolFailure::Tool(err.to_string()))?;
                        format!("solved IK handle '{id}' into clip '{clip}'")
                    }
                    other => {
                        return Err(ToolFailure::Tool(format!(
                            "unknown edit_rig action '{other}'"
                        )))
                    }
                };
                let (joints, ik_handles, clips) = {
                    let rig = result.rig.as_ref().expect("rig ensured");
                    (
                        rig.joints.len(),
                        rig.ik_handles.len(),
                        rig.clips
                            .iter()
                            .map(|clip| clip.name.clone())
                            .collect::<Vec<_>>(),
                    )
                };
                result
                    .validate()
                    .map_err(|err| ToolFailure::Tool(err.to_string()))?;
                let rig = result.rig.as_ref().expect("rig ensured");
                Ok(json!({
                    "action": action,
                    "message": message,
                    "joints": joints,
                    "ik_handles": ik_handles,
                    "clips": clips,
                    "rig": rig,
                }))
            }
            "retarget_rig" => {
                let args: RetargetRigArgs = parse_tool_args(name, arguments)?;
                require_non_empty(name, "clip", &args.clip)?;
                let source_text = if let Some(path) = &args.source_path {
                    std::fs::read_to_string(path).map_err(|err| {
                        ToolFailure::Tool(format!("cannot read source rig {path}: {err}"))
                    })?
                } else if let Some(value) = &args.source_rig {
                    value.to_string()
                } else {
                    return Err(ToolFailure::Tool(
                        "source_path or source_rig is required for retarget_rig".to_owned(),
                    ));
                };
                let source_rig: muslin_core::RigData =
                    if let Ok(result) = serde_json::from_str::<SimulationResult>(&source_text) {
                        result.rig.ok_or_else(|| {
                            ToolFailure::Tool("source result has no embedded rig".to_owned())
                        })?
                    } else {
                        serde_json::from_str(&source_text).map_err(|err| {
                            ToolFailure::Tool(format!("cannot parse source rig: {err}"))
                        })?
                    };
                let result = self
                    .last_result
                    .as_mut()
                    .ok_or_else(|| ToolFailure::Tool(NO_SIMULATION_MESSAGE.to_owned()))?;
                if result.rig.is_none() {
                    if result.frames.len() < 2 {
                        return Err(ToolFailure::Tool(
                            "result has no rig and fewer than two captured frames; run_simulation with frames first"
                                .to_owned(),
                        ));
                    }
                    result.rig = Some(muslin_core::generate_rig(result));
                }
                let (clip_name, tracks, keys, clips) = {
                    let rig = result.rig.as_mut().expect("rig ensured");
                    let clip = retarget_clip(&source_rig, &args.clip, rig, args.name.as_deref())
                        .map_err(|err| ToolFailure::Tool(err.to_string()))?;
                    (
                        clip.name.clone(),
                        clip.tracks.len(),
                        clip.times_s.len(),
                        rig.clips
                            .iter()
                            .map(|clip| clip.name.clone())
                            .collect::<Vec<_>>(),
                    )
                };
                result
                    .validate()
                    .map_err(|err| ToolFailure::Tool(err.to_string()))?;
                Ok(json!({
                    "clip": clip_name,
                    "tracks": tracks,
                    "keys": keys,
                    "clips": clips,
                }))
            }
            "export_rig" => {
                let args: ExportRigArgs = parse_tool_args(name, arguments)?;
                let result = self
                    .last_result
                    .as_ref()
                    .ok_or_else(|| ToolFailure::Tool(NO_SIMULATION_MESSAGE.to_owned()))?;
                let mut result = result.clone();
                if result.rig.is_none() {
                    if result.frames.len() < 2 {
                        return Err(ToolFailure::Tool(
                            "result has no rig and fewer than two captured frames; run_simulation with frames first"
                                .to_owned(),
                        ));
                    }
                    result.rig = Some(muslin_core::generate_rig(&result));
                }
                result
                    .validate()
                    .map_err(|err| ToolFailure::Tool(err.to_string()))?;
                let rig = result.rig.as_ref().expect("rig ensured");
                let options = GltfOptions::default();
                let mut written = Vec::new();
                if let Some(path) = &args.json_path {
                    let text = serde_json::to_string_pretty(rig)
                        .map_err(|err| ToolFailure::Tool(err.to_string()))?;
                    let bytes = write_text_file(Path::new(path), &text)
                        .map_err(|err| ToolFailure::Tool(err.to_string()))?;
                    written.push(json!({ "kind": "rig_json", "path": path, "bytes": bytes }));
                }
                if let Some(path) = &args.gltf_path {
                    let bytes = write_gltf(&result, Path::new(path), &options)
                        .map_err(|err| ToolFailure::Tool(err.to_string()))?;
                    written.push(json!({ "kind": "gltf", "path": path, "bytes": bytes }));
                }
                if let Some(path) = &args.glb_path {
                    let bytes = write_glb(&result, Path::new(path), &options)
                        .map_err(|err| ToolFailure::Tool(err.to_string()))?;
                    written.push(json!({ "kind": "glb", "path": path, "bytes": bytes }));
                }
                Ok(json!({
                    "joints": rig.joints.len(),
                    "clips": rig.clips.iter().map(|clip| clip.name.clone()).collect::<Vec<_>>(),
                    "ik_handles": rig.ik_handles.len(),
                    "written": written,
                }))
            }
            "list_blocks" => {
                let args: ListBlocksArgs = parse_tool_args(name, arguments)?;
                let kind = match args.kind.as_deref() {
                    Some(value) => Some(
                        value
                            .parse::<BlockKind>()
                            .map_err(|err| ToolFailure::Tool(err.to_string()))?,
                    ),
                    None => None,
                };
                let size = match args.size.as_deref() {
                    Some(value) => Some(
                        value
                            .parse::<BlockSize>()
                            .map_err(|err| ToolFailure::Tool(err.to_string()))?,
                    ),
                    None => None,
                };
                let blocks = list_blocks(kind, size);
                Ok(json!({ "count": blocks.len(), "blocks": blocks }))
            }
            "insert_block" => {
                let args: InsertBlockArgs = parse_tool_args(name, arguments)?;
                require_non_empty(name, "kind", &args.kind)?;
                require_non_empty(name, "size", &args.size)?;
                let kind = args
                    .kind
                    .parse::<BlockKind>()
                    .map_err(|err| ToolFailure::Tool(err.to_string()))?;
                let size = args
                    .size
                    .parse::<BlockSize>()
                    .map_err(|err| ToolFailure::Tool(err.to_string()))?;
                let pattern = self
                    .pattern
                    .as_mut()
                    .ok_or_else(|| ToolFailure::Tool(NO_PATTERN_MESSAGE.to_owned()))?;
                let pieces = insert_block(
                    pattern,
                    kind,
                    size,
                    args.x_mm.unwrap_or(0.0),
                    args.y_mm.unwrap_or(0.0),
                    args.prefix.as_deref(),
                )
                .map_err(|err| ToolFailure::Tool(err.to_string()))?;
                let summary = pattern
                    .summary()
                    .map_err(|err| ToolFailure::Tool(err.to_string()))?;
                self.mark_simulation_stale();
                Ok(
                    json!({ "inserted": pieces, "block": get_block(kind, size), "pattern": summary, "stale": self.simulation_stale }),
                )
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
                    ease: None,
                    stage: args.stage.unwrap_or(0),
                    start_step: args.start_step,
                    release_step: args.release_step,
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
            "remove_sewing" => {
                let args: RemoveSewingArgs = parse_tool_args(name, arguments)?;
                require_non_empty(name, "id", &args.id)?;
                let pattern = self
                    .pattern
                    .as_mut()
                    .ok_or_else(|| ToolFailure::Tool(NO_PATTERN_MESSAGE.to_owned()))?;
                remove_sewing(pattern, &args.id)
                    .map_err(|err| ToolFailure::Tool(err.to_string()))?;
                let summary = pattern
                    .summary()
                    .map_err(|err| ToolFailure::Tool(err.to_string()))?;
                self.mark_simulation_stale();
                Ok(json!({ "removed": args.id, "pattern": summary }))
            }
            "set_sewing_stage" => {
                let args: SetSewingStageArgs = parse_tool_args(name, arguments)?;
                require_non_empty(name, "id", &args.id)?;
                let pattern = self
                    .pattern
                    .as_mut()
                    .ok_or_else(|| ToolFailure::Tool(NO_PATTERN_MESSAGE.to_owned()))?;
                set_sewing_stage(pattern, &args.id, args.stage)
                    .map_err(|err| ToolFailure::Tool(err.to_string()))?;
                let summary = pattern
                    .summary()
                    .map_err(|err| ToolFailure::Tool(err.to_string()))?;
                self.mark_simulation_stale();
                Ok(json!({
                    "sewing_id": args.id,
                    "stage": args.stage,
                    "pattern": summary
                }))
            }
            "set_sewing_timing" => {
                let args: SetSewingTimingArgs = parse_tool_args(name, arguments)?;
                require_non_empty(name, "id", &args.id)?;
                if args.clear != Some(true)
                    && args.start_step.is_none()
                    && args.release_step.is_none()
                {
                    return Err(ToolFailure::Tool(
                        "set_sewing_timing needs start_step, release_step, or clear=true"
                            .to_owned(),
                    ));
                }
                let pattern = self
                    .pattern
                    .as_mut()
                    .ok_or_else(|| ToolFailure::Tool(NO_PATTERN_MESSAGE.to_owned()))?;
                if args.clear == Some(true) {
                    set_sewing_timing(pattern, &args.id, None, None)
                        .map_err(|err| ToolFailure::Tool(err.to_string()))?;
                } else {
                    let relation = pattern
                        .sewing
                        .iter()
                        .find(|relation| relation.id == args.id)
                        .ok_or_else(|| {
                            ToolFailure::Tool(format!("sewing relation '{}' not found", args.id))
                        })?;
                    let start = if args.start_step.is_some() {
                        args.start_step
                    } else {
                        relation.start_step
                    };
                    let release = if args.release_step.is_some() {
                        args.release_step
                    } else {
                        relation.release_step
                    };
                    set_sewing_timing(pattern, &args.id, start, release)
                        .map_err(|err| ToolFailure::Tool(err.to_string()))?;
                }
                let relation = pattern
                    .sewing
                    .iter()
                    .find(|relation| relation.id == args.id)
                    .cloned();
                let summary = pattern
                    .summary()
                    .map_err(|err| ToolFailure::Tool(err.to_string()))?;
                self.mark_simulation_stale();
                Ok(json!({
                    "sewing": relation,
                    "pattern": summary
                }))
            }
            "validate_pattern" => {
                let _: NoArgs = parse_tool_args(name, arguments)?;
                let pattern = self.require_pattern()?;
                let issues = muslin_core::validation_issues(pattern);
                Ok(json!({
                    "valid": issues.is_empty(),
                    "issue_count": issues.len(),
                    "issues": issues
                }))
            }
            "pattern_library" => {
                let args: PatternLibraryArgs = parse_tool_args(name, arguments)?;
                require_non_empty(name, "action", &args.action)?;
                let default_dir = muslin_core::default_library_dir();
                let dir = args
                    .dir
                    .as_deref()
                    .map(Path::new)
                    .unwrap_or(default_dir.as_path());
                match args.action.as_str() {
                    "list" => {
                        let entries = muslin_core::list_library(dir)
                            .map_err(|err| ToolFailure::Tool(err.to_string()))?;
                        Ok(json!({
                            "action": "list",
                            "dir": dir.display().to_string(),
                            "entries": entries
                        }))
                    }
                    "save" => {
                        let pattern = match args.path.as_deref() {
                            Some(path) => Pattern::load(Path::new(path))
                                .map_err(|err| ToolFailure::Tool(err.to_string()))?,
                            None => self.require_pattern()?.clone(),
                        };
                        let entry = muslin_core::save_to_library(
                            &pattern,
                            dir,
                            args.name.as_deref(),
                            args.force.unwrap_or(false),
                        )
                        .map_err(|err| ToolFailure::Tool(err.to_string()))?;
                        Ok(json!({ "action": "save", "entry": entry }))
                    }
                    "open" => {
                        let name = args
                            .name
                            .as_deref()
                            .filter(|value| !value.trim().is_empty())
                            .ok_or_else(|| {
                                ToolFailure::Tool(
                                    "action 'open' requires 'name'".to_owned(),
                                )
                            })?;
                        let pattern = muslin_core::load_from_library(dir, name)
                            .map_err(|err| ToolFailure::Tool(err.to_string()))?;
                        let summary = pattern
                            .summary()
                            .map_err(|err| ToolFailure::Tool(err.to_string()))?;
                        self.pattern = Some(pattern);
                        self.draft = None;
                        self.clear_simulation();
                        Ok(json!({ "action": "open", "pattern": summary }))
                    }
                    "remove" => {
                        let name = args
                            .name
                            .as_deref()
                            .filter(|value| !value.trim().is_empty())
                            .ok_or_else(|| {
                                ToolFailure::Tool(
                                    "action 'remove' requires 'name'".to_owned(),
                                )
                            })?;
                        let path = muslin_core::remove_from_library(dir, name)
                            .map_err(|err| ToolFailure::Tool(err.to_string()))?;
                        Ok(json!({
                            "action": "remove",
                            "path": path.display().to_string()
                        }))
                    }
                    other => Err(ToolFailure::Tool(format!(
                        "unknown pattern_library action '{other}' (expected list, save, open, or remove)"
                    ))),
                }
            }
            "design_from_prompt" => {
                let args: DesignPromptArgs = parse_tool_args(name, arguments)?;
                require_non_empty(name, "prompt", &args.prompt)?;
                let mut draft = DesignDraft::from_prompt(&args.prompt)
                    .map_err(|err| ToolFailure::Tool(err.to_string()))?;
                if let Some(new_name) = args.name {
                    require_non_empty(name, "name", &new_name)?;
                    draft.pattern.name = new_name;
                    draft
                        .pattern
                        .validate()
                        .map_err(|err| ToolFailure::Tool(err.to_string()))?;
                }
                let response = draft_json(&draft)?;
                self.draft = Some(draft);
                Ok(response)
            }
            "design_from_spec" => {
                let args: DesignSpecArgs = parse_tool_args(name, arguments)?;
                let mut draft = DesignDraft::from_spec(args.spec)
                    .map_err(|err| ToolFailure::Tool(err.to_string()))?;
                if let Some(new_name) = args.name {
                    require_non_empty(name, "name", &new_name)?;
                    draft.pattern.name = new_name;
                    draft
                        .pattern
                        .validate()
                        .map_err(|err| ToolFailure::Tool(err.to_string()))?;
                }
                let response = draft_json(&draft)?;
                self.draft = Some(draft);
                Ok(response)
            }
            "design_from_sketch" => {
                let args: DesignSketchArgs = parse_tool_args(name, arguments)?;
                require_non_empty(name, "path", &args.path)?;
                let options = SketchOptions {
                    target_mm: args
                        .target_mm
                        .unwrap_or(muslin_core::sketch::DEFAULT_TARGET_MM),
                    propose_back: args.propose_back.unwrap_or(true),
                    ..SketchOptions::default()
                };
                let (mut draft, trace) = sketch_to_draft(Path::new(&args.path), &options)
                    .map_err(|err| ToolFailure::Tool(err.to_string()))?;
                if let Some(new_name) = args.name {
                    require_non_empty(name, "name", &new_name)?;
                    draft.pattern.name = new_name;
                    draft
                        .pattern
                        .validate()
                        .map_err(|err| ToolFailure::Tool(err.to_string()))?;
                }
                let mut response = draft_json(&draft)?;
                if let Some(object) = response.as_object_mut() {
                    object.insert("trace".to_owned(), json!(trace));
                }
                self.draft = Some(draft);
                Ok(response)
            }
            "review_design" => {
                let _: NoArgs = parse_tool_args(name, arguments)?;
                let draft = self
                    .draft
                    .as_ref()
                    .ok_or_else(|| ToolFailure::Tool(NO_DRAFT_MESSAGE.to_owned()))?;
                draft_json(draft)
            }
            "accept_design" => {
                let args: AcceptDesignArgs = parse_tool_args(name, arguments)?;
                let mut draft = self
                    .draft
                    .clone()
                    .ok_or_else(|| ToolFailure::Tool(NO_DRAFT_MESSAGE.to_owned()))?;
                if let Some(new_name) = args.name {
                    require_non_empty(name, "name", &new_name)?;
                    draft.pattern.name = new_name;
                    draft
                        .pattern
                        .validate()
                        .map_err(|err| ToolFailure::Tool(err.to_string()))?;
                }
                let summary = draft
                    .pattern
                    .summary()
                    .map_err(|err| ToolFailure::Tool(err.to_string()))?;
                self.pattern = Some(draft.pattern.clone());
                self.draft = Some(draft);
                self.clear_simulation();
                Ok(json!({
                    "accepted": true,
                    "pattern": summary,
                    "stale": false
                }))
            }
            "propose_sewing" => {
                let args: ProposeSewingArgs = parse_tool_args(name, arguments)?;
                let apply = args.apply.unwrap_or(false);
                let tolerance = args
                    .tolerance_percent
                    .unwrap_or(muslin_core::sewing::DEFAULT_TOLERANCE_PERCENT);
                let (plan, added, summary) = {
                    let pattern = self
                        .pattern
                        .as_mut()
                        .ok_or_else(|| ToolFailure::Tool(NO_PATTERN_MESSAGE.to_owned()))?;
                    let plan = propose_sewing_with_tolerance(pattern, tolerance);
                    let added = if apply {
                        apply_sewing_plan(pattern, &plan)
                            .map_err(|err| ToolFailure::Tool(err.to_string()))?
                    } else {
                        0
                    };
                    let summary = pattern
                        .summary()
                        .map_err(|err| ToolFailure::Tool(err.to_string()))?;
                    (plan, added, summary)
                };
                if apply && added > 0 {
                    self.mark_simulation_stale();
                }
                Ok(json!({
                    "plan": plan,
                    "applied": apply,
                    "added": added,
                    "pattern": summary,
                    "stale": self.simulation_stale
                }))
            }
            "simulate_design" => {
                let args: DesignFlowArgs = parse_tool_args(name, arguments)?;
                let pattern = self
                    .pattern
                    .clone()
                    .ok_or_else(|| ToolFailure::Tool(NO_PATTERN_MESSAGE.to_owned()))?;
                let mut options = DesignFlowOptions {
                    max_iterations: args.max_iterations.unwrap_or(2),
                    ..DesignFlowOptions::default()
                };
                if let Some(value) = args.steps {
                    options.sim.steps = value;
                }
                if let Some(value) = args.spacing_mm {
                    options.sim.spacing_mm = value;
                }
                if let Some(value) = args.substeps {
                    options.sim.substeps = value;
                }
                if let Some(value) = args.iterations {
                    options.sim.iterations = value;
                }
                if let Some(value) = args.frame_stride {
                    options.frame_stride = value;
                }
                if let Some(value) = &args.body_size {
                    options.sim.body_size = value
                        .parse::<BodySize>()
                        .map_err(|err| ToolFailure::Tool(err.to_string()))?;
                }
                if let Some(value) = &args.body_pose {
                    options.sim.body_pose = value
                        .parse::<BodyPose>()
                        .map_err(|err| ToolFailure::Tool(err.to_string()))?;
                }
                let fabric_override = match &args.fabric {
                    Some(value) => Some(
                        value
                            .parse::<FabricKind>()
                            .map_err(|err| ToolFailure::Tool(err.to_string()))?,
                    ),
                    None => None,
                };
                let mut draft = match self.draft.clone() {
                    Some(mut draft) => {
                        if draft.pattern != pattern {
                            // The agent edited the accepted pattern: iterate on the edited
                            // geometry instead of rebuilding the original prompt spec.
                            draft.pattern = pattern;
                            draft
                                .pattern
                                .validate()
                                .map_err(|err| ToolFailure::Tool(err.to_string()))?;
                            draft.spec = None;
                            draft.source = DesignSource::Spec;
                            draft.sewing_plan = propose_sewing(&draft.pattern);
                        }
                        draft
                    }
                    None => draft_from_pattern(&pattern)?,
                };
                if let Some(fabric) = fabric_override {
                    if let Some(spec) = draft.spec.as_mut() {
                        spec.fabric = fabric;
                    } else {
                        options.sim.apply_fabric(fabric);
                    }
                }
                let flow = run_pipeline(draft, &options)
                    .map_err(|err| ToolFailure::Tool(err.to_string()))?;
                let summary = flow
                    .pattern
                    .summary()
                    .map_err(|err| ToolFailure::Tool(err.to_string()))?;
                let response = json!({
                    "pattern": summary,
                    "fit_report": flow.fit_report,
                    "summary": flow.result.summary,
                    "sewing": flow.result.sewing,
                    "frames_captured": flow.result.frames.len(),
                    "stale": false
                });
                self.pattern = Some(flow.pattern.clone());
                self.draft = Some(flow.draft.clone());
                self.last_result = Some(flow.result);
                self.simulation_stale = false;
                self.clear_derived();
                Ok(response)
            }
            "auto_fit_pattern" => {
                let args: AutoFitArgs = parse_tool_args(name, arguments)?;
                let pattern = self
                    .pattern
                    .clone()
                    .ok_or_else(|| ToolFailure::Tool(NO_PATTERN_MESSAGE.to_owned()))?;
                let mut options = AutoFitOptions {
                    max_iterations: args.max_iterations.unwrap_or(2),
                    ..AutoFitOptions::default()
                };
                if let Some(value) = args.steps {
                    options.sim.steps = value;
                }
                if let Some(value) = args.spacing_mm {
                    options.sim.spacing_mm = value;
                }
                if let Some(value) = args.substeps {
                    options.sim.substeps = value;
                }
                if let Some(value) = args.iterations {
                    options.sim.iterations = value;
                }
                if let Some(value) = &args.fabric {
                    options.sim.apply_fabric(
                        value
                            .parse::<FabricKind>()
                            .map_err(|err| ToolFailure::Tool(err.to_string()))?,
                    );
                }
                if let Some(value) = &args.body_size {
                    options.sim.body_size = value
                        .parse::<BodySize>()
                        .map_err(|err| ToolFailure::Tool(err.to_string()))?;
                }
                if let Some(value) = &args.body_pose {
                    options.sim.body_pose = value
                        .parse::<BodyPose>()
                        .map_err(|err| ToolFailure::Tool(err.to_string()))?;
                }
                let outcome = auto_fit_pattern(&pattern, &options)
                    .map_err(|err| ToolFailure::Tool(err.to_string()))?;
                let summary = outcome
                    .pattern
                    .summary()
                    .map_err(|err| ToolFailure::Tool(err.to_string()))?;
                let response = json!({
                    "pattern": summary,
                    "fit_report": outcome.fit_report,
                    "summary": outcome.result.summary,
                    "sewing": outcome.result.sewing,
                    "stale": false
                });
                self.pattern = Some(outcome.pattern);
                self.last_result = Some(outcome.result);
                self.simulation_stale = false;
                self.clear_derived();
                Ok(response)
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
                if let Some(value) = args.avatar {
                    config.avatar = value;
                }
                if let Some(path) = args.avatar_obj.or(args.avatar_gltf) {
                    let avatar = muslin_core::load_avatar_file_with_clip(
                        std::path::Path::new(&path),
                        1.78,
                        args.avatar_animation.as_deref(),
                    )
                    .map_err(|err| ToolFailure::Tool(format!("loading avatar {path}: {err}")))?;
                    config.imported_avatar = Some(avatar);
                    config.avatar = true;
                }
                if let Some(value) = &args.fabric {
                    config.apply_fabric(
                        value
                            .parse::<FabricKind>()
                            .map_err(|err| ToolFailure::Tool(err.to_string()))?,
                    );
                }
                if let Some(value) = args.thickness_mm {
                    config.thickness_mm = value;
                }
                if let Some(value) = args.shear_stiffness {
                    config.shear_stiffness = value;
                }
                if let Some(value) = args.self_collision {
                    config.self_collision = value;
                }
                if let Some(value) = args.self_collision_margin_mm {
                    config.self_collision_margin_mm = value;
                }
                if let Some(value) = args.layer_gap_mm {
                    config.layer_gap_mm = value;
                }
                if let Some(value) = args.wind_speed_m_s {
                    config.wind_speed_m_s = value;
                }
                if let Some(value) = args.wind_direction {
                    if value.len() != 3 {
                        return Err(ToolFailure::Tool(
                            "Invalid arguments for tool 'run_simulation': 'wind_direction' must have three components [x, y, z]".to_owned(),
                        ));
                    }
                    config.wind_direction = Vec3::new(value[0], value[1], value[2]);
                }
                if let Some(value) = args.wind_gust_m_s {
                    config.wind_gust_m_s = value;
                }
                if let Some(value) = args.wind_gust_hz {
                    config.wind_gust_hz = value;
                }
                if let Some(value) = args.pressure_pa {
                    config.pressure_pa = value;
                }
                if let Some(value) = args.pressure_pieces {
                    config.pressure_pieces = value;
                }
                if let Some(value) = &args.body_size {
                    config.body_size = value
                        .parse::<BodySize>()
                        .map_err(|err| ToolFailure::Tool(err.to_string()))?;
                }
                if let Some(value) = &args.body_pose {
                    config.body_pose = value
                        .parse::<BodyPose>()
                        .map_err(|err| ToolFailure::Tool(err.to_string()))?;
                }
                if let Some(value) = args.avatar_measurements {
                    config.avatar_measurements = Some(value);
                }
                if let Some(value) = args.pose_blend {
                    config.pose_blend = Some(value);
                }
                if let Some(value) = args.piece_fabrics {
                    config.piece_fabrics = value;
                }
                if let Some(value) = args.pressure_mode {
                    config.pressure_mode = value;
                }
                if let Some(value) = args.solver {
                    config.solver = value;
                }
                if let Some(value) = args.sewing_ramp_steps {
                    config.sewing_ramp_steps = Some(value);
                }
                if let Some(value) = args.rig_animation {
                    config.rig_animation = value;
                }
                if let Some(value) = args.layer_settings {
                    config.layer_settings = value;
                }
                if let Some(value) = args.body_motion {
                    config.body_motion = value;
                }
                if let Some(value) = args.body_motion_cycles {
                    config.body_motion_cycles = value;
                }
                config
                    .validate()
                    .map_err(|err| ToolFailure::Tool(err.to_string()))?;
                let pattern = self.require_pattern()?;
                let frame_stride = args.frame_stride.unwrap_or(0);
                let result = if frame_stride > 0 {
                    simulate_with_frames(pattern, &config, frame_stride, |_| {})
                } else {
                    simulate(pattern, &config)
                }
                .map_err(|err| ToolFailure::Tool(err.to_string()))?;
                let response = json!({
                    "pattern_name": result.pattern_name,
                    "summary": result.summary,
                    "avatar_measurements": result.config.avatar_measurements,
                    "pose_blend": result.config.pose_blend,
                    "piece_fabrics": result.config.piece_fabrics,
                    "sewing": result.sewing,
                    "rig": result.rig.as_ref().map(|rig| json!({
                        "joints": rig.joints.len(),
                        "skinned_vertices": rig.vertex_joints.len(),
                        "clips": rig.clips.iter().map(|clip| clip.name.clone()).collect::<Vec<_>>(),
                        "source_frames": rig.source_frame_count,
                    })),
                    "frames_captured": result.frames.len(),
                    "body_frames": result
                        .frames
                        .iter()
                        .filter(|frame| frame.body_positions_m.is_some())
                        .count(),
                    "avatar_mesh": result.avatar_mesh.as_ref().map(|mesh| {
                        json!({
                            "name": mesh.name,
                            "source_format": mesh.source_format,
                            "vertices": mesh.vertices_m.len(),
                            "triangles": mesh.triangles.len(),
                        })
                    }),
                    "stale": false
                });
                self.last_result = Some(result);
                self.simulation_stale = false;
                self.clear_derived();
                Ok(response)
            }
            "run_regression" => {
                let args: RunRegressionArgs = parse_tool_args(name, arguments)?;
                let dir = args.dir.as_deref().unwrap_or("examples/regression");
                let report = run_regression_dir(Path::new(dir), args.runs.unwrap_or(2))
                    .map_err(|err| ToolFailure::Tool(err.to_string()))?;
                Ok(json!({
                    "report": report,
                    "all_deterministic": report.all_deterministic,
                    "all_stable": report.all_stable,
                }))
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
            "export_mesh" => {
                let args: ExportMeshArgs = parse_tool_args(name, arguments)?;
                require_non_empty(name, "path", &args.path)?;
                let format = args.format.to_ascii_lowercase();
                let result = self.require_result()?;
                let path = Path::new(&args.path);
                let uv_method = match args.uv_mode.as_deref() {
                    Some(value) => {
                        UvMethod::parse(value).map_err(|err| ToolFailure::Tool(err.to_string()))?
                    }
                    None => UvMethod::SeamAware,
                };
                let remesh = match args.remesh.as_deref() {
                    Some(value) => RemeshMode::parse(value)
                        .map_err(|err| ToolFailure::Tool(err.to_string()))?,
                    None => RemeshMode::None,
                };
                let process = MeshProcessOptions {
                    decimate_triangles: args.decimate,
                    remesh,
                    target_edge_mm: args.remesh_edge_mm,
                };
                process
                    .validate()
                    .map_err(|err| ToolFailure::Tool(err.to_string()))?;
                let mesh_state = parse_mesh_state(args.mesh_state.as_deref())?;
                let obj_options = ObjOptions {
                    uv_method,
                    process: process.clone(),
                    uv_edit: None,
                    mesh_state,
                };
                let options = GltfOptions {
                    include_uvs: args.include_uvs.unwrap_or(true),
                    include_animation: args.include_animation.unwrap_or(true),
                    include_colors: args.include_colors.unwrap_or(true),
                    include_materials: args.include_materials.unwrap_or(true),
                    uv_method,
                    process,
                    uv_edit: None,
                    mesh_state,
                };
                let diagnostics = muslin_core::export_diagnostics(result, &obj_options)
                    .map_err(|err| ToolFailure::Tool(err.to_string()))?;
                let (bytes, mut detail) = match format.as_str() {
                    "obj" => (
                        write_obj_with_options(result, path, &obj_options)
                            .map_err(|err| ToolFailure::Tool(err.to_string()))?,
                        json!({"vertices": result.positions_m.len(), "triangles": result.triangles.len(), "uv_method": uv_method.to_string()}),
                    ),
                    "retopo" | "obj_retopo" => {
                        let retopo_options = RetopoOptions {
                            uv_method,
                            target_quads: args.retopo_quads,
                        };
                        let mesh = muslin_core::retopologize_with_options(result, &retopo_options)
                            .map_err(|err| ToolFailure::Tool(err.to_string()))?;
                        let bytes = write_retopo_obj_with_options(result, path, &retopo_options)
                            .map_err(|err| ToolFailure::Tool(err.to_string()))?;
                        (
                            bytes,
                            json!({
                                "vertices": mesh.positions_m.len(),
                                "quads": mesh.quads.len(),
                                "triangles": mesh.triangles.len(),
                                "quad_only": mesh.quad_only,
                                "quad_coverage": mesh.quad_coverage(),
                                "source_triangles": mesh.source_triangle_count,
                                "target_quads": args.retopo_quads,
                                "uv_method": uv_method.to_string()
                            }),
                        )
                    }
                    "fbx" => (
                        write_fbx_with_options(result, path, &obj_options)
                            .map_err(|err| ToolFailure::Tool(err.to_string()))?,
                        json!({"vertices": result.positions_m.len(), "triangles": result.triangles.len(), "uv_method": uv_method.to_string()}),
                    ),
                    "gltf" => (
                        write_gltf(result, path, &options)
                            .map_err(|err| ToolFailure::Tool(err.to_string()))?,
                        json!({"vertices": result.positions_m.len(), "triangles": result.triangles.len(), "frames": if options.include_animation && options.process.is_identity() { result.frames.len() } else { 0 }, "uv_method": uv_method.to_string()}),
                    ),
                    "glb" => (
                        write_glb(result, path, &options)
                            .map_err(|err| ToolFailure::Tool(err.to_string()))?,
                        json!({"vertices": result.positions_m.len(), "triangles": result.triangles.len(), "frames": if options.include_animation && options.process.is_identity() { result.frames.len() } else { 0 }, "uv_method": uv_method.to_string()}),
                    ),
                    "obj_frames" | "frames" => {
                        let files = write_obj_frames(
                            result,
                            path,
                            args.frame_prefix.as_deref().unwrap_or("cloth"),
                        )
                        .map_err(|err| ToolFailure::Tool(err.to_string()))?;
                        let total: usize = files.iter().map(|(_, bytes)| *bytes).sum();
                        return Ok(json!({
                            "path": args.path,
                            "format": "obj_frames",
                            "files": files.len(),
                            "bytes": total,
                            "stale": self.simulation_stale
                        }));
                    }
                    "animation_cache" | "cache" => {
                        let bytes = write_animation_cache(result, path)
                            .map_err(|err| ToolFailure::Tool(err.to_string()))?;
                        let detail = json!({"frames": result.frames.len(), "particle_count": result.positions_m.len()});
                        (bytes, detail)
                    }
                    other => {
                        return Err(ToolFailure::Tool(format!(
                            "Invalid arguments for tool 'export_mesh': unknown format '{other}' (expected obj, retopo, fbx, gltf, glb, obj_frames, or animation_cache)"
                        )))
                    }
                };
                if let Some(obj) = detail.as_object_mut() {
                    obj.insert("uv_shelf".to_owned(), json!(diagnostics.uv_shelf));
                    obj.insert("uv".to_owned(), json!(diagnostics.uv));
                    obj.insert("mesh".to_owned(), json!(diagnostics.mesh));
                    obj.insert("mesh_state".to_owned(), json!(mesh_state.as_str()));
                }
                Ok(json!({
                    "path": args.path,
                    "format": format,
                    "bytes": bytes,
                    "detail": detail,
                    "stale": self.simulation_stale
                }))
            }
            "import_mesh" => {
                let args: ImportMeshArgs = parse_tool_args(name, arguments)?;
                require_non_empty(name, "path", &args.path)?;
                let document = import_mesh_file(Path::new(&args.path))
                    .map_err(|err| ToolFailure::Tool(err.to_string()))?;
                let summary = mesh_document_summary(&document);
                let mut response = json!({
                    "path": args.path,
                    "document": summary,
                });
                if let Some(output) = &args.output {
                    let out_path = Path::new(output);
                    let format = match args.format.clone() {
                        Some(value) => value.to_ascii_lowercase(),
                        None => out_path
                            .extension()
                            .and_then(|ext| ext.to_str())
                            .unwrap_or("json")
                            .to_ascii_lowercase(),
                    };
                    let normalised = match format.as_str() {
                        "json" | "mesh-json" | "mesh_json" => "json",
                        "obj" => "obj",
                        "fbx" | "fbx_ascii" => "fbx",
                        other => {
                            return Err(ToolFailure::Tool(format!(
                                "Invalid arguments for tool 'import_mesh': unknown output format '{other}' (expected json, obj, or fbx)"
                            )))
                        }
                    };
                    let written_bytes = match normalised {
                        "json" => write_mesh_document_json(&document, out_path)
                            .map_err(|err| ToolFailure::Tool(err.to_string()))?,
                        "obj" => {
                            let text = export_obj_document(&document)
                                .map_err(|err| ToolFailure::Tool(err.to_string()))?;
                            write_text_file(out_path, &text)
                                .map_err(|err| ToolFailure::Tool(err.to_string()))?
                        }
                        "fbx" => {
                            let text = export_fbx_string(&document, VERSION)
                                .map_err(|err| ToolFailure::Tool(err.to_string()))?;
                            write_text_file(out_path, &text)
                                .map_err(|err| ToolFailure::Tool(err.to_string()))?
                        }
                        _ => unreachable!(),
                    };
                    response["output"] = json!(output);
                    response["output_format"] = json!(normalised);
                    response["bytes"] = json!(written_bytes);
                }
                Ok(response)
            }
            "render_viewport" => {
                let args: RenderViewportArgs = parse_tool_args(name, arguments)?;
                require_non_empty(name, "path", &args.path)?;
                let result = self.require_result()?;
                let mut camera = muslin_render::Camera {
                    yaw_deg: args.yaw_deg.unwrap_or(24.0),
                    pitch_deg: args.pitch_deg.unwrap_or(7.0),
                    distance_m: args.distance_m.unwrap_or(3.55),
                    target_m: [0.0, args.target_y_m.unwrap_or(0.96), 0.0],
                    fov_deg: args.fov_deg.unwrap_or(30.0),
                    orthographic: args.orthographic.unwrap_or(false),
                };
                if let Some(preset) = &args.camera_preset {
                    camera = camera_with_preset(camera, preset)?;
                }
                let mut settings = muslin_render::RenderSettings {
                    width: args.width.unwrap_or(1400),
                    height: args.height.unwrap_or(1400),
                    camera,
                    show_avatar: args.show_avatar.unwrap_or(true),
                    show_floor: args.show_floor.unwrap_or(true),
                    lighting: match &args.lighting {
                        Some(value) => value.parse().map_err(ToolFailure::Tool)?,
                        None => muslin_render::LightingPreset::StudioSoftbox,
                    },
                    background: match &args.background {
                        Some(value) => value.parse().map_err(ToolFailure::Tool)?,
                        None => muslin_render::BackgroundStyle::Studio,
                    },
                    floor_style: match &args.floor_style {
                        Some(value) => value.parse().map_err(ToolFailure::Tool)?,
                        None => muslin_render::FloorStyle::Grid,
                    },
                    fabric: match &args.fabric {
                        Some(value) => {
                            Some(value.parse().map_err(|err: muslin_core::MuslinError| {
                                ToolFailure::Tool(err.to_string())
                            })?)
                        }
                        None => None,
                    },
                    fit_to_garment: args.fit_to_garment.unwrap_or(false),
                    selected_piece: args.selected_piece,
                    ..muslin_render::RenderSettings::default()
                };
                if let Some(overlays) = &args.overlays {
                    for overlay in overlays {
                        match overlay.trim().to_ascii_lowercase().as_str() {
                            "all" => {
                                settings.show_selection = true;
                                settings.show_seams = true;
                                settings.show_pins = true;
                                settings.show_tacks = true;
                                settings.show_collision = true;
                                settings.show_wireframe = true;
                                settings.show_measurements = true;
                            }
                            "none" => {}
                            "selection" | "selected" => settings.show_selection = true,
                            "seams" | "seam" => settings.show_seams = true,
                            "pins" | "pin" => settings.show_pins = true,
                            "tacks" | "tack" => settings.show_tacks = true,
                            "collision" | "collisions" => settings.show_collision = true,
                            "wireframe" | "wire" => settings.show_wireframe = true,
                            "measurements" | "readout" => settings.show_measurements = true,
                            other => {
                                return Err(ToolFailure::Tool(format!(
                                    "Invalid arguments for tool 'render_viewport': unknown overlay '{other}'"
                                )))
                            }
                        }
                    }
                }
                let renderer = muslin_render::ViewportRenderer::new()
                    .map_err(|err| ToolFailure::Tool(format!("creating wgpu renderer: {err}")))?;
                let adapter = renderer.adapter_description();
                let frames = args.turntable_frames.unwrap_or(0);
                if frames > 0 {
                    let dir: std::path::PathBuf = args
                        .turntable_dir
                        .clone()
                        .map(std::path::PathBuf::from)
                        .unwrap_or_else(|| {
                            Path::new(&args.path)
                                .parent()
                                .filter(|p| !p.as_os_str().is_empty())
                                .map(|p| p.join("turntable"))
                                .unwrap_or_else(|| std::path::PathBuf::from("turntable"))
                        });
                    let prefix = args.turntable_prefix.as_deref().unwrap_or("frame");
                    let written = renderer
                        .render_turntable_to_dir(
                            result,
                            None,
                            &settings,
                            Path::new(&dir),
                            frames,
                            prefix,
                        )
                        .map_err(|err| ToolFailure::Tool(format!("rendering turntable: {err}")))?;
                    if let Some((first, _)) = written.first() {
                        if let Some(parent) = Path::new(&args.path).parent() {
                            if !parent.as_os_str().is_empty() {
                                std::fs::create_dir_all(parent).map_err(|err| {
                                    ToolFailure::Tool(format!("creating output directory: {err}"))
                                })?;
                            }
                        }
                        std::fs::copy(first, &args.path).map_err(|err| {
                            ToolFailure::Tool(format!("copying first turntable frame: {err}"))
                        })?;
                    }
                    let bytes: u64 = written.iter().map(|(_, bytes)| *bytes).sum();
                    Ok(json!({
                        "path": args.path,
                        "format": "png",
                        "width": settings.width,
                        "height": settings.height,
                        "bytes": bytes,
                        "frames": written.len(),
                        "dir": dir.display().to_string(),
                        "adapter": adapter,
                        "stale": self.simulation_stale
                    }))
                } else {
                    let bytes = renderer
                        .render_result_to_png(result, None, &settings, Path::new(&args.path))
                        .map_err(|err| {
                            ToolFailure::Tool(format!("rendering 3D viewport: {err}"))
                        })?;
                    Ok(json!({
                        "path": args.path,
                        "format": "png",
                        "width": settings.width,
                        "height": settings.height,
                        "bytes": bytes,
                        "adapter": adapter,
                        "stale": self.simulation_stale
                    }))
                }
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
            "generate_garment" => {
                let args: GenerateArgs = parse_tool_args(name, arguments)?;
                if args.prompt.is_some() && args.spec.is_some() {
                    return Err(ToolFailure::Tool(
                        "Invalid arguments for tool 'generate_garment': provide exactly one of 'prompt' or 'spec', not both"
                            .to_owned(),
                    ));
                }
                let options = build_generate_options(
                    args.fit_iterations,
                    args.steps,
                    args.spacing_mm,
                    args.substeps,
                    args.iterations,
                    args.body_size.as_deref(),
                    args.body_pose.as_deref(),
                    args.frame_stride,
                    args.target_edge_mm,
                    args.uv_method.as_deref(),
                    args.texture_pattern.as_deref(),
                    args.texture_size,
                    args.base_color.as_deref(),
                    args.accent_color.as_deref(),
                    args.stripe_width,
                    args.stripe_spacing,
                    args.retopo_mode.as_deref(),
                )?;
                let generated = match (args.prompt.as_deref(), args.spec.as_ref()) {
                    (Some(prompt), None) => {
                        require_non_empty(name, "prompt", prompt)?;
                        generate_from_prompt(prompt, &options)
                            .map_err(|err| ToolFailure::Tool(err.to_string()))?
                    }
                    (None, Some(spec)) => generate_from_spec(spec, &options)
                        .map_err(|err| ToolFailure::Tool(err.to_string()))?,
                    (Some(_), Some(_)) => unreachable!(),
                    (None, None) => {
                        return Err(ToolFailure::Tool(
                            "Invalid arguments for tool 'generate_garment': requires 'prompt' or 'spec'"
                                .to_owned(),
                        ))
                    }
                };
                let paint = options.texture.clone();
                self.store_generated(generated, paint)
            }
            "generate_from_sketch" => {
                let args: GenerateSketchArgs = parse_tool_args(name, arguments)?;
                require_non_empty(name, "path", &args.path)?;
                let options = build_generate_options(
                    args.fit_iterations,
                    args.steps,
                    args.spacing_mm,
                    args.substeps,
                    args.iterations,
                    args.body_size.as_deref(),
                    args.body_pose.as_deref(),
                    args.frame_stride,
                    args.target_edge_mm,
                    args.uv_method.as_deref(),
                    args.texture_pattern.as_deref(),
                    args.texture_size,
                    args.base_color.as_deref(),
                    args.accent_color.as_deref(),
                    args.stripe_width,
                    args.stripe_spacing,
                    args.retopo_mode.as_deref(),
                )?;
                let sketch_options = SketchOptions {
                    target_mm: args
                        .target_mm
                        .unwrap_or(muslin_core::sketch::DEFAULT_TARGET_MM),
                    propose_back: args.propose_back.unwrap_or(true),
                    ..SketchOptions::default()
                };
                let generated =
                    generate_from_sketch(Path::new(&args.path), &sketch_options, &options)
                        .map_err(|err| ToolFailure::Tool(err.to_string()))?;
                let paint = options.texture.clone();
                self.store_generated(generated, paint)
            }
            "uv_mark_seam" | "uv_unmark_seam" => {
                let args: UvEdgeArgs = parse_tool_args(name, arguments)?;
                let result = self.require_result()?.clone();
                let mut document = self.current_uv_document()?;
                let changed = if name == "uv_mark_seam" {
                    document
                        .mark_seam(&result, args.a, args.b)
                        .map_err(|err| ToolFailure::Tool(err.to_string()))?
                } else {
                    document
                        .unmark_seam(&result, args.a, args.b)
                        .map_err(|err| ToolFailure::Tool(err.to_string()))?
                };
                let (layout, overlap) = self.apply_uv_document(document.clone())?;
                Ok(uv_edit_report(changed, &document, &layout, &overlap))
            }
            "uv_move_island" | "uv_rotate_island" | "uv_scale_island" => {
                let result = self.require_result()?.clone();
                let mut document = self.current_uv_document()?;
                let (base_layout, _) = document
                    .apply(&result)
                    .map_err(|err| ToolFailure::Tool(err.to_string()))?;
                let island_count = base_layout.islands.len();
                let changed = match name {
                    "uv_move_island" => {
                        let args: UvMoveIslandArgs = parse_tool_args(name, arguments)?;
                        document
                            .move_island(args.island, args.dx, args.dy, island_count)
                            .map_err(|err| ToolFailure::Tool(err.to_string()))?
                    }
                    "uv_rotate_island" => {
                        let args: UvRotateIslandArgs = parse_tool_args(name, arguments)?;
                        document
                            .rotate_island(args.island, args.degrees, island_count)
                            .map_err(|err| ToolFailure::Tool(err.to_string()))?
                    }
                    _ => {
                        let args: UvScaleIslandArgs = parse_tool_args(name, arguments)?;
                        document
                            .scale_island(args.island, args.factor, island_count)
                            .map_err(|err| ToolFailure::Tool(err.to_string()))?
                    }
                };
                let (layout, overlap) = self.apply_uv_document(document.clone())?;
                Ok(uv_edit_report(changed, &document, &layout, &overlap))
            }
            "uv_repack" | "uv_undo" | "uv_redo" | "uv_list_islands" | "uv_overlap" => {
                let _: NoArgs = parse_tool_args(name, arguments)?;
                let mut document = self.current_uv_document()?;
                let changed = match name {
                    "uv_repack" => document.repack(),
                    "uv_undo" => document.undo(),
                    "uv_redo" => document.redo(),
                    _ => false,
                };
                let (layout, overlap) = self.apply_uv_document(document.clone())?;
                Ok(uv_edit_report(changed, &document, &layout, &overlap))
            }
            "add_notch" => {
                let args: AddNotchArgs = parse_tool_args(name, arguments)?;
                require_non_empty(name, "piece", &args.piece)?;
                require_non_empty(name, "segment", &args.segment)?;
                let kind = match args.kind.as_deref() {
                    Some(value) => value
                        .parse::<NotchKind>()
                        .map_err(|err| ToolFailure::Tool(err.to_string()))?,
                    None => NotchKind::Single,
                };
                let depth = args
                    .depth_mm
                    .unwrap_or(muslin_core::markings::DEFAULT_NOTCH_DEPTH_MM);
                let pattern = self
                    .pattern
                    .as_mut()
                    .ok_or_else(|| ToolFailure::Tool(NO_PATTERN_MESSAGE.to_owned()))?;
                let notch = add_notch(
                    pattern,
                    &args.piece,
                    &args.segment,
                    args.t,
                    kind,
                    depth,
                    args.label,
                    args.id,
                )
                .map_err(|err| ToolFailure::Tool(err.to_string()))?;
                let summary = markings_summary(pattern);
                self.mark_simulation_stale();
                Ok(json!({ "notch": notch, "markings": summary }))
            }
            "set_notch" => {
                let args: SetNotchArgs = parse_tool_args(name, arguments)?;
                require_non_empty(name, "id", &args.id)?;
                let kind = match args.kind.as_deref() {
                    Some(value) => Some(
                        value
                            .parse::<NotchKind>()
                            .map_err(|err| ToolFailure::Tool(err.to_string()))?,
                    ),
                    None => None,
                };
                let pattern = self
                    .pattern
                    .as_mut()
                    .ok_or_else(|| ToolFailure::Tool(NO_PATTERN_MESSAGE.to_owned()))?;
                let notch = set_notch(
                    pattern,
                    &args.id,
                    args.segment.as_deref(),
                    args.t,
                    kind,
                    args.depth_mm,
                    args.label.map(Some),
                )
                .map_err(|err| ToolFailure::Tool(err.to_string()))?;
                let summary = markings_summary(pattern);
                self.mark_simulation_stale();
                Ok(json!({ "notch": notch, "markings": summary }))
            }
            "remove_notch" => {
                let args: RemoveNotchArgs = parse_tool_args(name, arguments)?;
                require_non_empty(name, "id", &args.id)?;
                let pattern = self
                    .pattern
                    .as_mut()
                    .ok_or_else(|| ToolFailure::Tool(NO_PATTERN_MESSAGE.to_owned()))?;
                let notch = remove_notch(pattern, &args.id)
                    .map_err(|err| ToolFailure::Tool(err.to_string()))?;
                let summary = markings_summary(pattern);
                self.mark_simulation_stale();
                Ok(json!({ "removed": notch, "markings": summary }))
            }
            "list_notches" | "list_seam_allowances" => {
                let _: NoArgs = parse_tool_args(name, arguments)?;
                let pattern = self.require_pattern()?;
                let summary = markings_summary(pattern);
                if name == "list_notches" {
                    Ok(json!({
                        "count": summary.notch_count,
                        "notches": summary.notches,
                    }))
                } else {
                    Ok(json!({
                        "count": summary.seam_allowance_count,
                        "seam_allowances": summary.seam_allowances,
                    }))
                }
            }
            "set_seam_allowance" => {
                let args: SetSeamAllowanceArgs = parse_tool_args(name, arguments)?;
                require_non_empty(name, "piece", &args.piece)?;
                let pattern = self
                    .pattern
                    .as_mut()
                    .ok_or_else(|| ToolFailure::Tool(NO_PATTERN_MESSAGE.to_owned()))?;
                if let Some(segment) = args.segment.as_deref() {
                    require_non_empty(name, "segment", segment)?;
                    set_edge_seam_allowance(pattern, &args.piece, segment, args.allow_mm)
                        .map_err(|err| ToolFailure::Tool(err.to_string()))?;
                } else {
                    set_piece_seam_allowance(pattern, &args.piece, args.allow_mm)
                        .map_err(|err| ToolFailure::Tool(err.to_string()))?;
                }
                let summary = markings_summary(pattern);
                self.mark_simulation_stale();
                Ok(json!({
                    "piece": args.piece,
                    "segment": args.segment,
                    "allow_mm": args.allow_mm,
                    "markings": summary,
                    "stale": self.simulation_stale,
                }))
            }
            "retopologize_mesh" => {
                let args: RetopologizeMeshArgs = parse_tool_args(name, arguments)?;
                if args.target_edge_mm.is_some() && args.target_quads.is_some() {
                    return Err(ToolFailure::Tool(
                        "Invalid arguments for tool 'retopologize_mesh': provide only one of 'target_edge_mm' or 'target_quads'"
                            .to_owned(),
                    ));
                }
                let result = self.require_result()?.clone();
                let uv_method = parse_uv_method(args.uv_method.as_deref())?;
                let mode = match args.mode.as_deref() {
                    Some(value) => RetopoMode::parse(value)
                        .map_err(|err| ToolFailure::Tool(err.to_string()))?,
                    None => RetopoMode::TargetEdge,
                };
                let mesh = match (mode, args.target_quads) {
                    (RetopoMode::FieldAligned, target_quads) => {
                        let edge = args.target_edge_mm.unwrap_or(25.0);
                        if !(2.0..=500.0).contains(&edge) {
                            return Err(ToolFailure::Tool(
                                "Invalid arguments for tool 'retopologize_mesh': 'target_edge_mm' must be in [2, 500] millimetres"
                                    .to_owned(),
                            ));
                        }
                        let relax_iterations = args.relax_iterations.unwrap_or(2);
                        if relax_iterations > 16 {
                            return Err(ToolFailure::Tool(
                                "Invalid arguments for tool 'retopologize_mesh': 'relax_iterations' must be in [0, 16]"
                                    .to_owned(),
                            ));
                        }
                        field_aligned_retopology(
                            &result,
                            &FieldRetopoOptions {
                                uv_method,
                                target_edge_mm: edge,
                                target_quads,
                                relax_iterations,
                            },
                        )
                        .map_err(|err| ToolFailure::Tool(err.to_string()))?
                    }
                    (RetopoMode::TargetEdge, Some(target_quads)) => {
                        muslin_core::retopologize_with_options(
                            &result,
                            &RetopoOptions {
                                uv_method,
                                target_quads: Some(target_quads),
                            },
                        )
                        .map_err(|err| ToolFailure::Tool(err.to_string()))?
                    }
                    (RetopoMode::TargetEdge, None) => {
                        let edge = args.target_edge_mm.unwrap_or(25.0);
                        if !(2.0..=500.0).contains(&edge) {
                            return Err(ToolFailure::Tool(
                                "Invalid arguments for tool 'retopologize_mesh': 'target_edge_mm' must be in [2, 500] millimetres"
                                    .to_owned(),
                            ));
                        }
                        retopologize_with_edge_length(&result, edge, uv_method)
                            .map_err(|err| ToolFailure::Tool(err.to_string()))?
                    }
                };
                let overlap = uv_overlap_report(&result, &mesh.uv_layout)
                    .map_err(|err| ToolFailure::Tool(err.to_string()))?;
                self.retopo = Some(mesh.clone());
                self.uv_layout = Some(mesh.uv_layout.clone());
                self.baked_texture = None;
                self.baked_paint = None;
                self.generated = None;
                Ok(json!({
                    "retopo": retopo_json(&mesh),
                    "uv": uv_json(&mesh.uv_layout, &overlap),
                    "overlap": overlap_json(&overlap),
                    "stale": self.simulation_stale,
                }))
            }
            "unwrap_uv" => {
                let args: UnwrapUvArgs = parse_tool_args(name, arguments)?;
                let result = self.require_result()?.clone();
                let uv_method = parse_uv_method(args.uv_method.as_deref())?;
                let layout = muslin_core::compute_uv_layout(&result, uv_method)
                    .map_err(|err| ToolFailure::Tool(err.to_string()))?;
                let overlap = uv_overlap_report(&result, &layout)
                    .map_err(|err| ToolFailure::Tool(err.to_string()))?;
                self.uv_layout = Some(layout.clone());
                self.baked_texture = None;
                self.baked_paint = None;
                Ok(json!({
                    "uv": uv_json(&layout, &overlap),
                    "overlap": overlap_json(&overlap),
                    "stale": self.simulation_stale,
                }))
            }
            "bake_fabric_texture" => {
                let args: BakeTextureArgs = parse_tool_args(name, arguments)?;
                let result = self.require_result()?.clone();
                let paint = paint_from_parts(
                    args.pattern.as_deref(),
                    args.size,
                    args.base_color.as_deref(),
                    args.accent_color.as_deref(),
                    args.stripe_width,
                    args.stripe_spacing,
                    DEFAULT_MCP_TEXTURE_SIZE,
                )?;
                let layout = match args.uv_method.as_deref() {
                    Some(value) => {
                        let method = UvMethod::parse(value)
                            .map_err(|err| ToolFailure::Tool(err.to_string()))?;
                        muslin_core::compute_uv_layout(&result, method)
                            .map_err(|err| ToolFailure::Tool(err.to_string()))?
                    }
                    None => match &self.uv_layout {
                        Some(layout) => layout.clone(),
                        None => muslin_core::compute_uv_layout(&result, UvMethod::SeamAware)
                            .map_err(|err| ToolFailure::Tool(err.to_string()))?,
                    },
                };
                let overlap = uv_overlap_report(&result, &layout)
                    .map_err(|err| ToolFailure::Tool(err.to_string()))?;
                let texture = bake_fabric_texture(&result, &layout, &paint)
                    .map_err(|err| ToolFailure::Tool(err.to_string()))?;
                self.uv_layout = Some(layout.clone());
                self.baked_texture = Some(texture.clone());
                self.baked_paint = Some(paint);
                Ok(json!({
                    "pattern": texture.pattern.to_string(),
                    "width": texture.width,
                    "height": texture.height,
                    "png_bytes": texture.png_rgb.len(),
                    "png_checksum": texture_png_checksum(&texture),
                    "covered_fraction": texture.covered_fraction,
                    "base_color": texture.base_color,
                    "accent_color": texture.accent_color,
                    "texture": texture_json(&texture),
                    "uv": uv_json(&layout, &overlap),
                    "stale": self.simulation_stale,
                }))
            }
            "export_textured_mesh" => {
                let args: ExportTexturedMeshArgs = parse_tool_args(name, arguments)?;
                require_non_empty(name, "path", &args.path)?;
                let format = args.format.to_ascii_lowercase();
                let result = self.require_result()?.clone();
                let path = Path::new(&args.path);
                let uv_method = match args.uv_method.as_deref() {
                    Some(value) => {
                        UvMethod::parse(value).map_err(|err| ToolFailure::Tool(err.to_string()))?
                    }
                    None => UvMethod::SeamAware,
                };
                let explicit_paint = args.texture_pattern.is_some()
                    || args.texture_size.is_some()
                    || args.base_color.is_some()
                    || args.accent_color.is_some()
                    || args.stripe_width.is_some()
                    || args.stripe_spacing.is_some();
                let paint = if explicit_paint {
                    paint_from_parts(
                        args.texture_pattern.as_deref(),
                        args.texture_size,
                        args.base_color.as_deref(),
                        args.accent_color.as_deref(),
                        args.stripe_width,
                        args.stripe_spacing,
                        DEFAULT_MCP_TEXTURE_SIZE,
                    )?
                } else if let Some(paint) = &self.baked_paint {
                    paint.clone()
                } else if let Some(texture) = &self.baked_texture {
                    FabricPaint {
                        pattern: texture.pattern,
                        base_color: texture.base_color,
                        accent_color: texture.accent_color,
                        size: texture.width,
                        ..FabricPaint::default()
                    }
                } else {
                    paint_from_parts(None, None, None, None, None, None, DEFAULT_MCP_TEXTURE_SIZE)?
                };
                let obj_options = ObjOptions {
                    uv_method,
                    process: MeshProcessOptions::default(),
                    uv_edit: None,
                    mesh_state: MeshState::Draped,
                };
                match format.as_str() {
                    "obj" => {
                        let payload = write_obj_with_texture(&result, path, &obj_options, &paint)
                            .map_err(|err| ToolFailure::Tool(err.to_string()))?;
                        let stem = path
                            .file_stem()
                            .and_then(|value| value.to_str())
                            .unwrap_or("muslin");
                        let mtl_path = path.with_extension("mtl");
                        let png_path = path
                            .parent()
                            .unwrap_or_else(|| Path::new("."))
                            .join(format!("{stem}_texture.png"));
                        let bytes =
                            payload.obj.len() + payload.mtl.len() + payload.texture.png_rgb.len();
                        Ok(json!({
                            "path": args.path,
                            "format": "obj",
                            "files": [
                                args.path,
                                mtl_path.display().to_string(),
                                png_path.display().to_string(),
                            ],
                            "bytes": bytes,
                            "texture": texture_json(&payload.texture),
                            "stale": self.simulation_stale,
                        }))
                    }
                    "retopo" | "obj_retopo" => {
                        let mesh = if args.target_edge_mm.is_some() && args.target_quads.is_some() {
                            return Err(ToolFailure::Tool(
                                "Invalid arguments for tool 'export_textured_mesh': provide only one of 'target_edge_mm' or 'target_quads'"
                                    .to_owned(),
                            ));
                        } else if let Some(target_quads) = args.target_quads {
                            muslin_core::retopologize_with_options(
                                &result,
                                &RetopoOptions {
                                    uv_method,
                                    target_quads: Some(target_quads),
                                },
                            )
                            .map_err(|err| ToolFailure::Tool(err.to_string()))?
                        } else if let Some(edge) = args.target_edge_mm {
                            if !(2.0..=500.0).contains(&edge) {
                                return Err(ToolFailure::Tool(
                                    "Invalid arguments for tool 'export_textured_mesh': 'target_edge_mm' must be in [2, 500] millimetres"
                                        .to_owned(),
                                ));
                            }
                            retopologize_with_edge_length(&result, edge, uv_method)
                                .map_err(|err| ToolFailure::Tool(err.to_string()))?
                        } else if let Some(stored) = &self.retopo {
                            stored.clone()
                        } else {
                            retopologize_with_edge_length(&result, 25.0, uv_method)
                                .map_err(|err| ToolFailure::Tool(err.to_string()))?
                        };
                        let texture = bake_fabric_texture(&result, &mesh.uv_layout, &paint)
                            .map_err(|err| ToolFailure::Tool(err.to_string()))?;
                        let overlap = uv_overlap_report(&result, &mesh.uv_layout)
                            .map_err(|err| ToolFailure::Tool(err.to_string()))?;
                        let obj_bytes = write_textured_retopo_obj(&mesh, &texture, path)
                            .map_err(|err| ToolFailure::Tool(err.to_string()))?;
                        let stem = path
                            .file_stem()
                            .and_then(|value| value.to_str())
                            .unwrap_or("muslin_retopo");
                        let mtl_path = path.with_extension("mtl");
                        let png_path = path
                            .parent()
                            .unwrap_or_else(|| Path::new("."))
                            .join(format!("{stem}_texture.png"));
                        let bytes = obj_bytes + texture.png_rgb.len();
                        Ok(json!({
                            "path": args.path,
                            "format": "retopo",
                            "files": [
                                args.path,
                                mtl_path.display().to_string(),
                                png_path.display().to_string(),
                            ],
                            "bytes": bytes,
                            "retopo": retopo_json(&mesh),
                            "uv": uv_json(&mesh.uv_layout, &overlap),
                            "overlap": overlap_json(&overlap),
                            "texture": texture_json(&texture),
                            "stale": self.simulation_stale,
                        }))
                    }
                    "fbx" => {
                        let layout = muslin_core::compute_uv_layout(&result, uv_method)
                            .map_err(|err| ToolFailure::Tool(err.to_string()))?;
                        let texture = bake_fabric_texture(&result, &layout, &paint)
                            .map_err(|err| ToolFailure::Tool(err.to_string()))?;
                        let text = export_fbx_with_texture(&result, &obj_options, &paint)
                            .map_err(|err| ToolFailure::Tool(err.to_string()))?;
                        let fbx_bytes = write_text_file(path, &text)
                            .map_err(|err| ToolFailure::Tool(err.to_string()))?;
                        let png_path = path
                            .parent()
                            .unwrap_or_else(|| Path::new("."))
                            .join("muslin_fabric_texture.png");
                        write_texture_png(&texture, &png_path)
                            .map_err(|err| ToolFailure::Tool(err.to_string()))?;
                        Ok(json!({
                            "path": args.path,
                            "format": "fbx",
                            "files": [
                                args.path,
                                png_path.display().to_string(),
                            ],
                            "bytes": fbx_bytes + texture.png_rgb.len(),
                            "texture": texture_json(&texture),
                            "texture_file": png_path.display().to_string(),
                            "stale": self.simulation_stale,
                        }))
                    }
                    "gltf" => {
                        let options = GltfOptions {
                            uv_method,
                            ..GltfOptions::default()
                        };
                        let layout = muslin_core::compute_uv_layout(&result, uv_method)
                            .map_err(|err| ToolFailure::Tool(err.to_string()))?;
                        let texture = bake_fabric_texture(&result, &layout, &paint)
                            .map_err(|err| ToolFailure::Tool(err.to_string()))?;
                        let bytes = write_gltf_with_texture(&result, path, &options, &paint)
                            .map_err(|err| ToolFailure::Tool(err.to_string()))?;
                        Ok(json!({
                            "path": args.path,
                            "format": "gltf",
                            "files": [args.path],
                            "bytes": bytes,
                            "texture": texture_json(&texture),
                            "stale": self.simulation_stale,
                        }))
                    }
                    "glb" => {
                        let options = GltfOptions {
                            uv_method,
                            ..GltfOptions::default()
                        };
                        let layout = muslin_core::compute_uv_layout(&result, uv_method)
                            .map_err(|err| ToolFailure::Tool(err.to_string()))?;
                        let texture = bake_fabric_texture(&result, &layout, &paint)
                            .map_err(|err| ToolFailure::Tool(err.to_string()))?;
                        let bytes = write_glb_with_texture(&result, path, &options, &paint)
                            .map_err(|err| ToolFailure::Tool(err.to_string()))?;
                        Ok(json!({
                            "path": args.path,
                            "format": "glb",
                            "files": [args.path],
                            "bytes": bytes,
                            "texture": texture_json(&texture),
                            "stale": self.simulation_stale,
                        }))
                    }
                    other => Err(ToolFailure::Tool(format!(
                        "Invalid arguments for tool 'export_textured_mesh': unknown format '{other}' (expected obj, retopo, fbx, gltf, or glb)"
                    ))),
                }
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
        let generated = match &self.generated {
            Some(generated) => json!({
                "available": true,
                "step_count": generated.steps.len(),
                "steps": generated.steps.iter().map(|step| step.id.clone()).collect::<Vec<_>>(),
                "total_ms": generated.total_ms,
            }),
            None => json!({ "available": false }),
        };
        let retopo = match &self.retopo {
            Some(mesh) => json!({
                "available": true,
                "target_edge_mm": mesh.target_edge_mm,
                "mean_edge_mm": mesh.mean_edge_mm,
                "quads": mesh.quads.len(),
                "triangles": mesh.triangles.len(),
                "quad_only": mesh.quad_only,
            }),
            None => json!({ "available": false }),
        };
        let uv_layout = match &self.uv_layout {
            Some(layout) => json!({
                "available": true,
                "method": layout.method.to_string(),
                "islands": layout.island_count,
                "atlas_coverage": layout.atlas_coverage,
            }),
            None => json!({ "available": false }),
        };
        let baked_texture = match &self.baked_texture {
            Some(texture) => json!({
                "available": true,
                "pattern": texture.pattern.to_string(),
                "width": texture.width,
                "height": texture.height,
                "png_bytes": texture.png_rgb.len(),
            }),
            None => json!({ "available": false }),
        };
        Ok(json!({
            "server": { "name": SERVER_NAME, "version": VERSION },
            "protocol": {
                "latest": LATEST_PROTOCOL_VERSION,
                "supported": SUPPORTED_PROTOCOL_VERSIONS
            },
            "pattern_loaded": self.pattern.is_some(),
            "pattern": pattern_summary,
            "simulation": simulation,
            "generated": generated,
            "retopo": retopo,
            "uv_layout": uv_layout,
            "baked_texture": baked_texture,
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
        self.clear_derived();
    }

    fn clear_derived(&mut self) {
        self.generated = None;
        self.retopo = None;
        self.uv_layout = None;
        self.baked_texture = None;
        self.baked_paint = None;
        self.uv_edit = None;
        self.uv_edit_layout = None;
        self.uv_edit_overlap = None;
    }

    fn store_generated(
        &mut self,
        generated: GeneratedDesign,
        paint: FabricPaint,
    ) -> std::result::Result<Value, ToolFailure> {
        let report = generated_report(&generated)?;
        self.pattern = Some(generated.flow.pattern.clone());
        self.draft = Some(generated.flow.draft.clone());
        self.last_result = Some(generated.flow.result.clone());
        self.simulation_stale = false;
        self.retopo = Some(generated.retopo.clone());
        self.uv_layout = Some(generated.retopo.uv_layout.clone());
        self.baked_texture = Some(generated.texture.clone());
        self.baked_paint = Some(paint);
        self.uv_edit = self
            .pattern
            .as_ref()
            .and_then(|pattern| pattern.uv_edit.clone());
        self.uv_edit_layout = None;
        self.uv_edit_overlap = None;
        self.generated = Some(generated);
        Ok(report)
    }

    fn current_uv_document(&self) -> std::result::Result<UvEditDocument, ToolFailure> {
        let result = self.require_result()?;
        let pattern_name = self
            .pattern
            .as_ref()
            .map(|pattern| pattern.name.clone())
            .unwrap_or_else(|| result.pattern_name.clone());
        let document = self
            .uv_edit
            .clone()
            .or_else(|| {
                self.pattern
                    .as_ref()
                    .and_then(|pattern| pattern.uv_edit.clone())
            })
            .unwrap_or_else(|| UvEditDocument::new(pattern_name, result));
        document
            .validate_against(result)
            .map_err(|err| ToolFailure::Tool(err.to_string()))?;
        Ok(document)
    }

    fn apply_uv_document(
        &mut self,
        document: UvEditDocument,
    ) -> std::result::Result<(UvLayout, UvOverlapReport), ToolFailure> {
        let result = self.require_result()?.clone();
        let mut document = document;
        let (layout, overlap) = document
            .apply(&result)
            .map_err(|err| ToolFailure::Tool(err.to_string()))?;
        self.uv_edit = Some(document.clone());
        self.uv_edit_layout = Some(layout.clone());
        self.uv_edit_overlap = Some(overlap.clone());
        self.uv_layout = Some(layout.clone());
        self.baked_texture = None;
        self.baked_paint = None;
        if let Some(retopo) = self.retopo.as_mut() {
            retopo.uv_layout = layout.clone();
            retopo.uv_stats = layout.stats.clone();
        }
        if let Some(pattern) = self.pattern.as_mut() {
            pattern.uv_edit = Some(document);
        }
        Ok((layout, overlap))
    }

    fn mark_simulation_stale(&mut self) {
        if self.last_result.is_some() {
            self.simulation_stale = true;
        }
    }
}

const NO_DRAFT_MESSAGE: &str =
    "No design draft is available. Call design_from_prompt, design_from_spec, or design_from_sketch first.";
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
struct RemoveSewingArgs {
    id: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct PatternLibraryArgs {
    action: String,
    #[serde(default)]
    name: Option<String>,
    #[serde(default)]
    path: Option<String>,
    #[serde(default)]
    dir: Option<String>,
    #[serde(default)]
    force: Option<bool>,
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
struct AddTrimArgs {
    id: String,
    #[serde(default)]
    name: Option<String>,
    #[serde(default)]
    kind: Option<String>,
    piece: String,
    #[serde(default)]
    seam: Option<String>,
    #[serde(default)]
    line: Option<String>,
    #[serde(default)]
    spacing_mm: Option<f64>,
    #[serde(default)]
    size_mm: Option<f64>,
    #[serde(default)]
    offset_mm: Option<f64>,
    #[serde(default)]
    start_mm: Option<f64>,
    #[serde(default)]
    material: Option<String>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ListTrimsArgs {
    #[serde(default)]
    piece: Option<String>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct MoveTrimArgs {
    id: String,
    #[serde(default)]
    offset_mm: Option<f64>,
    #[serde(default)]
    start_mm: Option<f64>,
    #[serde(default)]
    spacing_mm: Option<f64>,
    #[serde(default)]
    size_mm: Option<f64>,
    #[serde(default)]
    material: Option<String>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RemoveTrimArgs {
    id: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct AddButtonholeArgs {
    id: String,
    #[serde(default)]
    name: Option<String>,
    piece: String,
    x_mm: f64,
    y_mm: f64,
    #[serde(default)]
    angle_deg: Option<f64>,
    #[serde(default)]
    length_mm: Option<f64>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ListButtonholesArgs {
    #[serde(default)]
    piece: Option<String>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RemoveButtonholeArgs {
    id: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct FastenButtonArgs {
    trim: String,
    buttonhole: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct UnfastenButtonArgs {
    trim: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct SetZipperArgs {
    trim: String,
    open_fraction: f64,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct SewBlockArgs {
    piece: String,
    #[serde(default)]
    target: Option<String>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct UnsewBlockArgs {
    piece: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ListBlocksArgs {
    #[serde(default)]
    kind: Option<String>,
    #[serde(default)]
    size: Option<String>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct InsertBlockArgs {
    kind: String,
    size: String,
    #[serde(default)]
    x_mm: Option<f64>,
    #[serde(default)]
    y_mm: Option<f64>,
    #[serde(default)]
    prefix: Option<String>,
}

fn parse_trim_kind(value: &str) -> std::result::Result<TrimKind, ToolFailure> {
    match value.trim().to_ascii_lowercase().as_str() {
        "button" => Ok(TrimKind::Button),
        "zipper" => Ok(TrimKind::Zipper),
        "piping" => Ok(TrimKind::Piping),
        other => Err(ToolFailure::Tool(format!(
            "unknown trim kind '{other}' (expected button, zipper, or piping)"
        ))),
    }
}

fn parse_pleat_kind(value: &str) -> std::result::Result<PleatKind, ToolFailure> {
    match value.trim().to_ascii_lowercase().as_str() {
        "knife" => Ok(PleatKind::Knife),
        "box" => Ok(PleatKind::Box),
        other => Err(ToolFailure::Tool(format!(
            "unknown pleat kind '{other}' (expected knife or box)"
        ))),
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct EditPieceArgs {
    #[serde(default)]
    piece: String,
    action: String,
    #[serde(default)]
    name: Option<String>,
    #[serde(default)]
    id: Option<String>,
    #[serde(default)]
    base: Option<String>,
    #[serde(default)]
    sizes: Option<Vec<String>>,
    #[serde(default)]
    segment: Option<String>,
    #[serde(default)]
    field: Option<String>,
    #[serde(default)]
    x: Option<f64>,
    #[serde(default)]
    y: Option<f64>,
    #[serde(default)]
    t: Option<f64>,
    #[serde(default)]
    kind: Option<String>,
    #[serde(default)]
    seam_id: Option<String>,
    #[serde(default)]
    seam_name: Option<String>,
    #[serde(default)]
    segments: Option<Vec<String>>,
    #[serde(default)]
    line_id: Option<String>,
    #[serde(default)]
    line_name: Option<String>,
    #[serde(default)]
    line_kind: Option<String>,
    #[serde(default)]
    start_x: Option<f64>,
    #[serde(default)]
    start_y: Option<f64>,
    #[serde(default)]
    end_x: Option<f64>,
    #[serde(default)]
    end_y: Option<f64>,
    #[serde(default)]
    layer: Option<i32>,
    #[serde(default)]
    tack_id: Option<String>,
    #[serde(default)]
    tack_name: Option<String>,
    #[serde(default)]
    point_x: Option<f64>,
    #[serde(default)]
    point_y: Option<f64>,
    #[serde(default)]
    target_piece: Option<String>,
    #[serde(default)]
    target_x: Option<f64>,
    #[serde(default)]
    target_y: Option<f64>,
    #[serde(default)]
    line_start_x: Option<f64>,
    #[serde(default)]
    line_start_y: Option<f64>,
    #[serde(default)]
    line_end_x: Option<f64>,
    #[serde(default)]
    line_end_y: Option<f64>,
    #[serde(default)]
    target_segment: Option<String>,
    #[serde(default)]
    target_seam: Option<String>,
    #[serde(default)]
    pleat_id: Option<String>,
    #[serde(default)]
    pleat_name: Option<String>,
    #[serde(default)]
    pleat_kind: Option<String>,
    #[serde(default)]
    pleat_count: Option<u32>,
    #[serde(default)]
    pleat_spacing: Option<f64>,
    #[serde(default)]
    pleat_fold_direction: Option<i32>,
    #[serde(default)]
    dx_mm: Option<f64>,
    #[serde(default)]
    dy_mm: Option<f64>,
    #[serde(default)]
    length_mm: Option<f64>,
    #[serde(default)]
    spacing_mm: Option<f64>,
    #[serde(default)]
    width_mm: Option<f64>,
    #[serde(default)]
    depth_mm: Option<f64>,
    #[serde(default)]
    apex_x: Option<f64>,
    #[serde(default)]
    apex_y: Option<f64>,
    #[serde(default)]
    leg_a_x: Option<f64>,
    #[serde(default)]
    leg_a_y: Option<f64>,
    #[serde(default)]
    leg_b_x: Option<f64>,
    #[serde(default)]
    leg_b_y: Option<f64>,
    #[serde(default)]
    mouth_x: Option<f64>,
    #[serde(default)]
    mouth_y: Option<f64>,
    #[serde(default)]
    intake_mm: Option<f64>,
    #[serde(default)]
    degrees: Option<f64>,
    #[serde(default)]
    pin_id: Option<String>,
    #[serde(default)]
    release_step: Option<u32>,
    #[serde(default)]
    clear: Option<bool>,
}

fn parse_mesh_state(value: Option<&str>) -> std::result::Result<MeshState, ToolFailure> {
    match value.map(|v| v.trim().to_ascii_lowercase()) {
        None => Ok(MeshState::Draped),
        Some(text) => match text.as_str() {
            "draped" | "3d" => Ok(MeshState::Draped),
            "flat" | "pattern" => Ok(MeshState::Flat),
            other => Err(ToolFailure::Tool(format!(
                "unknown mesh_state '{other}' (expected draped or flat)"
            ))),
        },
    }
}

fn apply_edit_piece(pattern: &mut Pattern, args: &EditPieceArgs) -> Result<String> {
    let need = |value: &Option<String>, field: &str| -> Result<String> {
        value
            .clone()
            .filter(|v| !v.trim().is_empty())
            .ok_or_else(|| {
                muslin_core::MuslinError::InvalidPattern(format!(
                    "action '{}' requires '{field}'",
                    args.action
                ))
            })
    };
    let need_num = |value: Option<f64>, field: &str| -> Result<f64> {
        value.ok_or_else(|| {
            muslin_core::MuslinError::InvalidPattern(format!(
                "action '{}' requires '{field}'",
                args.action
            ))
        })
    };
    match args.action.as_str() {
        "rename" => {
            let name = need(&args.name, "name")?;
            rename_piece(pattern, &args.piece, &name)?;
            Ok(format!("renamed to '{name}'"))
        }
        "duplicate_piece" => {
            let id = need(&args.id, "id")?;
            let name = need(&args.name, "name")?;
            duplicate_piece(pattern, &args.piece, &id, &name)?;
            Ok(format!(
                "duplicated piece '{}' as '{id}' named '{name}'",
                args.piece
            ))
        }
        "mirror_piece" => {
            mirror_piece(pattern, &args.piece)?;
            Ok(format!(
                "mirrored piece '{}' across its vertical centre line",
                args.piece
            ))
        }
        "grade_set" => {
            let base_text = args.base.as_deref().unwrap_or("m");
            let base = base_text
                .trim()
                .to_ascii_lowercase()
                .parse::<GradeSize>()
                .map_err(|err| {
                    muslin_core::MuslinError::InvalidPattern(format!(
                        "action 'grade_set' has an invalid base size '{base_text}': {err}"
                    ))
                })?;
            let sizes: Vec<GradeSize> = match &args.sizes {
                Some(list) if !list.is_empty() => list
                    .iter()
                    .map(|part| {
                        part.trim()
                            .to_ascii_lowercase()
                            .parse::<GradeSize>()
                            .map_err(|err| {
                                muslin_core::MuslinError::InvalidPattern(format!(
                                    "action 'grade_set' has an invalid size '{part}': {err}"
                                ))
                            })
                    })
                    .collect::<Result<Vec<_>>>()?,
                _ => GradeSize::ALL.to_vec(),
            };
            let spacing = args.spacing_mm.unwrap_or(40.0);
            grade_set(pattern, base, &sizes, spacing)?;
            Ok(format!(
                "graded the pattern from {} into {} sizes in one edit",
                base.label(),
                sizes.len()
            ))
        }
        "set_point" => {
            let field = match need(&args.field, "field")?.as_str() {
                "start" => PointField::Start,
                "to" => PointField::To,
                "c1" => PointField::C1,
                "c2" => PointField::C2,
                other => {
                    return Err(muslin_core::MuslinError::InvalidPattern(format!(
                        "unknown point field '{other}' (expected start, to, c1, or c2)"
                    )))
                }
            };
            let x = need_num(args.x, "x")?;
            let y = need_num(args.y, "y")?;
            set_outline_point(
                pattern,
                &args.piece,
                args.segment.as_deref(),
                field,
                Vec2::new(x, y),
            )?;
            Ok(format!("moved point to ({x}, {y})"))
        }
        "add_point" => {
            let segment = need(&args.segment, "segment")?;
            let new_id = add_point(pattern, &args.piece, &segment, args.t.unwrap_or(0.5))?;
            Ok(format!("added point as segment '{new_id}'"))
        }
        "remove_point" => {
            let segment = need(&args.segment, "segment")?;
            remove_point(pattern, &args.piece, &segment)?;
            Ok(format!("removed vertex at end of '{segment}'"))
        }
        "set_segment_kind" => {
            let segment = need(&args.segment, "segment")?;
            let kind = match need(&args.kind, "kind")?.as_str() {
                "line" => SegmentKind::Line,
                "cubic" => SegmentKind::Cubic,
                other => {
                    return Err(muslin_core::MuslinError::InvalidPattern(format!(
                        "unknown segment kind '{other}' (expected line or cubic)"
                    )))
                }
            };
            set_segment_kind(pattern, &args.piece, &segment, kind)?;
            Ok(format!("set '{segment}' to {kind:?}"))
        }
        "add_seam" => {
            let seam_id = need(&args.seam_id, "seam_id")?;
            let segments = args.segments.clone().unwrap_or_default();
            let name = args.seam_name.clone().unwrap_or_else(|| seam_id.clone());
            add_seam(pattern, &args.piece, &seam_id, &name, segments)?;
            Ok(format!("added seam '{seam_id}'"))
        }
        "remove_seam" => {
            let seam_id = need(&args.seam_id, "seam_id")?;
            remove_seam(pattern, &args.piece, &seam_id)?;
            Ok(format!("removed seam '{seam_id}'"))
        }
        "add_internal_line" => {
            let line_id = need(&args.line_id, "line_id")?;
            let kind = match args.line_kind.as_deref().unwrap_or("guide") {
                "guide" => InternalLineKind::Guide,
                "dart" => InternalLineKind::Dart,
                "grainline" => InternalLineKind::Grainline,
                other => {
                    return Err(muslin_core::MuslinError::InvalidPattern(format!(
                        "unknown internal line kind '{other}' (expected guide, dart, or grainline)"
                    )))
                }
            };
            let name = args.line_name.clone().unwrap_or_else(|| line_id.clone());
            add_internal_line(
                pattern,
                &args.piece,
                &line_id,
                &name,
                kind,
                Vec2::new(
                    need_num(args.start_x, "start_x")?,
                    need_num(args.start_y, "start_y")?,
                ),
                Vec2::new(
                    need_num(args.end_x, "end_x")?,
                    need_num(args.end_y, "end_y")?,
                ),
            )?;
            Ok(format!("added internal line '{line_id}'"))
        }
        "add_dart" => {
            let line_id = need(&args.line_id, "line_id")?;
            let name = args.line_name.clone().unwrap_or_else(|| line_id.clone());
            add_dart(
                pattern,
                &args.piece,
                &line_id,
                &name,
                Vec2::new(
                    need_num(args.apex_x, "apex_x")?,
                    need_num(args.apex_y, "apex_y")?,
                ),
                Vec2::new(
                    need_num(args.leg_a_x, "leg_a_x")?,
                    need_num(args.leg_a_y, "leg_a_y")?,
                ),
                Vec2::new(
                    need_num(args.leg_b_x, "leg_b_x")?,
                    need_num(args.leg_b_y, "leg_b_y")?,
                ),
            )?;
            Ok(format!("added full dart '{line_id}'"))
        }
        "set_dart" => {
            let line_id = need(&args.line_id, "line_id")?;
            if args.apex_x.is_none()
                && args.apex_y.is_none()
                && args.leg_a_x.is_none()
                && args.leg_a_y.is_none()
                && args.leg_b_x.is_none()
                && args.leg_b_y.is_none()
                && args.intake_mm.is_none()
            {
                return Err(muslin_core::MuslinError::InvalidPattern(
                    "action 'set_dart' requires apex, leg, or intake_mm fields".to_owned(),
                ));
            }
            let pair = |x: Option<f64>, y: Option<f64>, label: &str| -> Result<Option<Vec2>> {
                match (x, y) {
                    (Some(x), Some(y)) => Ok(Some(Vec2::new(x, y))),
                    (None, None) => Ok(None),
                    _ => Err(muslin_core::MuslinError::InvalidPattern(format!(
                        "action 'set_dart' needs both {label}_x and {label}_y"
                    ))),
                }
            };
            update_dart(
                pattern,
                &args.piece,
                &line_id,
                pair(args.apex_x, args.apex_y, "apex")?,
                pair(args.leg_a_x, args.leg_a_y, "leg_a")?,
                pair(args.leg_b_x, args.leg_b_y, "leg_b")?,
            )?;
            if let Some(intake) = args.intake_mm {
                set_dart_intake(pattern, &args.piece, &line_id, intake)?;
            }
            Ok(format!("updated full dart '{line_id}'"))
        }
        "rotate_dart" => {
            let line_id = need(&args.line_id, "line_id")?;
            let degrees = need_num(args.degrees, "degrees")?;
            rotate_dart(pattern, &args.piece, &line_id, degrees)?;
            Ok(format!("rotated dart '{line_id}' by {degrees} degrees"))
        }
        "transfer_dart" => {
            let line_id = need(&args.line_id, "line_id")?;
            transfer_dart(
                pattern,
                &args.piece,
                &line_id,
                Vec2::new(
                    need_num(args.apex_x, "apex_x")?,
                    need_num(args.apex_y, "apex_y")?,
                ),
                Vec2::new(
                    need_num(args.mouth_x, "mouth_x")?,
                    need_num(args.mouth_y, "mouth_y")?,
                ),
            )?;
            Ok(format!("transferred dart '{line_id}'"))
        }
        "remove_internal_line" => {
            let line_id = need(&args.line_id, "line_id")?;
            remove_internal_line(pattern, &args.piece, &line_id)?;
            Ok(format!("removed internal line '{line_id}'"))
        }
        "set_layer" => {
            let layer = args.layer.ok_or_else(|| {
                muslin_core::MuslinError::InvalidPattern(
                    "action 'set_layer' requires 'layer'".to_owned(),
                )
            })?;
            set_piece_layer(pattern, &args.piece, layer)?;
            Ok(format!("set layer to {layer}"))
        }
        "remove_piece" | "delete_piece" => {
            remove_piece(pattern, &args.piece)?;
            Ok(format!("removed piece '{}'", args.piece))
        }
        "add_tack" => {
            let tack_id = need(&args.tack_id, "tack_id")?;
            let target_piece = need(&args.target_piece, "target_piece")?;
            let target = if args.target_segment.is_some() || args.target_seam.is_some() {
                if args.target_segment.is_some() == args.target_seam.is_some() {
                    return Err(muslin_core::MuslinError::InvalidPattern(
                        "action 'add_tack' edge target needs exactly one of target_segment or target_seam"
                            .to_owned(),
                    ));
                }
                TackTarget::Edge {
                    piece: target_piece,
                    segment: args.target_segment.clone(),
                    seam: args.target_seam.clone(),
                }
            } else if let (Some(x), Some(y)) = (args.line_start_x, args.line_start_y) {
                let Some((x2, y2)) = args
                    .line_end_x
                    .or(args.line_end_y)
                    .map(|_| (args.line_end_x.unwrap_or(x), args.line_end_y.unwrap_or(y)))
                else {
                    return Err(muslin_core::MuslinError::InvalidPattern(
                        "action 'add_tack' line target requires line_end_x and line_end_y"
                            .to_owned(),
                    ));
                };
                TackTarget::Line {
                    piece: target_piece,
                    start: Vec2::new(x, y),
                    end: Vec2::new(x2, y2),
                }
            } else if let (Some(x), Some(y)) = (args.target_x, args.target_y) {
                TackTarget::Point {
                    piece: target_piece,
                    at: Vec2::new(x, y),
                }
            } else {
                return Err(muslin_core::MuslinError::InvalidPattern(
                    "action 'add_tack' requires target_x and target_y, or line_start_x/y and line_end_x/y".to_owned(),
                ));
            };
            let tack = Tack {
                id: tack_id.clone(),
                name: args.tack_name.clone().unwrap_or_else(|| tack_id.clone()),
                piece_a: args.piece.clone(),
                at_a: Vec2::new(
                    need_num(args.point_x, "point_x")?,
                    need_num(args.point_y, "point_y")?,
                ),
                target,
                release_step: args.release_step.map(|step| step as usize),
            };
            add_tack(pattern, tack)?;
            Ok(format!("added tack '{tack_id}'"))
        }
        "set_pin_release" => {
            let pin_id = need(&args.pin_id, "pin_id")?;
            let release = if args.clear == Some(true) {
                None
            } else {
                Some(need_num(args.release_step.map(|v| v as f64), "release_step")? as usize)
            };
            if args.clear == Some(true) && args.release_step.is_some() {
                return Err(muslin_core::MuslinError::InvalidPattern(
                    "action 'set_pin_release' cannot combine clear=true with release_step"
                        .to_owned(),
                ));
            }
            set_pin_release(pattern, &pin_id, release)?;
            Ok(format!("updated pin '{pin_id}'"))
        }
        "set_tack_edge" => {
            let tack_id = need(&args.tack_id, "tack_id")?;
            let target_piece = need(&args.target_piece, "target_piece")?;
            set_tack_edge_target(
                pattern,
                &tack_id,
                &target_piece,
                args.target_segment.as_deref(),
                args.target_seam.as_deref(),
            )?;
            Ok(format!(
                "set tack '{tack_id}' to target a whole edge on piece '{target_piece}'"
            ))
        }
        "set_tack_release" => {
            let tack_id = need(&args.tack_id, "tack_id")?;
            let release = if args.clear == Some(true) {
                None
            } else {
                Some(need_num(args.release_step.map(|v| v as f64), "release_step")? as usize)
            };
            if args.clear == Some(true) && args.release_step.is_some() {
                return Err(muslin_core::MuslinError::InvalidPattern(
                    "action 'set_tack_release' cannot combine clear=true with release_step"
                        .to_owned(),
                ));
            }
            set_tack_release(pattern, &tack_id, release)?;
            Ok(format!("updated tack '{tack_id}'"))
        }
        "remove_tack" => {
            let tack_id = need(&args.tack_id, "tack_id")?;
            remove_tack(pattern, &tack_id)?;
            Ok(format!("removed tack '{tack_id}'"))
        }
        "add_pleat" => {
            let pleat_id = need(&args.pleat_id, "pleat_id")?;
            let pleat = Pleat {
                id: pleat_id.clone(),
                name: args.pleat_name.clone().unwrap_or_else(|| pleat_id.clone()),
                piece: args.piece.clone(),
                start: Vec2::new(
                    need_num(args.start_x, "start_x")?,
                    need_num(args.start_y, "start_y")?,
                ),
                end: Vec2::new(
                    need_num(args.end_x, "end_x")?,
                    need_num(args.end_y, "end_y")?,
                ),
                width_mm: args.width_mm.unwrap_or(50.0),
                depth_mm: args.depth_mm.unwrap_or(15.0),
                kind: parse_pleat_kind(args.pleat_kind.as_deref().unwrap_or("knife")).map_err(
                    |err| {
                        muslin_core::MuslinError::InvalidPattern(match err {
                            ToolFailure::Tool(message) => message,
                            ToolFailure::UnknownTool => "unknown tool".to_owned(),
                        })
                    },
                )?,
                count: args.pleat_count.unwrap_or(1),
                spacing_mm: args.pleat_spacing.unwrap_or(0.0),
                fold_direction: args.pleat_fold_direction.unwrap_or(1),
            };
            add_pleat(pattern, pleat)?;
            Ok(format!("added pleat '{pleat_id}'"))
        }
        "move_dart" => {
            let line_id = need(&args.line_id, "line_id")?;
            let dx = need_num(args.dx_mm, "dx_mm")?;
            let dy = need_num(args.dy_mm, "dy_mm")?;
            move_dart(pattern, &args.piece, &line_id, dx, dy)?;
            Ok(format!("moved dart '{line_id}' by ({dx}, {dy}) mm"))
        }
        "resize_dart" => {
            let line_id = need(&args.line_id, "line_id")?;
            if args.intake_mm.is_none() && args.length_mm.is_none() {
                return Err(muslin_core::MuslinError::InvalidPattern(
                    "action 'resize_dart' requires intake_mm or length_mm".to_owned(),
                ));
            }
            resize_dart(
                pattern,
                &args.piece,
                &line_id,
                args.intake_mm,
                args.length_mm,
            )?;
            Ok(format!("resized dart '{line_id}'"))
        }
        "remove_dart" => {
            let line_id = need(&args.line_id, "line_id")?;
            remove_dart(pattern, &args.piece, &line_id)?;
            Ok(format!("removed dart '{line_id}'"))
        }
        "move_pleat" => {
            let pleat_id = need(&args.pleat_id, "pleat_id")?;
            let dx = need_num(args.dx_mm, "dx_mm")?;
            let dy = need_num(args.dy_mm, "dy_mm")?;
            move_pleat(pattern, &pleat_id, dx, dy)?;
            Ok(format!("moved pleat '{pleat_id}' by ({dx}, {dy}) mm"))
        }
        "resize_pleat" => {
            let pleat_id = need(&args.pleat_id, "pleat_id")?;
            if args.width_mm.is_none() && args.depth_mm.is_none() {
                return Err(muslin_core::MuslinError::InvalidPattern(
                    "action 'resize_pleat' requires width_mm or depth_mm".to_owned(),
                ));
            }
            resize_pleat(pattern, &pleat_id, args.width_mm, args.depth_mm)?;
            Ok(format!("resized pleat '{pleat_id}'"))
        }
        "set_pleat_spacing" => {
            let pleat_id = need(&args.pleat_id, "pleat_id")?;
            let spacing = need_num(args.spacing_mm, "spacing_mm")?;
            set_pleat_spacing(pattern, &pleat_id, spacing)?;
            Ok(format!("set pleat '{pleat_id}' spacing to {spacing} mm"))
        }
        "set_pleat_fold" => {
            let pleat_id = need(&args.pleat_id, "pleat_id")?;
            let kind =
                parse_pleat_kind(args.pleat_kind.as_deref().unwrap_or("knife")).map_err(|err| {
                    muslin_core::MuslinError::InvalidPattern(match err {
                        ToolFailure::Tool(message) => message,
                        ToolFailure::UnknownTool => "unknown tool".to_owned(),
                    })
                })?;
            let direction = args.pleat_fold_direction.unwrap_or(1);
            set_pleat_fold(pattern, &pleat_id, kind, direction)?;
            Ok(format!(
                "set pleat '{pleat_id}' fold to {kind:?} direction {direction}"
            ))
        }
        "remove_pleat" => {
            let pleat_id = need(&args.pleat_id, "pleat_id")?;
            remove_pleat(pattern, &pleat_id)?;
            Ok(format!("removed pleat '{pleat_id}'"))
        }
        other => Err(muslin_core::MuslinError::InvalidPattern(format!(
            "unknown edit_piece action '{other}'"
        ))),
    }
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
    #[serde(default)]
    stage: Option<u32>,
    #[serde(default)]
    start_step: Option<usize>,
    #[serde(default)]
    release_step: Option<usize>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct SewSeamsArgs {
    piece_a: String,
    seam_a: String,
    piece_b: String,
    seam_b: String,
    #[serde(default)]
    name: Option<String>,
    #[serde(default)]
    reverse_b: Option<bool>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct UnsewSeamsArgs {
    id: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct EditRigArgs {
    action: String,
    #[serde(default)]
    joint: Option<String>,
    #[serde(default)]
    name: Option<String>,
    #[serde(default)]
    parent: Option<usize>,
    #[serde(default)]
    root: Option<bool>,
    #[serde(default)]
    x: Option<f64>,
    #[serde(default)]
    y: Option<f64>,
    #[serde(default)]
    z: Option<f64>,
    #[serde(default)]
    id: Option<String>,
    #[serde(default)]
    chain_root: Option<usize>,
    #[serde(default)]
    clip: Option<String>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RetargetRigArgs {
    clip: String,
    #[serde(default)]
    name: Option<String>,
    #[serde(default)]
    source_path: Option<String>,
    #[serde(default)]
    source_rig: Option<Value>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ExportRigArgs {
    #[serde(default)]
    glb_path: Option<String>,
    #[serde(default)]
    gltf_path: Option<String>,
    #[serde(default)]
    json_path: Option<String>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct SetSewingStageArgs {
    id: String,
    stage: u32,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct SetSewingTimingArgs {
    id: String,
    #[serde(default)]
    start_step: Option<usize>,
    #[serde(default)]
    release_step: Option<usize>,
    #[serde(default)]
    clear: Option<bool>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct AutoFitArgs {
    #[serde(default)]
    max_iterations: Option<usize>,
    #[serde(default)]
    steps: Option<usize>,
    #[serde(default)]
    spacing_mm: Option<f64>,
    #[serde(default)]
    substeps: Option<usize>,
    #[serde(default)]
    iterations: Option<usize>,
    #[serde(default)]
    body_size: Option<String>,
    #[serde(default)]
    body_pose: Option<String>,
    #[serde(default)]
    fabric: Option<String>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct DesignPromptArgs {
    prompt: String,
    #[serde(default)]
    name: Option<String>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct DesignSpecArgs {
    spec: GarmentSpec,
    #[serde(default)]
    name: Option<String>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct DesignSketchArgs {
    path: String,
    #[serde(default)]
    name: Option<String>,
    #[serde(default)]
    target_mm: Option<f64>,
    #[serde(default)]
    propose_back: Option<bool>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct AcceptDesignArgs {
    #[serde(default)]
    name: Option<String>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ProposeSewingArgs {
    #[serde(default)]
    tolerance_percent: Option<f64>,
    #[serde(default)]
    apply: Option<bool>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct DesignFlowArgs {
    #[serde(default)]
    max_iterations: Option<usize>,
    #[serde(default)]
    steps: Option<usize>,
    #[serde(default)]
    spacing_mm: Option<f64>,
    #[serde(default)]
    substeps: Option<usize>,
    #[serde(default)]
    iterations: Option<usize>,
    #[serde(default)]
    body_size: Option<String>,
    #[serde(default)]
    body_pose: Option<String>,
    #[serde(default)]
    fabric: Option<String>,
    #[serde(default)]
    frame_stride: Option<usize>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct SearchFabricsArgs {
    #[serde(default)]
    query: Option<String>,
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
    #[serde(default)]
    avatar: Option<bool>,
    #[serde(default)]
    avatar_obj: Option<String>,
    #[serde(default)]
    avatar_gltf: Option<String>,
    #[serde(default)]
    avatar_animation: Option<String>,
    #[serde(default)]
    fabric: Option<String>,
    #[serde(default)]
    thickness_mm: Option<f64>,
    #[serde(default)]
    shear_stiffness: Option<f64>,
    #[serde(default)]
    self_collision: Option<bool>,
    #[serde(default)]
    self_collision_margin_mm: Option<f64>,
    #[serde(default)]
    layer_gap_mm: Option<f64>,
    #[serde(default)]
    wind_speed_m_s: Option<f64>,
    #[serde(default)]
    wind_direction: Option<Vec<f64>>,
    #[serde(default)]
    wind_gust_m_s: Option<f64>,
    #[serde(default)]
    wind_gust_hz: Option<f64>,
    #[serde(default)]
    pressure_pa: Option<f64>,
    #[serde(default)]
    pressure_pieces: Option<Vec<String>>,
    #[serde(default)]
    body_size: Option<String>,
    #[serde(default)]
    body_pose: Option<String>,
    #[serde(default)]
    frame_stride: Option<usize>,
    #[serde(default)]
    avatar_measurements: Option<AvatarMeasurements>,
    #[serde(default)]
    pose_blend: Option<PoseBlend>,
    #[serde(default)]
    piece_fabrics: Option<BTreeMap<String, FabricKind>>,
    #[serde(default)]
    pressure_mode: Option<PressureMode>,
    #[serde(default)]
    solver: Option<SolverKind>,
    #[serde(default)]
    sewing_ramp_steps: Option<usize>,
    #[serde(default)]
    rig_animation: Option<bool>,
    #[serde(default)]
    layer_settings: Option<Vec<LayerSetting>>,
    #[serde(default)]
    body_motion: Option<BodyMotion>,
    #[serde(default)]
    body_motion_cycles: Option<u32>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ImportPatternArgs {
    path: String,
    #[serde(default)]
    output: Option<String>,
    #[serde(default)]
    name: Option<String>,
    #[serde(default)]
    scale: Option<f64>,
    #[serde(default)]
    layer: Option<i32>,
    #[serde(default)]
    sew_matching_edges: Option<bool>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct GradeRulesArgs {
    base: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct GradePatternArgs {
    base: String,
    #[serde(default)]
    size: Option<String>,
    #[serde(default)]
    sizes: Option<Vec<String>>,
    #[serde(default)]
    as_nest: Option<bool>,
    #[serde(default)]
    spacing_mm: Option<f64>,
    #[serde(default)]
    save_path: Option<String>,
    #[serde(default)]
    export_path: Option<String>,
    #[serde(default)]
    apply: Option<bool>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ExportPatternArgs {
    path: String,
    #[serde(default)]
    format: Option<String>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ImportMotionArgs {
    path: String,
    #[serde(default)]
    name: Option<String>,
    #[serde(default)]
    speed: Option<f64>,
    #[serde(default)]
    start_s: Option<f64>,
    #[serde(default)]
    duration_s: Option<f64>,
    #[serde(default)]
    sample_fps: Option<f64>,
    #[serde(default)]
    clip_name: Option<String>,
    #[serde(default)]
    result_path: Option<String>,
    #[serde(default)]
    output_path: Option<String>,
    #[serde(default)]
    save_path: Option<String>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RetimeMotionArgs {
    input: String,
    output: String,
    #[serde(default)]
    speed: Option<f64>,
    #[serde(default)]
    start_s: Option<f64>,
    #[serde(default)]
    duration_s: Option<f64>,
    #[serde(default)]
    sample_fps: Option<f64>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct BlendMotionArgs {
    path_a: String,
    path_b: String,
    weight: f64,
    #[serde(default)]
    name: Option<String>,
    #[serde(default)]
    output: Option<String>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ApplyMotionArgs {
    motion_path: String,
    result_path: String,
    #[serde(default)]
    output_path: Option<String>,
    #[serde(default)]
    clip_name: Option<String>,
    #[serde(default)]
    speed: Option<f64>,
    #[serde(default)]
    start_s: Option<f64>,
    #[serde(default)]
    duration_s: Option<f64>,
    #[serde(default)]
    sample_fps: Option<f64>,
}

fn motion_summary(clip: &muslin_core::MotionClip) -> Value {
    json!({
        "name": clip.name,
        "source_format": clip.source_format,
        "source_joint_count": clip.source_joint_count,
        "source_frame_count": clip.source_frame_count,
        "fps": clip.fps,
        "duration_s": clip.duration_s,
        "keys": clip.times_s.len(),
        "joints": clip.joint_names,
        "tracks": clip.tracks.len(),
        "first_times_s": clip.times_s.first().copied(),
        "last_times_s": clip.times_s.last().copied(),
    })
}

fn load_motion_path(path: &Path) -> std::result::Result<muslin_core::MotionClip, ToolFailure> {
    let extension = path
        .extension()
        .and_then(|ext| ext.to_str())
        .map(str::to_ascii_lowercase)
        .unwrap_or_default();
    if extension == "json" {
        load_motion_clip(path).map_err(|err| ToolFailure::Tool(err.to_string()))
    } else {
        import_motion_file(path, None).map_err(|err| ToolFailure::Tool(err.to_string()))
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RunRegressionArgs {
    #[serde(default)]
    dir: Option<String>,
    #[serde(default)]
    runs: Option<usize>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct GenerateArgs {
    #[serde(default)]
    prompt: Option<String>,
    #[serde(default)]
    spec: Option<GarmentSpec>,
    #[serde(default)]
    steps: Option<usize>,
    #[serde(default)]
    spacing_mm: Option<f64>,
    #[serde(default)]
    substeps: Option<usize>,
    #[serde(default)]
    iterations: Option<usize>,
    #[serde(default)]
    body_size: Option<String>,
    #[serde(default)]
    body_pose: Option<String>,
    #[serde(default)]
    fit_iterations: Option<usize>,
    #[serde(default)]
    frame_stride: Option<usize>,
    #[serde(default)]
    target_edge_mm: Option<f64>,
    #[serde(default)]
    uv_method: Option<String>,
    #[serde(default)]
    texture_pattern: Option<String>,
    #[serde(default)]
    texture_size: Option<u32>,
    #[serde(default)]
    base_color: Option<String>,
    #[serde(default)]
    accent_color: Option<String>,
    #[serde(default)]
    stripe_width: Option<f64>,
    #[serde(default)]
    stripe_spacing: Option<f64>,
    #[serde(default)]
    retopo_mode: Option<String>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct GenerateSketchArgs {
    path: String,
    #[serde(default)]
    target_mm: Option<f64>,
    #[serde(default)]
    propose_back: Option<bool>,
    #[serde(default)]
    steps: Option<usize>,
    #[serde(default)]
    spacing_mm: Option<f64>,
    #[serde(default)]
    substeps: Option<usize>,
    #[serde(default)]
    iterations: Option<usize>,
    #[serde(default)]
    body_size: Option<String>,
    #[serde(default)]
    body_pose: Option<String>,
    #[serde(default)]
    fit_iterations: Option<usize>,
    #[serde(default)]
    frame_stride: Option<usize>,
    #[serde(default)]
    target_edge_mm: Option<f64>,
    #[serde(default)]
    uv_method: Option<String>,
    #[serde(default)]
    texture_pattern: Option<String>,
    #[serde(default)]
    texture_size: Option<u32>,
    #[serde(default)]
    base_color: Option<String>,
    #[serde(default)]
    accent_color: Option<String>,
    #[serde(default)]
    stripe_width: Option<f64>,
    #[serde(default)]
    stripe_spacing: Option<f64>,
    #[serde(default)]
    retopo_mode: Option<String>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RetopologizeMeshArgs {
    #[serde(default)]
    target_edge_mm: Option<f64>,
    #[serde(default)]
    target_quads: Option<usize>,
    #[serde(default)]
    uv_method: Option<String>,
    #[serde(default)]
    mode: Option<String>,
    #[serde(default)]
    relax_iterations: Option<usize>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct UvEdgeArgs {
    a: u32,
    b: u32,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct UvMoveIslandArgs {
    island: usize,
    dx: f64,
    dy: f64,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct UvRotateIslandArgs {
    island: usize,
    degrees: f64,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct UvScaleIslandArgs {
    island: usize,
    factor: f64,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct AddNotchArgs {
    piece: String,
    segment: String,
    t: f64,
    #[serde(default)]
    kind: Option<String>,
    #[serde(default)]
    depth_mm: Option<f64>,
    #[serde(default)]
    label: Option<String>,
    #[serde(default)]
    id: Option<String>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct SetNotchArgs {
    id: String,
    #[serde(default)]
    segment: Option<String>,
    #[serde(default)]
    t: Option<f64>,
    #[serde(default)]
    kind: Option<String>,
    #[serde(default)]
    depth_mm: Option<f64>,
    #[serde(default)]
    label: Option<String>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RemoveNotchArgs {
    id: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct SetSeamAllowanceArgs {
    piece: String,
    #[serde(default)]
    segment: Option<String>,
    allow_mm: f64,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct UnwrapUvArgs {
    #[serde(default)]
    uv_method: Option<String>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct BakeTextureArgs {
    #[serde(default)]
    pattern: Option<String>,
    #[serde(default)]
    size: Option<u32>,
    #[serde(default)]
    base_color: Option<String>,
    #[serde(default)]
    accent_color: Option<String>,
    #[serde(default)]
    stripe_width: Option<f64>,
    #[serde(default)]
    stripe_spacing: Option<f64>,
    #[serde(default)]
    uv_method: Option<String>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ExportTexturedMeshArgs {
    path: String,
    format: String,
    #[serde(default)]
    texture_pattern: Option<String>,
    #[serde(default)]
    texture_size: Option<u32>,
    #[serde(default)]
    base_color: Option<String>,
    #[serde(default)]
    accent_color: Option<String>,
    #[serde(default)]
    stripe_width: Option<f64>,
    #[serde(default)]
    stripe_spacing: Option<f64>,
    #[serde(default)]
    uv_method: Option<String>,
    #[serde(default)]
    target_edge_mm: Option<f64>,
    #[serde(default)]
    target_quads: Option<usize>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ExportMeshArgs {
    path: String,
    format: String,
    #[serde(default)]
    mesh_state: Option<String>,
    #[serde(default)]
    include_uvs: Option<bool>,
    #[serde(default)]
    include_animation: Option<bool>,
    #[serde(default)]
    include_colors: Option<bool>,
    #[serde(default)]
    include_materials: Option<bool>,
    #[serde(default)]
    uv_mode: Option<String>,
    #[serde(default)]
    decimate: Option<usize>,
    #[serde(default)]
    remesh: Option<String>,
    #[serde(default)]
    remesh_edge_mm: Option<f64>,
    #[serde(default)]
    frame_prefix: Option<String>,
    #[serde(default)]
    retopo_quads: Option<usize>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ImportMeshArgs {
    path: String,
    #[serde(default)]
    output: Option<String>,
    #[serde(default)]
    format: Option<String>,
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

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RenderViewportArgs {
    path: String,
    #[serde(default)]
    width: Option<u32>,
    #[serde(default)]
    height: Option<u32>,
    #[serde(default)]
    yaw_deg: Option<f32>,
    #[serde(default)]
    pitch_deg: Option<f32>,
    #[serde(default)]
    distance_m: Option<f32>,
    #[serde(default)]
    target_y_m: Option<f32>,
    #[serde(default)]
    fov_deg: Option<f32>,
    #[serde(default)]
    show_avatar: Option<bool>,
    #[serde(default)]
    show_floor: Option<bool>,
    #[serde(default)]
    camera_preset: Option<String>,
    #[serde(default)]
    orthographic: Option<bool>,
    #[serde(default)]
    fit_to_garment: Option<bool>,
    #[serde(default)]
    lighting: Option<String>,
    #[serde(default)]
    background: Option<String>,
    #[serde(default)]
    floor_style: Option<String>,
    #[serde(default)]
    fabric: Option<String>,
    #[serde(default)]
    overlays: Option<Vec<String>>,
    #[serde(default)]
    selected_piece: Option<usize>,
    #[serde(default)]
    turntable_frames: Option<u32>,
    #[serde(default)]
    turntable_dir: Option<String>,
    #[serde(default)]
    turntable_prefix: Option<String>,
}

fn camera_with_preset(
    mut camera: muslin_render::Camera,
    preset: &str,
) -> std::result::Result<muslin_render::Camera, ToolFailure> {
    let preset: muslin_render::CameraPreset = preset.parse().map_err(ToolFailure::Tool)?;
    camera.apply_preset(preset);
    Ok(camera)
}

fn draft_json(draft: &DesignDraft) -> std::result::Result<Value, ToolFailure> {
    let summary = draft
        .pattern
        .summary()
        .map_err(|err| ToolFailure::Tool(err.to_string()))?;
    Ok(json!({
        "source": draft.source,
        "spec": draft.spec,
        "understanding": draft.understanding,
        "review": draft.review_lines(),
        "pattern": draft.pattern,
        "pattern_summary": summary,
        "sewing_plan": draft.sewing_plan,
        "validation": draft.validation,
        "repairs": draft.repairs,
        "accepted": false
    }))
}

fn draft_from_pattern(pattern: &Pattern) -> std::result::Result<DesignDraft, ToolFailure> {
    let plan = propose_sewing(pattern);
    let summary = pattern
        .summary()
        .map_err(|err| ToolFailure::Tool(err.to_string()))?;
    Ok(DesignDraft {
        schema_version: 1,
        source: DesignSource::Spec,
        spec: None,
        understanding: DesignUnderstanding {
            prompt: String::new(),
            fields: Vec::new(),
            assumptions: Vec::new(),
            unrecognized: Vec::new(),
            summary: format!("Current pattern '{}'", pattern.name),
        },
        pattern: pattern.clone(),
        sewing_plan: plan,
        validation: ValidationReport {
            validated: true,
            piece_count: summary.piece_count,
            sewing_count: summary.sewing_count,
            repairs: Vec::new(),
        },
        repairs: Vec::new(),
    })
}

const DEFAULT_MCP_TEXTURE_SIZE: u32 = 512;

fn parse_hex_color(field: &str, value: &str) -> std::result::Result<[u8; 3], ToolFailure> {
    let text = value.trim();
    let hex = text.strip_prefix('#').unwrap_or(text);
    if hex.len() != 6 || !hex.chars().all(|c| c.is_ascii_hexdigit()) {
        return Err(ToolFailure::Tool(format!(
            "Invalid color '{value}' for '{field}': expected 6 hex digits such as #566e94"
        )));
    }
    let parse = |range: std::ops::Range<usize>| {
        u8::from_str_radix(&hex[range], 16)
            .map_err(|_| ToolFailure::Tool(format!("Invalid color '{value}' for '{field}'")))
    };
    Ok([parse(0..2)?, parse(2..4)?, parse(4..6)?])
}

fn paint_from_parts(
    pattern: Option<&str>,
    size: Option<u32>,
    base_color: Option<&str>,
    accent_color: Option<&str>,
    stripe_width: Option<f64>,
    stripe_spacing: Option<f64>,
    default_size: u32,
) -> std::result::Result<FabricPaint, ToolFailure> {
    let mut paint = FabricPaint {
        size: size.unwrap_or(default_size),
        ..FabricPaint::default()
    };
    if let Some(value) = pattern {
        paint.pattern =
            FabricPattern::parse(value).map_err(|err| ToolFailure::Tool(err.to_string()))?;
    }
    if let Some(value) = base_color {
        paint.base_color = parse_hex_color("base_color", value)?;
    }
    if let Some(value) = accent_color {
        paint.accent_color = parse_hex_color("accent_color", value)?;
    }
    if let Some(value) = stripe_width {
        paint.stripe_width = value;
    }
    if let Some(value) = stripe_spacing {
        paint.stripe_spacing = value;
    }
    paint
        .validate()
        .map_err(|err| ToolFailure::Tool(err.to_string()))?;
    Ok(paint)
}

fn parse_uv_method(value: Option<&str>) -> std::result::Result<UvMethod, ToolFailure> {
    match value {
        Some(value) => UvMethod::parse(value).map_err(|err| ToolFailure::Tool(err.to_string())),
        None => Ok(UvMethod::SeamAware),
    }
}

#[allow(clippy::too_many_arguments)]
fn build_generate_options(
    fit_iterations: Option<usize>,
    steps: Option<usize>,
    spacing_mm: Option<f64>,
    substeps: Option<usize>,
    iterations: Option<usize>,
    body_size: Option<&str>,
    body_pose: Option<&str>,
    frame_stride: Option<usize>,
    target_edge_mm: Option<f64>,
    uv_method: Option<&str>,
    texture_pattern: Option<&str>,
    texture_size: Option<u32>,
    base_color: Option<&str>,
    accent_color: Option<&str>,
    stripe_width: Option<f64>,
    stripe_spacing: Option<f64>,
    retopo_mode: Option<&str>,
) -> std::result::Result<GenerateOptions, ToolFailure> {
    let mut options = GenerateOptions::default();
    let fit_iterations = fit_iterations.unwrap_or(2);
    if fit_iterations > 4 {
        return Err(ToolFailure::Tool(
            "fit_iterations must be in [0, 4]".to_owned(),
        ));
    }
    options.flow.max_iterations = fit_iterations;
    if let Some(value) = steps {
        if value == 0 {
            return Err(ToolFailure::Tool("steps must be at least 1".to_owned()));
        }
        options.flow.sim.steps = value;
    }
    if let Some(value) = spacing_mm {
        if !(2.0..=200.0).contains(&value) {
            return Err(ToolFailure::Tool(
                "spacing_mm must be in [2, 200] millimetres".to_owned(),
            ));
        }
        options.flow.sim.spacing_mm = value;
    }
    if let Some(value) = substeps {
        if value == 0 {
            return Err(ToolFailure::Tool("substeps must be at least 1".to_owned()));
        }
        options.flow.sim.substeps = value;
    }
    if let Some(value) = iterations {
        if value == 0 {
            return Err(ToolFailure::Tool(
                "iterations must be at least 1".to_owned(),
            ));
        }
        options.flow.sim.iterations = value;
    }
    if let Some(value) = body_size {
        options.flow.sim.body_size = value
            .parse::<BodySize>()
            .map_err(|err| ToolFailure::Tool(err.to_string()))?;
    }
    if let Some(value) = body_pose {
        options.flow.sim.body_pose = value
            .parse::<BodyPose>()
            .map_err(|err| ToolFailure::Tool(err.to_string()))?;
    }
    options.flow.frame_stride = frame_stride.unwrap_or(0);
    let edge = target_edge_mm.unwrap_or(25.0);
    if !(2.0..=500.0).contains(&edge) {
        return Err(ToolFailure::Tool(
            "target_edge_mm must be in [2, 500] millimetres".to_owned(),
        ));
    }
    options.target_edge_mm = Some(edge);
    options.uv_method = parse_uv_method(uv_method)?;
    if let Some(value) = retopo_mode {
        options.retopo_mode =
            RetopoMode::parse(value).map_err(|err| ToolFailure::Tool(err.to_string()))?;
    }
    options.texture = paint_from_parts(
        texture_pattern,
        texture_size,
        base_color,
        accent_color,
        stripe_width,
        stripe_spacing,
        DEFAULT_MCP_TEXTURE_SIZE,
    )?;
    Ok(options)
}

fn uv_edit_report(
    changed: bool,
    document: &UvEditDocument,
    layout: &UvLayout,
    overlap: &UvOverlapReport,
) -> Value {
    let islands: Vec<Value> = layout
        .islands
        .iter()
        .enumerate()
        .map(|(index, info)| {
            let transform = document.island_transform(index);
            json!({
                "index": index,
                "piece": info.piece,
                "triangle_count": info.triangle_count,
                "vertex_count": info.vertex_count,
                "flatten": info.flatten,
                "atlas_width": info.atlas_width,
                "atlas_height": info.atlas_height,
                "rotated": info.rotated,
                "transform": {
                    "offset": transform.offset,
                    "rotation_deg": transform.rotation_deg,
                    "scale": transform.scale,
                },
            })
        })
        .collect();
    let badge = if overlap.overlap_free {
        "overlap-free".to_owned()
    } else {
        format!("{} overlapping pair(s)", overlap.overlapping_pairs)
    };
    json!({
        "changed": changed,
        "manual_seams": document.manual_seams,
        "manual_seam_count": document.manual_seams.len(),
        "island_count": layout.island_count,
        "islands": islands,
        "overlap": overlap_json(overlap),
        "overlap_free": overlap.overlap_free,
        "overlap_badge": badge,
        "undo_depth": document.undo.len(),
        "redo_depth": document.redo.len(),
        "uv": uv_json(layout, overlap),
    })
}

fn overlap_json(report: &UvOverlapReport) -> Value {
    json!({
        "overlap_free": report.overlap_free,
        "overlapping_pairs": report.overlapping_pairs,
        "overlapping_islands": report.overlapping_islands,
        "checked_islands": report.checked_islands,
    })
}

fn uv_json(layout: &UvLayout, overlap: &UvOverlapReport) -> Value {
    json!({
        "method": layout.method.to_string(),
        "island_count": layout.island_count,
        "seam_cut_edges": layout.seam_cut_edges,
        "boundary_cut_edges": layout.boundary_cut_edges,
        "atlas_padding": layout.atlas_padding,
        "atlas_coverage": layout.atlas_coverage,
        "fallback_count": layout.fallback_count,
        "stats": layout.stats,
        "overlap_free": overlap.overlap_free,
        "overlapping_pairs": overlap.overlapping_pairs,
        "overlapping_islands": overlap.overlapping_islands,
        "checked_islands": overlap.checked_islands,
    })
}

fn retopo_json(mesh: &RetopoMesh) -> Value {
    json!({
        "target_edge_mm": mesh.target_edge_mm,
        "mean_edge_mm": mesh.mean_edge_mm,
        "target_quads": mesh.target_quads,
        "quads": mesh.quads.len(),
        "triangles": mesh.triangles.len(),
        "vertices": mesh.positions_m.len(),
        "quad_coverage": mesh.quad_coverage(),
        "quad_only": mesh.quad_only,
        "source_triangles": mesh.source_triangle_count,
        "uv_method": mesh.uv_method.to_string(),
        "uv_atlas_size_mm": mesh.uv_atlas_size_mm,
        "mode": mesh.mode.to_string(),
        "quad_ratio": mesh.quad_coverage(),
        "loop_count": mesh.loop_count,
        "boundary_edges": mesh.boundary_edges,
        "surface_distance_mean_mm": mesh.surface_distance_mean_mm,
        "surface_distance_max_mm": mesh.surface_distance_max_mm,
        "field_alignment_deg": mesh.field_alignment_deg,
    })
}

fn texture_png_checksum(texture: &BakedTexture) -> String {
    let mut hash = 0xcbf2_9ce4_8422_2325u64;
    for &byte in &texture.png_rgb {
        hash ^= byte as u64;
        hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
    }
    format!("{hash:016x}")
}

fn texture_json(texture: &BakedTexture) -> Value {
    json!({
        "pattern": texture.pattern.to_string(),
        "pattern_label": texture.pattern.label(),
        "width": texture.width,
        "height": texture.height,
        "base_color": texture.base_color,
        "accent_color": texture.accent_color,
        "png_bytes": texture.png_rgb.len(),
        "png_checksum": texture_png_checksum(texture),
        "covered_fraction": texture.covered_fraction,
    })
}

fn steps_json(generated: &GeneratedDesign) -> Value {
    Value::Array(
        generated
            .steps
            .iter()
            .map(|step| {
                json!({
                    "id": step.id,
                    "label": step.label,
                    "status": step.status,
                    "summary": step.summary,
                    "metrics": step.metrics.iter().map(|metric| json!({
                        "label": metric.label,
                        "value": metric.value,
                    })).collect::<Vec<_>>(),
                })
            })
            .collect(),
    )
}

fn generated_report(generated: &GeneratedDesign) -> std::result::Result<Value, ToolFailure> {
    let summary = generated
        .flow
        .pattern
        .summary()
        .map_err(|err| ToolFailure::Tool(err.to_string()))?;
    let source_kind = match &generated.draft.source {
        DesignSource::Prompt { .. } => "prompt",
        DesignSource::Spec => "spec",
        DesignSource::Sketch { .. } => "sketch",
    };
    let pieces: Vec<Value> = generated
        .flow
        .pattern
        .pieces
        .iter()
        .map(|piece| {
            json!({
                "id": piece.id,
                "name": piece.name,
                "layer": piece.layer,
            })
        })
        .collect();
    Ok(json!({
        "source_kind": source_kind,
        "source": generated.draft.source,
        "spec": generated.spec,
        "understanding": generated.draft.understanding,
        "trace": generated.trace,
        "pattern": {
            "name": summary.name,
            "piece_count": summary.piece_count,
            "sewing_count": summary.sewing_count,
            "pieces": pieces,
            "summary": summary,
        },
        "steps": steps_json(generated),
        "fit": {
            "score": generated.flow.fit_report.best_fit_score,
            "ok": generated.flow.fit_report.best_fit_ok,
            "best_iteration": generated.flow.fit_report.best_iteration,
            "iterations": generated.flow.fit_report.iterations.len(),
            "fitting_time_ms": generated.flow.fit_report.fitting_time_ms,
            "simulation_time_ms": generated.flow.fit_report.simulation_time_ms,
            "decision": generated.flow.fit_report.decision,
            "simulation": generated.flow.fit_report.simulation,
        },
        "simulation": generated.flow.result.summary,
        "retopo": retopo_json(&generated.retopo),
        "uv": uv_json(&generated.retopo.uv_layout, &generated.uv_overlap),
        "texture": texture_json(&generated.texture),
        "total_ms": generated.total_ms,
        "stale": false,
    }))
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
            "description": "Create a new in-memory pattern from a built-in template ('drape', 'panel', 'tshirt', 'layered', 'stack', or 'ensemble' with block-based shirt, pleated skirt, trims, and seams for the avatar). Replaces the current pattern and clears any simulation.",
            "inputSchema": object_schema(json!({
                "template": { "type": "string", "enum": ["drape", "panel", "tshirt", "layered", "stack", "ensemble"], "default": "drape", "description": "Template to create." },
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
            "name": "edit_piece",
            "description": "Edit a piece: rename, duplicate under a new id and name, mirror in place across its vertical centre line, grade the whole pattern into an all-sizes nest in one edit (action grade_set), move an outline point, add or remove a point, convert a segment between line and cubic, add or remove a seam line, add or remove an internal line (guide, dart, grainline), add/edit/rotate/transfer a full two-leg dart (apex, legs, intake), set its collision layer, remove the piece, add/remove a tack or pleat, or set/clear a pin or tack release step. Marks any existing simulation as stale.",
            "inputSchema": object_schema(json!({
                "piece": { "type": "string", "description": "Piece identifier. Required except for grade_set, which grades the whole pattern (ignored there)." },
                "action": { "type": "string", "enum": ["rename", "duplicate_piece", "mirror_piece", "grade_set", "set_point", "add_point", "remove_point", "set_segment_kind", "add_seam", "remove_seam", "add_internal_line", "add_dart", "set_dart", "rotate_dart", "transfer_dart", "move_dart", "resize_dart", "remove_dart", "remove_internal_line", "set_layer", "remove_piece", "add_tack", "remove_tack", "set_tack_edge", "set_pin_release", "set_tack_release", "add_pleat", "move_pleat", "resize_pleat", "set_pleat_spacing", "set_pleat_fold", "remove_pleat"], "description": "Edit operation to apply." },
                "name": { "type": "string", "description": "New piece name for rename or duplicate_piece." },
                "id": { "type": "string", "description": "New unique piece id for duplicate_piece." },
                "base": { "type": "string", "enum": ["xs", "s", "m", "l", "xl", "xxl"], "default": "m", "description": "Base size for grade_set." },
                "sizes": { "type": "array", "items": { "type": "string", "enum": ["xs", "s", "m", "l", "xl", "xxl"] }, "description": "Target sizes for grade_set (default: all six sizes XS-XXL)." },
                "segment": { "type": "string", "description": "Outline segment id for point and segment actions." },
                "field": { "type": "string", "enum": ["start", "to", "c1", "c2"], "description": "Point to move for set_point." },
                "x": { "type": "number", "description": "New X in millimetres for set_point." },
                "y": { "type": "number", "description": "New Y in millimetres for set_point." },
                "t": { "type": "number", "minimum": 0.001, "maximum": 0.999, "default": 0.5, "description": "Split parameter for add_point." },
                "kind": { "type": "string", "enum": ["line", "cubic"], "description": "Target geometry for set_segment_kind." },
                "seam_id": { "type": "string", "description": "Seam line id for add_seam or remove_seam." },
                "seam_name": { "type": "string", "description": "Display name for add_seam." },
                "segments": { "type": "array", "items": { "type": "string" }, "description": "Outline segment ids for add_seam." },
                "line_id": { "type": "string", "description": "Internal line id for add_internal_line or remove_internal_line." },
                "line_name": { "type": "string", "description": "Display name for add_internal_line." },
                "line_kind": { "type": "string", "enum": ["guide", "dart", "grainline"], "default": "guide", "description": "Internal line kind." },
                "start_x": { "type": "number", "description": "Internal line start X in millimetres." },
                "start_y": { "type": "number", "description": "Internal line start Y in millimetres." },
                "end_x": { "type": "number", "description": "Internal line end X in millimetres." },
                "end_y": { "type": "number", "description": "Internal line or pleat end Y in millimetres." },
                "layer": { "type": "integer", "minimum": -1000, "maximum": 1000, "description": "Layer order for set_layer; higher layers sit outside lower layers." },
                "tack_id": { "type": "string", "description": "Tack id for add_tack or remove_tack." },
                "tack_name": { "type": "string", "description": "Display name for add_tack." },
                "point_x": { "type": "number", "description": "Tacked point X on the piece in millimetres." },
                "point_y": { "type": "number", "description": "Tacked point Y on the piece in millimetres." },
                "target_piece": { "type": "string", "description": "Target piece for add_tack." },
                "target_x": { "type": "number", "description": "Target point X for add_tack." },
                "target_y": { "type": "number", "description": "Target point Y for add_tack." },
                "line_start_x": { "type": "number", "description": "Target line start X for add_tack." },
                "line_start_y": { "type": "number", "description": "Target line start Y for add_tack." },
                "line_end_x": { "type": "number", "description": "Target line end X for add_tack." },
                "line_end_y": { "type": "number", "description": "Target line end Y for add_tack." },
                "target_segment": { "type": "string", "description": "Outline segment id for an edge-target tack: the tack targets that whole outline edge of target_piece." },
                "target_seam": { "type": "string", "description": "Seam line id for an edge-target tack: the tack targets that whole seam line of target_piece." },
                "pleat_id": { "type": "string", "description": "Pleat id for add_pleat or remove_pleat." },
                "pleat_name": { "type": "string", "description": "Display name for add_pleat." },
                "width_mm": { "type": "number", "description": "Pleat width in millimetres (default 50)." },
                "depth_mm": { "type": "number", "description": "Pleat fold depth in millimetres (default 15)." },
                "pleat_kind": { "type": "string", "enum": ["knife", "box"], "default": "knife", "description": "Pleat construction for add_pleat: knife folds to one side, box spreads to both sides." },
                "pleat_count": { "type": "integer", "minimum": 1, "maximum": 64, "default": 1, "description": "Number of parallel pleats repeated at the pitch for add_pleat." },
                "pleat_spacing": { "type": "number", "minimum": 0, "description": "Pitch between repeated pleats in millimetres for add_pleat (0 uses width_mm)." },
                "pleat_fold_direction": { "type": "integer", "minimum": -1, "maximum": 1, "default": 1, "description": "Knife pleat fold side for add_pleat or set_pleat_fold: +1 folds to one side, -1 folds to the opposite side; box pleats fold to both sides." },
                "dx_mm": { "type": "number", "description": "X translation in millimetres for move_dart or move_pleat." },
                "dy_mm": { "type": "number", "description": "Y translation in millimetres for move_dart or move_pleat." },
                "length_mm": { "type": "number", "minimum": 1, "description": "New dart length in millimetres for resize_dart." },
                "spacing_mm": { "type": "number", "minimum": 0, "description": "Pitch between repeated pleats in millimetres for set_pleat_spacing (0 uses width_mm), or the gap between size nests in millimetres for grade_set (default 40)." },
                "apex_x": { "type": "number", "description": "Dart apex X in millimetres for add_dart, set_dart, or transfer_dart." },
                "apex_y": { "type": "number", "description": "Dart apex Y in millimetres for add_dart, set_dart, or transfer_dart." },
                "leg_a_x": { "type": "number", "description": "First dart leg end X in millimetres for add_dart or set_dart." },
                "leg_a_y": { "type": "number", "description": "First dart leg end Y in millimetres for add_dart or set_dart." },
                "leg_b_x": { "type": "number", "description": "Second dart leg end X in millimetres for add_dart or set_dart." },
                "leg_b_y": { "type": "number", "description": "Second dart leg end Y in millimetres for add_dart or set_dart." },
                "mouth_x": { "type": "number", "description": "New dart mouth centre X in millimetres for transfer_dart." },
                "mouth_y": { "type": "number", "description": "New dart mouth centre Y in millimetres for transfer_dart." },
                "intake_mm": { "type": "number", "minimum": 1, "description": "Dart intake width in millimetres for set_dart." },
                "degrees": { "type": "number", "description": "Rotation around the dart apex in degrees for rotate_dart (positive is counter-clockwise)." },
                "pin_id": { "type": "string", "description": "Pin group id for set_pin_release." },
                "release_step": { "type": "integer", "minimum": 1, "description": "Release step for add_tack, set_pin_release, or set_tack_release (1-based). Omit for never." },
                "clear": { "type": "boolean", "default": false, "description": "Clear the release step for set_pin_release or set_tack_release." }
            }), &["piece", "action"])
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
                "reverse_b": { "type": "boolean", "default": false, "description": "Reverse seam B before pairing points." },
                "stage": { "type": "integer", "minimum": 0, "maximum": 999, "default": 0, "description": "Sewing stage; 0 is sewn first and higher stages are sewn later." },
                "start_step": { "type": "integer", "minimum": 1, "description": "Explicit first simulation step at which this relation sews; overrides the stage schedule." },
                "release_step": { "type": "integer", "minimum": 2, "description": "Explicit step after which this relation is released; stitches are active before it." }
            }), &["id", "piece_a", "seam_a", "piece_b", "seam_b"])
        }),
        json!({
            "name": "remove_sewing",
            "description": "Remove a sewing relation by identifier. Marks any existing simulation as stale.",
            "inputSchema": object_schema(json!({
                "id": { "type": "string", "description": "Sewing relation identifier to remove." }
            }), &["id"])
        }),
        json!({
            "name": "set_sewing_stage",
            "description": "Set the sewing stage of a sewing relation. Stage 0 is sewn first; when a pattern has more than one stage the solver sews later stages after earlier ones. Marks any existing simulation as stale.",
            "inputSchema": object_schema(json!({
                "id": { "type": "string", "description": "Sewing relation identifier." },
                "stage": { "type": "integer", "minimum": 0, "maximum": 999, "description": "Sewing stage (0 is sewn first)." }
            }), &["id", "stage"])
        }),
        json!({
            "name": "set_sewing_timing",
            "description": "Set explicit sewing timing for a sewing relation: start_step overrides the stage schedule, and release_step removes the stitches after that step (basting or temporary tack). Pass clear=true to return to the stage schedule with no release. Marks any existing simulation as stale.",
            "inputSchema": object_schema(json!({
                "id": { "type": "string", "description": "Sewing relation identifier." },
                "start_step": { "type": "integer", "minimum": 1, "description": "Explicit first simulation step (1-based)." },
                "release_step": { "type": "integer", "minimum": 2, "description": "Step after which the stitches are released; must be greater than start_step when both are set." },
                "clear": { "type": "boolean", "default": false, "description": "Clear both timing bounds and return to the stage schedule." }
            }), &["id"])
        }),
        json!({
            "name": "validate_pattern",
            "description": "Validate the active pattern and return every problem with the piece and outline segment that caused it. Does not change the pattern or simulation.",
            "inputSchema": object_schema(json!({}), &[])
        }),
        json!({
            "name": "pattern_library",
            "description": "List, save, open, or remove reusable patterns in the user pattern library (default folder: MUSLIN_LIBRARY or ~/.muslin/patterns). Opening a library pattern replaces the active pattern and clears the simulation.",
            "inputSchema": object_schema(json!({
                "action": { "type": "string", "enum": ["list", "save", "open", "remove"], "description": "Library action." },
                "name": { "type": "string", "description": "Library name, slug, or file name (required for open and remove; optional override for save)." },
                "path": { "type": "string", "description": "Pattern file to save (default: the active pattern)." },
                "dir": { "type": "string", "description": "Library folder override." },
                "force": { "type": "boolean", "default": false, "description": "Overwrite an existing library pattern on save." }
            }), &["action"])
        }),
        json!({
            "name": "design_from_prompt",
            "description": "Offline deterministic design assistant: parse a plain-text garment prompt into a structured spec, field-by-field understanding, validated parametric pattern pieces, and an automatic sewing proposal with a length-mismatch report. Stores the result as a review draft; the current pattern and simulation are not changed until accept_design is called.",
            "inputSchema": object_schema(json!({
                "prompt": { "type": "string", "description": "Garment prompt, for example 'pleated midi skirt in denim'." },
                "name": { "type": "string", "description": "Optional pattern name override." }
            }), &["prompt"])
        }),
        json!({
            "name": "design_from_spec",
            "description": "Build a validated pattern draft from a structured garment specification supplied by an external agent. Supported garments: tshirt, shirt, dress, skirt, trousers, hoodie, jacket, coat. Stores a review draft until accept_design is called.",
            "inputSchema": object_schema(json!({
                "spec": {
                    "type": "object",
                    "description": "Structured garment spec. Unknown fields are rejected.",
                    "properties": {
                        "garment": { "type": "string", "enum": ["tshirt", "shirt", "dress", "skirt", "trousers", "hoodie", "jacket", "coat"] },
                        "length": { "type": "string", "enum": ["cropped", "waist", "hip", "short", "knee", "midi", "long", "ankle", "maxi"] },
                        "fit": { "type": "string", "enum": ["fitted", "regular", "straight", "relaxed", "oversized", "aline", "pleated"] },
                        "sleeves": { "type": "string", "enum": ["sleeveless", "short", "elbow", "three_quarter", "long"] },
                        "neckline": { "type": "string", "enum": ["not_applicable", "crew", "v_neck", "scoop", "boat", "square", "mock", "halter"] },
                        "collar": { "type": "string", "enum": ["none", "shirt", "stand", "lapel", "hood"] },
                        "pleats": { "type": "integer", "minimum": 0, "maximum": 24 },
                        "fabric": { "type": "string", "enum": ["cotton_poplin", "denim", "silk", "knit_jersey", "wool", "leather", "organza", "neoprene", "linen", "chiffon", "satin", "crepe", "flannel", "corduroy", "canvas", "tweed", "velvet", "nylon", "fleece", "tulle"] },
                        "colour": { "type": "string" },
                        "ease_mm": { "type": "number", "minimum": 0, "maximum": 420 },
                        "length_scale": { "type": "number", "minimum": 0.75, "maximum": 1.35 }
                    }
                },
                "name": { "type": "string", "description": "Optional pattern name override." }
            }), &["spec"])
        }),
        json!({
            "name": "design_from_sketch",
            "description": "Trace an SVG or PNG sketch: SVG paths and shapes are read directly; PNG rasters are decoded, edge-detected, contour-followed, simplified, and fitted with cubic Beziers. Closes the outline and proposes a mirrored back piece by default. Stores a review draft until accept_design is called.",
            "inputSchema": object_schema(json!({
                "path": { "type": "string", "description": "Path to a .svg or .png sketch file." },
                "name": { "type": "string", "description": "Optional pattern name override." },
                "target_mm": { "type": "number", "minimum": 100, "maximum": 1500, "description": "Longest side of the traced piece in millimetres (default 560)." },
                "propose_back": { "type": "boolean", "default": true, "description": "Propose a mirrored back piece." }
            }), &["path"])
        }),
        json!({
            "name": "review_design",
            "description": "Return the current review draft: prompt understanding, pattern pieces, automatic sewing plan with length mismatches and unpaired seams, validation report, and review lines. Nothing is simulated or changed.",
            "inputSchema": object_schema(json!({}), &[])
        }),
        json!({
            "name": "accept_design",
            "description": "Accept the current review draft as the active pattern and clear any previous simulation. Optional name renames the pattern. Missing or invalid drafts are rejected. After acceptance the agent can edit pieces or call simulate_design.",
            "inputSchema": object_schema(json!({
                "name": { "type": "string", "description": "Optional pattern name override." }
            }), &[])
        }),
        json!({
            "name": "propose_sewing",
            "description": "Propose sewing relations for the active pattern by matching seam labels, boundary lengths, and traversal directions. Returns the plan plus a length-mismatch report and unpaired seams. Set apply=true to add the relations to the active pattern.",
            "inputSchema": object_schema(json!({
                "tolerance_percent": { "type": "number", "minimum": 0, "maximum": 100, "default": 15, "description": "Length mismatch tolerance as a percentage of the longer seam." },
                "apply": { "type": "boolean", "default": false, "description": "Add the proposed relations to the active pattern." }
            }), &[])
        }),
        json!({
            "name": "simulate_design",
            "description": "Run the automatic try-on critique loop on the active pattern: simulate on the avatar, measure cloth strain, body penetration and gap, cloth collisions, stitch gap, and silhouette coverage; adjust ease and length; re-run up to max_iterations times; keep and store the best iteration as the active pattern and latest result. Returns every iteration's metrics and the decision.",
            "inputSchema": object_schema(json!({
                "max_iterations": { "type": "integer", "minimum": 0, "maximum": 4, "default": 2, "description": "Automatic re-runs after the baseline." },
                "steps": { "type": "integer", "minimum": 1, "description": "Time steps per run (default 110)." },
                "spacing_mm": { "type": "number", "minimum": 2, "maximum": 200, "description": "Mesh target spacing in millimetres (default 30)." },
                "substeps": { "type": "integer", "minimum": 1, "description": "Solver substeps per step (default 2)." },
                "iterations": { "type": "integer", "minimum": 1, "description": "Constraint iterations per substep (default 8)." },
                "body_size": { "type": "string", "enum": ["s", "m", "l"], "default": "m" },
                "body_pose": { "type": "string", "enum": ["a_pose", "t_pose", "arms_down", "sitting"], "default": "a_pose" },
                "fabric": { "type": "string", "enum": ["cotton_poplin", "denim", "silk", "knit_jersey", "wool", "leather", "organza", "neoprene", "linen", "chiffon", "satin", "crepe", "flannel", "corduroy", "canvas", "tweed", "velvet", "nylon", "fleece", "tulle"], "description": "Optional fabric override." },
                "frame_stride": { "type": "integer", "minimum": 0, "default": 0, "description": "Capture frames every N steps on the selected iteration for animated glTF/GLB export." }
            }), &[])
        }),
        json!({
            "name": "auto_fit_pattern",
            "description": "Run the automatic fit resize loop on the active pattern: simulate it on the avatar, critique strain, body penetration, collisions, stitch gap, and silhouette coverage, widen ease and scale length for up to max_iterations candidates, keep the highest fit score (ties keep the earlier run), and store the best pattern and result as active. Unlike simulate_design it does not rebuild the pattern from a prompt or spec; it resizes the current pattern geometry.",
            "inputSchema": object_schema(json!({
                "max_iterations": { "type": "integer", "minimum": 0, "maximum": 4, "default": 2, "description": "Automatic re-runs after the baseline." },
                "steps": { "type": "integer", "minimum": 1, "description": "Time steps per run (default 110)." },
                "spacing_mm": { "type": "number", "minimum": 2, "maximum": 200, "description": "Mesh target spacing in millimetres (default 30)." },
                "substeps": { "type": "integer", "minimum": 1, "description": "Solver substeps per step (default 2)." },
                "iterations": { "type": "integer", "minimum": 1, "description": "Constraint iterations per substep (default 8)." },
                "body_size": { "type": "string", "enum": ["s", "m", "l"], "default": "m" },
                "body_pose": { "type": "string", "enum": ["a_pose", "t_pose", "arms_down", "sitting"], "default": "a_pose" },
                "fabric": { "type": "string", "enum": ["cotton_poplin", "denim", "silk", "knit_jersey", "wool", "leather", "organza", "neoprene", "linen", "chiffon", "satin", "crepe", "flannel", "corduroy", "canvas", "tweed", "velvet", "nylon", "fleece", "tulle"], "description": "Optional fabric override." }
            }), &[])
        }),
        json!({
            "name": "run_simulation",
            "description": "Run the headless cloth solver on the current pattern with default settings optionally overridden: fabric presets, self-collision, layers, wind, pressure, tacks, pleats, avatar sizes and poses, and frame capture. Stores the result for export_obj, export_mesh, render_preview and render_viewport.",
            "inputSchema": object_schema(json!({
                "steps": { "type": "integer", "minimum": 1, "description": "Number of time steps (default 180)." },
                "spacing_mm": { "type": "number", "minimum": 2, "maximum": 200, "description": "Mesh target spacing in millimetres (default 25)." },
                "substeps": { "type": "integer", "minimum": 1, "description": "Solver substeps per step (default 2)." },
                "iterations": { "type": "integer", "minimum": 1, "description": "Constraint iterations per substep (default 8)." },
                "friction": { "type": "number", "minimum": 0, "maximum": 1, "description": "Ground friction factor (default 0.35)." },
                "bend_stiffness": { "type": "number", "minimum": 0, "maximum": 1, "description": "Bend projection stiffness (default 0.15)." },
                "drop_height_m": { "type": "number", "description": "Initial flat layout height in metres (default 0.22)." },
                "avatar": { "type": "boolean", "default": false, "description": "Wrap the garment around the avatar mannequin and collide it with the body." },
                "avatar_obj": { "type": "string", "description": "Path to an OBJ avatar mesh; collides with the cloth and implies avatar." },
                "avatar_gltf": { "type": "string", "description": "Path to a glTF or GLB avatar mesh (rigged clips supported); collides with the cloth and implies avatar." },
                "avatar_animation": { "type": "string", "description": "Animation clip name to play for an animated glTF/GLB avatar." },
                "fabric": { "type": "string", "enum": ["cotton_poplin", "denim", "silk", "knit_jersey", "wool", "leather", "organza", "neoprene", "linen", "chiffon", "satin", "crepe", "flannel", "corduroy", "canvas", "tweed", "velvet", "nylon", "fleece", "tulle"], "description": "Fabric preset applied before explicit overrides." },
                "thickness_mm": { "type": "number", "minimum": 0.01, "maximum": 20, "description": "Cloth thickness in millimetres." },
                "shear_stiffness": { "type": "number", "minimum": 0, "maximum": 1, "description": "Shear projection stiffness on bias edges." },
                "self_collision": { "type": "boolean", "default": true, "description": "Enable spatial-hash particle self-collision." },
                "self_collision_margin_mm": { "type": "number", "minimum": 0, "maximum": 50, "description": "Self-collision separation margin in millimetres." },
                "layer_gap_mm": { "type": "number", "minimum": 0, "maximum": 50, "description": "Extra separation per layer difference in millimetres." },
                "wind_speed_m_s": { "type": "number", "minimum": 0, "maximum": 100, "description": "Constant wind speed in metres per second." },
                "wind_direction": { "type": "array", "items": { "type": "number" }, "minItems": 3, "maxItems": 3, "description": "Wind direction [x, y, z]." },
                "wind_gust_m_s": { "type": "number", "minimum": 0, "maximum": 100, "description": "Peak gust speed added to constant wind." },
                "wind_gust_hz": { "type": "number", "minimum": 0, "maximum": 20, "description": "Gust frequency in hertz." },
                "pressure_pa": { "type": "number", "minimum": -200000, "maximum": 200000, "description": "Pressure along cloth normals in pascals; positive inflates, negative deflates." },
                "pressure_pieces": { "type": "array", "items": { "type": "string" }, "description": "Piece ids affected by pressure (default all)." },
                "body_size": { "type": "string", "enum": ["s", "m", "l"], "default": "m", "description": "Avatar body size preset." },
                "body_pose": { "type": "string", "enum": ["a_pose", "t_pose", "arms_down", "sitting"], "default": "a_pose", "description": "Avatar pose preset." },
                "avatar_measurements": {
                    "type": "object",
                    "description": "Custom avatar measurements overriding the size preset.",
                    "properties": {
                        "height_cm": { "type": "number", "minimum": 120, "maximum": 230 },
                        "chest_cm": { "type": "number", "minimum": 60, "maximum": 170 },
                        "waist_cm": { "type": "number", "minimum": 45, "maximum": 160 },
                        "hip_cm": { "type": "number", "minimum": 65, "maximum": 180 }
                    },
                    "required": ["height_cm", "chest_cm", "waist_cm", "hip_cm"],
                    "additionalProperties": false
                },
                "pose_blend": {
                    "type": "object",
                    "description": "Linear blend between two poses; overrides body_pose when set.",
                    "properties": {
                        "from": { "type": "string", "enum": ["a_pose", "t_pose", "arms_down", "sitting"] },
                        "to": { "type": "string", "enum": ["a_pose", "t_pose", "arms_down", "sitting"] },
                        "t": { "type": "number", "minimum": 0, "maximum": 1 }
                    },
                    "required": ["from", "to", "t"],
                    "additionalProperties": false
                },
                "piece_fabrics": {
                    "type": "object",
                    "description": "Per-piece fabric overrides keyed by piece id.",
                    "additionalProperties": { "type": "string", "enum": ["cotton_poplin", "denim", "silk", "knit_jersey", "wool", "leather", "organza", "neoprene", "linen", "chiffon", "satin", "crepe", "flannel", "corduroy", "canvas", "tweed", "velvet", "nylon", "fleece", "tulle"] }
                },
                "pressure_mode": { "type": "string", "enum": ["direct", "implicit"], "default": "direct", "description": "Pressure integration mode; implicit adds a CFL velocity cap for high pressure on light fabric." },
                "solver": { "type": "string", "enum": ["pbd", "xpbd"], "default": "pbd", "description": "Constraint solver variant; xpbd is an evaluation option." },
                "sewing_ramp_steps": { "type": "integer", "minimum": 1, "description": "Steps over which sewing stages activate one by one when the pattern has several stages (default: spread over all steps)." },
                "rig_animation": { "type": "boolean", "default": false, "description": "Generate a skeleton, skin weights, and walk/turn clips baked from the solver and include them in glTF/GLB exports." },
                "layer_settings": { "type": "array", "description": "Per-layer fabric and pressure overrides. Each entry has layer, optional fabric preset, and pressure_scale in 0..2.", "items": { "type": "object", "properties": { "layer": { "type": "integer" }, "fabric": { "type": "string" }, "pressure_scale": { "type": "number", "minimum": 0, "maximum": 2 } }, "required": ["layer"] } },
                "body_motion": { "type": "string", "enum": ["none", "walk", "turn"], "default": "none", "description": "Built-in procedural body motion cycle on the avatar (requires avatar = true)." },
                "body_motion_cycles": { "type": "integer", "minimum": 1, "maximum": 100, "description": "Number of full motion cycles over the run." },
                "frame_stride": { "type": "integer", "minimum": 0, "description": "Capture a frame every N steps (0 disables frame capture)." }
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
            "name": "export_mesh",
            "description": "Export the most recent simulation result in a chosen format: triangle OBJ with seam-aware UVs and fabric materials, all-quad retopologised OBJ with UV layout and optional quad budget (QEM + linear Catmull-Clark, no leftover triangles), ASCII FBX 7.4 mesh, glTF 2.0 (base64 embedded buffer, per-piece materials, optional morph animation), GLB (optional morph animation), one OBJ per captured frame (path is a directory), or the JSON animation cache. mesh_state picks the vertex positions for OBJ, FBX, glTF and GLB: draped (default; final simulated 3D cloth particle positions, the same state as the viewport) or flat (pattern rest positions in the pattern plane, Z = 0, no animation). Both include the seam-allowance offset outline and pleat/dart rest offsets when they are on; neither includes the avatar, floor, sewing thread or simulation frames. Retopo stays draped. Fails if no simulation has been run; frame formats need a simulation run with frame_stride.",
            "inputSchema": object_schema(json!({
                "path": { "type": "string", "description": "Destination file or directory for frames." },
                "format": { "type": "string", "enum": ["obj", "retopo", "fbx", "gltf", "glb", "obj_frames", "animation_cache"], "description": "Output format." },
                "mesh_state": { "type": "string", "enum": ["draped", "flat"], "default": "draped", "description": "Vertex positions for OBJ, FBX, glTF and GLB: draped (final simulated 3D cloth, default) or flat (pattern rest positions in the pattern plane, Z = 0, no animation)." },
                "include_uvs": { "type": "boolean", "default": true, "description": "Include UVs in glTF/GLB output." },
                "include_animation": { "type": "boolean", "default": true, "description": "Include baked morph animation in glTF/GLB output; ignored when the mesh is decimated or remeshed." },
                "include_colors": { "type": "boolean", "default": true, "description": "Include per-piece vertex colours in glTF/GLB output." },
                "include_materials": { "type": "boolean", "default": true, "description": "Include per-fabric PBR materials with KHR_materials_sheen in glTF/GLB output." },
                "uv_mode": { "type": "string", "enum": ["seam-aware", "shelf"], "default": "seam-aware", "description": "UV layout method: seam-aware unwrap or legacy shelf packing." },
                "decimate": { "type": "integer", "minimum": 4, "description": "QEM edge-collapse decimation target triangle count; seam and boundary vertices are preserved." },
                "remesh": { "type": "string", "enum": ["none", "uniform"], "default": "none", "description": "Optional uniform remesh pass; needs decimate or remesh_edge_mm." },
                "remesh_edge_mm": { "type": "number", "minimum": 0.001, "description": "Target edge length in millimetres for uniform remesh." },
                "frame_prefix": { "type": "string", "default": "cloth", "description": "File prefix for obj_frames output." },
                "retopo_quads": { "type": "integer", "minimum": 4, "description": "Quad budget for retopo output (default is 3x the source triangle count; seam constraints may keep the actual count above the target)." }
            }), &["path", "format"])
        }),
        json!({
            "name": "import_mesh",
            "description": "Import a Wavefront OBJ or ASCII FBX 7.4 mesh file, validate counts, and return a mesh summary. Optionally rewrite it to a portable mesh JSON document, OBJ, or ASCII FBX so exported geometry round-trips.",
            "inputSchema": object_schema(json!({
                "path": { "type": "string", "description": "Input .obj or .fbx mesh path." },
                "output": { "type": "string", "description": "Optional output path (.json, .obj, or .fbx)." },
                "format": { "type": "string", "enum": ["json", "obj", "fbx"], "description": "Output format; defaults to the output extension." }
            }), &["path"])
        }),
        json!({
            "name": "render_preview",
            "description": "Render the most recent simulation as a headless, shaded orthographic SVG preview.",
            "inputSchema": object_schema(json!({
                "path": { "type": "string", "description": "Destination .svg path." },
                "width": { "type": "integer", "minimum": 320, "maximum": 4096, "description": "Output width in pixels (default 1200)." },
                "height": { "type": "integer", "minimum": 240, "maximum": 4096, "description": "Output height in pixels (default 800)." }
            }), &["path"])
        }),
        json!({
            "name": "render_viewport",
            "description": "Render the most recent simulation in the wgpu 3D viewport (avatar mannequin, shaded cloth, studio floor) to a PNG headlessly. Works without a display server and uses software Vulkan (lavapipe) when no GPU is present.",
            "inputSchema": object_schema(json!({
                "path": { "type": "string", "description": "Destination .png path." },
                "width": { "type": "integer", "minimum": 64, "maximum": 4096, "description": "Output width in pixels (default 1400)." },
                "height": { "type": "integer", "minimum": 64, "maximum": 4096, "description": "Output height in pixels (default 1400)." },
                "yaw_deg": { "type": "number", "default": 24, "description": "Orbit camera yaw in degrees; 0 looks at the front." },
                "pitch_deg": { "type": "number", "default": 7, "description": "Orbit camera pitch in degrees." },
                "distance_m": { "type": "number", "default": 3.55, "description": "Orbit camera distance in metres." },
                "target_y_m": { "type": "number", "default": 0.96, "description": "Camera look-at height in metres." },
                "fov_deg": { "type": "number", "default": 30, "description": "Vertical field of view in degrees." },
                "show_avatar": { "type": "boolean", "default": true, "description": "Draw the avatar mannequin." },
                "show_floor": { "type": "boolean", "default": true, "description": "Draw the studio floor and grid." },
                "camera_preset": { "type": "string", "enum": ["front", "back", "side", "three-quarter"], "description": "Camera framing preset." },
                "orthographic": { "type": "boolean", "default": false, "description": "Use an orthographic projection." },
                "fit_to_garment": { "type": "boolean", "default": false, "description": "Fit the camera to the garment bounds." },
                "lighting": { "type": "string", "enum": ["studio", "dusk", "neutral"], "default": "studio", "description": "Studio lighting preset." },
                "background": { "type": "string", "enum": ["studio", "neutral", "clean"], "default": "studio", "description": "Background style." },
                "floor_style": { "type": "string", "enum": ["grid", "plain", "none"], "default": "grid", "description": "Floor style." },
                "fabric": { "type": "string", "enum": ["cotton_poplin", "denim", "silk", "knit_jersey", "wool", "leather", "organza", "neoprene", "linen", "chiffon", "satin", "crepe", "flannel", "corduroy", "canvas", "tweed", "velvet", "nylon", "fleece", "tulle"], "description": "Fabric material preview override; default uses the result fabric." },
                "overlays": { "type": "array", "items": { "type": "string", "enum": ["selection", "seams", "pins", "tacks", "collision", "wireframe", "measurements", "all", "none"] }, "description": "Inspection overlays to draw." },
                "selected_piece": { "type": "integer", "minimum": 0, "description": "Selected piece index for the selection overlay and readout." },
                "turntable_frames": { "type": "integer", "minimum": 0, "maximum": 240, "default": 0, "description": "Render a turntable sequence with this many frames." },
                "turntable_dir": { "type": "string", "description": "Output directory for turntable frames." },
                "turntable_prefix": { "type": "string", "default": "frame", "description": "File prefix for turntable frames." }
            }), &["path"])
        }),
        json!({
            "name": "run_regression",
            "description": "Run the regression scene pack (default examples/regression) a number of times per scene and compare deterministic hashes, stability bounds, particle counts, and timings. Returns the full report.",
            "inputSchema": object_schema(json!({
                "dir": { "type": "string", "default": "examples/regression", "description": "Directory of regression scene JSON files." },
                "runs": { "type": "integer", "minimum": 1, "default": 2, "description": "Runs per scene for hash comparison." }
            }), &[])
        }),
        json!({
            "name": "search_fabrics",
            "description": "Search the built-in fabric preset library (20 presets) by name, category, description, tag, or identifier. Returns matching presets with solver parameters and material preview values.",
            "inputSchema": object_schema(json!({
                "query": { "type": "string", "default": "", "description": "Search words; empty returns every preset." }
            }), &[])
        }),
        json!({
            "name": "add_trim",
            "description": "Add a 3D trim (button with shank and thread, zipper with tape and teeth, or rounded piping tube) to a piece, attached to one seam or internal line. Spacing, size, offset, start, and material come from the fabric library. The trim is bound to the nearest cloth triangles and follows the cloth during simulation. Marks any existing simulation as stale.",
            "inputSchema": object_schema(json!({
                "id": { "type": "string", "description": "Unique trim identifier." },
                "name": { "type": "string", "description": "Display name (defaults to id)." },
                "kind": { "type": "string", "enum": ["button", "zipper", "piping"], "default": "button", "description": "Trim type." },
                "piece": { "type": "string", "description": "Piece that owns the edge." },
                "seam": { "type": "string", "description": "Seam line id on the piece. Use this or line, not both." },
                "line": { "type": "string", "description": "Internal line id on the piece. Use this or seam, not both." },
                "spacing_mm": { "type": "number", "default": 60, "description": "Spacing between buttons or zipper teeth in millimetres." },
                "size_mm": { "type": "number", "default": 18, "description": "Button diameter, zipper width, or piping diameter in millimetres." },
                "offset_mm": { "type": "number", "default": 0, "description": "Offset from the edge line in millimetres." },
                "start_mm": { "type": "number", "default": 0, "description": "Offset along the edge from its start in millimetres." },
                "material": { "type": "string", "description": "Material preset id from the fabric library (default cotton_poplin)." }
            }), &["id", "piece"])
        }),
        json!({
            "name": "list_trims",
            "description": "List every trim in the active pattern, optionally filtered by piece.",
            "inputSchema": object_schema(json!({
                "piece": { "type": "string", "description": "Only show trims on this piece." }
            }), &[])
        }),
        json!({
            "name": "move_trim",
            "description": "Move a trim along its edge or change its offset, start, spacing, size, or material. Marks any existing simulation as stale.",
            "inputSchema": object_schema(json!({
                "id": { "type": "string", "description": "Trim identifier." },
                "offset_mm": { "type": "number", "description": "New offset from the edge line in millimetres." },
                "start_mm": { "type": "number", "description": "New offset along the edge from its start in millimetres." },
                "spacing_mm": { "type": "number", "description": "New spacing in millimetres." },
                "size_mm": { "type": "number", "description": "New size in millimetres." },
                "material": { "type": "string", "description": "New material preset id from the fabric library." }
            }), &["id"])
        }),
        json!({
            "name": "remove_trim",
            "description": "Remove a trim by identifier. Marks any existing simulation as stale.",
            "inputSchema": object_schema(json!({
                "id": { "type": "string", "description": "Trim identifier to remove." }
            }), &["id"])
        }),
        json!({
            "name": "list_blocks",
            "description": "List the garment block library (bodice, sleeve, and skirt in sizes XS to XL) with standard measurements, bounds, pieces, and descriptions. Optionally filter by kind or size.",
            "inputSchema": object_schema(json!({
                "kind": { "type": "string", "enum": ["bodice", "sleeve", "skirt"], "description": "Filter by block kind." },
                "size": { "type": "string", "enum": ["xs", "s", "m", "l", "xl"], "description": "Filter by block size." }
            }), &[])
        }),
        json!({
            "name": "insert_block",
            "description": "Insert a garment block into the active pattern as normal editable pieces with darts, seams, and grainlines. Position the pieces at x_mm, y_mm. Marks any existing simulation as stale.",
            "inputSchema": object_schema(json!({
                "kind": { "type": "string", "enum": ["bodice", "sleeve", "skirt"], "description": "Block kind." },
                "size": { "type": "string", "enum": ["xs", "s", "m", "l", "xl"], "description": "Standard block size." },
                "x_mm": { "type": "number", "default": 0, "description": "X position in pattern millimetres." },
                "y_mm": { "type": "number", "default": 0, "description": "Y position in pattern millimetres." },
                "prefix": { "type": "string", "description": "Piece id prefix (defaults to the block kind)." }
            }), &["kind", "size"])
        }),
        json!({
            "name": "add_buttonhole",
            "description": "Mark a buttonhole on a pattern piece at a pattern-space point with angle and length. Buttonholes are bound to cloth triangles and appear in simulation results, viewport renders, and glTF exports. Marks any existing simulation as stale.",
            "inputSchema": object_schema(json!({
                "id": { "type": "string", "description": "Unique buttonhole identifier." },
                "name": { "type": "string", "description": "Display name (defaults to id)." },
                "piece": { "type": "string", "description": "Piece that owns the buttonhole." },
                "x_mm": { "type": "number", "description": "X position in pattern millimetres." },
                "y_mm": { "type": "number", "description": "Y position in pattern millimetres." },
                "angle_deg": { "type": "number", "default": 0, "description": "Rotation in degrees." },
                "length_mm": { "type": "number", "default": 22, "description": "Buttonhole length in millimetres." }
            }), &["id", "piece", "x_mm", "y_mm"])
        }),
        json!({
            "name": "list_buttonholes",
            "description": "List every buttonhole in the active pattern, optionally filtered by piece.",
            "inputSchema": object_schema(json!({
                "piece": { "type": "string", "description": "Only show buttonholes on this piece." }
            }), &[])
        }),
        json!({
            "name": "remove_buttonhole",
            "description": "Remove a buttonhole by identifier and clear any button linked to it. Marks any existing simulation as stale.",
            "inputSchema": object_schema(json!({
                "id": { "type": "string", "description": "Buttonhole identifier to remove." }
            }), &["id"])
        }),
        json!({
            "name": "fasten_button",
            "description": "Fasten a button trim through a buttonhole. The button stays anchored to the hole and is excluded from self-collision during simulation. Marks any existing simulation as stale.",
            "inputSchema": object_schema(json!({
                "trim": { "type": "string", "description": "Button trim identifier." },
                "buttonhole": { "type": "string", "description": "Buttonhole identifier." }
            }), &["trim", "buttonhole"])
        }),
        json!({
            "name": "unfasten_button",
            "description": "Unfasten a button trim so it no longer anchors to its buttonhole. Marks any existing simulation as stale.",
            "inputSchema": object_schema(json!({
                "trim": { "type": "string", "description": "Button trim identifier." }
            }), &["trim"])
        }),
        json!({
            "name": "set_zipper",
            "description": "Set a zipper trim opening fraction from 0 (closed) to 1 (fully open). The teeth and tape follow the opening, and the solver spreads open zipper stations apart or pulls closed stations together. Marks any existing simulation as stale.",
            "inputSchema": object_schema(json!({
                "trim": { "type": "string", "description": "Zipper trim identifier." },
                "open_fraction": { "type": "number", "minimum": 0, "maximum": 1, "description": "Opening fraction." }
            }), &["trim", "open_fraction"])
        }),
        json!({
            "name": "sew_block",
            "description": "Sew a block piece into matching seam lines on the garment pieces. A sleeve block pairs its front and back cap seams with the front and back armholes and closes its underarm seam; other blocks pair side and shoulder seams by name. Darts and seam lines stay editable. Marks any existing simulation as stale.",
            "inputSchema": object_schema(json!({
                "piece": { "type": "string", "description": "Block piece identifier to sew." },
                "target": { "type": "string", "description": "Optional target piece identifier text, for example 'shirt'." }
            }), &["piece"])
        }),
        json!({
            "name": "sew_seams",
            "description": "Sew any seam line on any piece to any other seam line, regardless of piece roles. Marks any existing simulation as stale.",
            "inputSchema": object_schema(json!({
                "piece_a": { "type": "string", "description": "First piece identifier." },
                "seam_a": { "type": "string", "description": "Seam line identifier on piece_a." },
                "piece_b": { "type": "string", "description": "Second piece identifier." },
                "seam_b": { "type": "string", "description": "Seam line identifier on piece_b." },
                "name": { "type": "string", "description": "Optional display name." },
                "reverse_b": { "type": "boolean", "default": false, "description": "Reverse seam B before pairing points." }
            }), &["piece_a", "seam_a", "piece_b", "seam_b"])
        }),
        json!({
            "name": "unsew_seams",
            "description": "Unsew a seam relation created by sew_seams by relation id. Marks any existing simulation as stale.",
            "inputSchema": object_schema(json!({
                "id": { "type": "string", "description": "Sewing relation identifier." }
            }), &["id"])
        }),
        json!({
            "name": "list_sewing",
            "description": "List every sewing relation with the two seam lines it joins, its stage, timing, and whether both seam lines exist.",
            "inputSchema": object_schema(json!({}), &[])
        }),
        json!({
            "name": "edit_rig",
            "description": "Edit the rig attached to the last simulation result: list, add_joint, remove_joint, move_joint, rename_joint, set_parent, add_ik, or solve_ik. Skin weights, clip tracks, and vertex joint indices stay valid.",
            "inputSchema": object_schema(json!({
                "action": { "type": "string", "enum": ["list", "add_joint", "remove_joint", "move_joint", "rename_joint", "set_parent", "add_ik", "solve_ik"], "description": "Rig edit action." },
                "joint": { "type": "string", "description": "Joint name or index." },
                "name": { "type": "string", "description": "Joint name for add_joint or rename_joint." },
                "parent": { "type": "integer", "minimum": 0, "description": "Parent joint index for add_joint or set_parent." },
                "root": { "type": "boolean", "default": false, "description": "Make the joint a root for set_parent." },
                "x": { "type": "number", "description": "X in metres." },
                "y": { "type": "number", "description": "Y in metres." },
                "z": { "type": "number", "description": "Z in metres." },
                "id": { "type": "string", "description": "IK handle id for add_ik or solve_ik." },
                "chain_root": { "type": "integer", "minimum": 0, "description": "Optional first joint of the IK chain." },
                "clip": { "type": "string", "description": "Clip name for solve_ik (defaults to the first clip or ik)." }
            }), &["action"])
        }),
        json!({
            "name": "retarget_rig",
            "description": "Retarget a clip from another rig to the rig attached to the last simulation result, matching joints by name.",
            "inputSchema": object_schema(json!({
                "clip": { "type": "string", "description": "Source clip name." },
                "name": { "type": "string", "description": "New clip name on the target (defaults to the source clip name)." },
                "source_path": { "type": "string", "description": "Path to a result JSON with an embedded rig, or a rig JSON file." },
                "source_rig": { "type": "object", "description": "Inline source rig JSON object." }
            }), &["clip"])
        }),
        json!({
            "name": "export_rig",
            "description": "Export the skinned rig and animation clips from the last simulation result to rig JSON, glTF, and/or GLB.",
            "inputSchema": object_schema(json!({
                "json_path": { "type": "string", "description": "Output rig JSON path." },
                "gltf_path": { "type": "string", "description": "Output glTF path." },
                "glb_path": { "type": "string", "description": "Output GLB path." }
            }), &[])
        }),
        json!({
            "name": "unsew_block",
            "description": "Remove every sewing relation that touches a block piece. Marks any existing simulation as stale.",
            "inputSchema": object_schema(json!({
                "piece": { "type": "string", "description": "Block piece identifier to unsew." }
            }), &["piece"])
        }),
        json!({
            "name": "import_pattern",
            "description": "Import SVG or DXF pattern outlines, holes, and grain lines as a validated pattern, with seam lines and sewing relations found from matching piece edges. Replaces the current pattern and clears any simulation.",
            "inputSchema": object_schema(json!({
                "path": { "type": "string", "description": "Source .svg or .dxf pattern file." },
                "output": { "type": "string", "description": "Optional .muslin output path to save the imported pattern." },
                "name": { "type": "string", "description": "Optional pattern name override." },
                "scale": { "type": "number", "minimum": 0.001, "description": "Extra scale multiplier after unit conversion (default 1)." },
                "layer": { "type": "integer", "description": "Collision layer for imported pieces (default 0)." },
                "sew_matching_edges": { "type": "boolean", "default": true, "description": "Create seam lines and sewing relations from matching piece edges." }
            }), &["path"])
        }),
        json!({
            "name": "grade_table",
            "description": "Return the standard garment size table for XS, S, M, L, XL, and XXL: bust, waist, hip, shoulder, and back length in centimetres.",
            "inputSchema": object_schema(json!({}), &[])
        }),
        json!({
            "name": "grade_rules",
            "description": "Return the per-size grading rules (measurement deltas and X/Y scale factors) relative to a base size.",
            "inputSchema": object_schema(json!({
                "base": { "type": "string", "enum": ["xs", "s", "m", "l", "xl", "xxl"], "description": "Base size of the pattern." }
            }), &["base"])
        }),
        json!({
            "name": "grade_pattern",
            "description": "Grade the current pattern from a base size to one target size, or lay out a graded nest across sizes. Optionally saves .muslin, exports SVG/DXF, or applies the graded pattern to the session.",
            "inputSchema": object_schema(json!({
                "base": { "type": "string", "enum": ["xs", "s", "m", "l", "xl", "xxl"], "description": "Base size of the current pattern." },
                "size": { "type": "string", "enum": ["xs", "s", "m", "l", "xl", "xxl"], "description": "Target size for a single graded pattern." },
                "sizes": { "type": "array", "items": { "type": "string", "enum": ["xs", "s", "m", "l", "xl", "xxl"] }, "description": "Sizes for a graded nest layout (default all six when as_nest is true)." },
                "as_nest": { "type": "boolean", "default": false, "description": "Lay out one graded copy per size side by side." },
                "spacing_mm": { "type": "number", "minimum": 0, "default": 40, "description": "Gap between size copies in a nest, in millimetres." },
                "save_path": { "type": "string", "description": "Optional .muslin output path for the graded pattern." },
                "export_path": { "type": "string", "description": "Optional .svg or .dxf output path for the graded pattern." },
                "apply": { "type": "boolean", "default": false, "description": "Replace the session pattern with the graded result and clear the simulation." }
            }), &["base"])
        }),
        json!({
            "name": "export_pattern",
            "description": "Export the current pattern to SVG or ASCII DXF with outlines, seams, internal lines, darts, and pleats; exported files re-import with darts and pleats intact.",
            "inputSchema": object_schema(json!({
                "path": { "type": "string", "description": "Output .svg or .dxf path." },
                "format": { "type": "string", "enum": ["svg", "dxf"], "description": "Output format; defaults to the path extension." }
            }), &["path"])
        }),
        json!({
            "name": "import_motion",
            "description": "Import a BVH or ASCII FBX motion-capture clip, optionally retime it, save the MotionClip JSON, and optionally apply it to a saved simulation result's rig by joint name.",
            "inputSchema": object_schema(json!({
                "path": { "type": "string", "description": "Source .bvh or .fbx motion file." },
                "name": { "type": "string", "description": "Optional clip name override." },
                "speed": { "type": "number", "minimum": 0.01, "default": 1, "description": "Playback speed multiplier for retiming." },
                "start_s": { "type": "number", "minimum": 0, "default": 0, "description": "Source start offset in seconds." },
                "duration_s": { "type": "number", "minimum": 0.001, "description": "Optional output duration in seconds." },
                "sample_fps": { "type": "number", "minimum": 1, "maximum": 240, "description": "Output sample rate in frames per second (default source fps)." },
                "clip_name": { "type": "string", "description": "Name of the clip added to the rig." },
                "result_path": { "type": "string", "description": "Optional simulation result JSON with a rig to receive the retimed clip." },
                "output_path": { "type": "string", "description": "Output result path when result_path is given (default overwrites result_path)." },
                "save_path": { "type": "string", "description": "Optional output path for the retimed MotionClip JSON." }
            }), &["path"])
        }),
        json!({
            "name": "retime_motion",
            "description": "Load a motion clip (.bvh, ASCII .fbx, or MotionClip .json), retime it with speed, start, duration, and sample FPS, and write a MotionClip JSON.",
            "inputSchema": object_schema(json!({
                "input": { "type": "string", "description": "Input .bvh, .fbx, or .json motion file." },
                "output": { "type": "string", "description": "Output MotionClip JSON path." },
                "speed": { "type": "number", "minimum": 0.01, "default": 1 },
                "start_s": { "type": "number", "minimum": 0, "default": 0 },
                "duration_s": { "type": "number", "minimum": 0.001 },
                "sample_fps": { "type": "number", "minimum": 1, "maximum": 240 }
            }), &["input", "output"])
        }),
        json!({
            "name": "blend_motion",
            "description": "Blend two motion clips (.bvh, ASCII .fbx, or MotionClip .json) by weight 0..1 (0 is clip A, 1 is clip B), matching joints by name, and optionally write the blended MotionClip JSON.",
            "inputSchema": object_schema(json!({
                "path_a": { "type": "string", "description": "First motion clip path." },
                "path_b": { "type": "string", "description": "Second motion clip path." },
                "weight": { "type": "number", "minimum": 0, "maximum": 1, "description": "Blend weight towards clip B." },
                "name": { "type": "string", "description": "Output clip name (default 'blend')." },
                "output": { "type": "string", "description": "Optional output MotionClip JSON path." }
            }), &["path_a", "path_b", "weight"])
        }),
        json!({
            "name": "apply_motion_to_rig",
            "description": "Import a BVH or ASCII FBX clip, retime it, retarget it by joint name onto a saved simulation result's rig, add or replace the rig clip, and write the result JSON.",
            "inputSchema": object_schema(json!({
                "motion_path": { "type": "string", "description": "Source .bvh or .fbx motion file." },
                "result_path": { "type": "string", "description": "Simulation result JSON with a rig." },
                "output_path": { "type": "string", "description": "Output result path (default overwrites result_path)." },
                "clip_name": { "type": "string", "description": "Name of the clip added to the rig (default clip name)." },
                "speed": { "type": "number", "minimum": 0.01, "default": 1 },
                "start_s": { "type": "number", "minimum": 0, "default": 0 },
                "duration_s": { "type": "number", "minimum": 0.001 },
                "sample_fps": { "type": "number", "minimum": 1, "maximum": 240 }
            }), &["motion_path", "result_path"])
        }),
        json!({
            "name": "generate_garment",
            "description": "Offline end-to-end generation: parse a text prompt or structured garment spec with the deterministic procedural generator, build pattern pieces, sew them, simulate on the avatar with fit iteration, retopologize to a target quad edge length, unwrap seam-aware UVs and check for overlaps, then bake a fabric-paint texture atlas (plain, stripes, checks, or denim twill). No network, API key, or runtime model download is used; this is a procedural generator, not a neural image-to-pattern model. Stores the pattern, simulation result, retopo mesh, UV layout, and baked texture so export_textured_mesh, export_mesh, and viewport tools can use them. Returns eight workflow steps with real measured metrics.",
            "inputSchema": object_schema(json!({
                "prompt": { "type": "string", "description": "Garment prompt, for example 'pleated midi skirt in denim' or 'long sleeve wrap dress, relaxed fit, knee length'. Provide prompt or spec, not both." },
                "spec": {
                    "type": "object",
                    "description": "Structured garment spec. Unknown fields are rejected.",
                    "properties": {
                        "garment": { "type": "string", "enum": ["tshirt", "shirt", "dress", "skirt", "trousers", "hoodie", "jacket", "coat"] },
                        "length": { "type": "string", "enum": ["cropped", "waist", "hip", "short", "knee", "midi", "long", "ankle", "maxi"] },
                        "fit": { "type": "string", "enum": ["fitted", "regular", "straight", "relaxed", "oversized", "aline", "pleated"] },
                        "sleeves": { "type": "string", "enum": ["sleeveless", "short", "elbow", "three_quarter", "long"] },
                        "neckline": { "type": "string", "enum": ["not_applicable", "crew", "v_neck", "scoop", "boat", "square", "mock", "halter"] },
                        "collar": { "type": "string", "enum": ["none", "shirt", "stand", "lapel", "hood"] },
                        "pleats": { "type": "integer", "minimum": 0, "maximum": 24 },
                        "fabric": { "type": "string", "enum": ["cotton_poplin", "denim", "silk", "knit_jersey", "wool", "leather", "organza", "neoprene", "linen", "chiffon", "satin", "crepe", "flannel", "corduroy", "canvas", "tweed", "velvet", "nylon", "fleece", "tulle"] },
                        "colour": { "type": "string" },
                        "ease_mm": { "type": "number", "minimum": 0, "maximum": 420 },
                        "length_scale": { "type": "number", "minimum": 0.75, "maximum": 1.35 }
                    },
                    "additionalProperties": false
                },
                "steps": { "type": "integer", "minimum": 1, "description": "Solver steps per fit run (default 110)." },
                "spacing_mm": { "type": "number", "minimum": 2, "maximum": 200, "description": "Mesh target spacing in millimetres (default 30)." },
                "substeps": { "type": "integer", "minimum": 1, "description": "Solver substeps per step (default 2)." },
                "iterations": { "type": "integer", "minimum": 1, "description": "Constraint iterations per substep (default 8)." },
                "body_size": { "type": "string", "enum": ["s", "m", "l"], "default": "m" },
                "body_pose": { "type": "string", "enum": ["a_pose", "t_pose", "arms_down", "sitting"], "default": "a_pose" },
                "fit_iterations": { "type": "integer", "minimum": 0, "maximum": 4, "default": 2, "description": "Automatic fit re-runs after the baseline." },
                "frame_stride": { "type": "integer", "minimum": 0, "default": 0, "description": "Capture animation frames every N steps (0 disables)." },
                "target_edge_mm": { "type": "number", "minimum": 2, "maximum": 500, "default": 25, "description": "Target quad edge length for retopology in millimetres." },
                "uv_method": { "type": "string", "enum": ["seam_aware", "shelf"], "default": "seam_aware", "description": "UV unwrap method." },
                "retopo_mode": { "type": "string", "enum": ["target_edge", "field_aligned"], "default": "target_edge", "description": "Retopology mode: existing target-edge remesh, or field-aligned edge loops that follow the curvature field." },
                "texture_pattern": { "type": "string", "enum": ["plain", "stripes", "checks", "denim_twill"], "default": "plain", "description": "Fabric-paint pattern baked from the UV layout." },
                "texture_size": { "type": "integer", "minimum": 64, "maximum": 4096, "default": 512, "description": "Square texture size in pixels." },
                "base_color": { "type": "string", "pattern": "^#?[0-9a-fA-F]{6}$", "description": "Base fabric colour as 6 hex digits, for example #566e94." },
                "accent_color": { "type": "string", "pattern": "^#?[0-9a-fA-F]{6}$", "description": "Accent colour for stripes, checks, and twill as 6 hex digits." },
                "stripe_width": { "type": "number", "minimum": 0, "description": "Accent band width in UV units (default 0.30)." },
                "stripe_spacing": { "type": "number", "exclusiveMinimum": 0, "description": "Pattern period in UV units (default 0.60)." }
            }), &[])
        }),
        json!({
            "name": "generate_from_sketch",
            "description": "Offline end-to-end generation from a clean SVG or PNG line drawing. A sheet with two closed contours is read left-to-right as front and back pattern pieces; a single contour is traced as the front and mirrored to a back piece when propose_back is true. The traced pieces are sewn, simulated on the avatar, retopologized at the target quad edge length, UV-unwrapped, checked for overlapping islands, and baked with a fabric-paint texture. Stores the generated pattern, result, retopo mesh, UV layout, and texture for export tools.",
            "inputSchema": object_schema(json!({
                "path": { "type": "string", "description": "Path to a .svg or .png sketch file." },
                "target_mm": { "type": "number", "minimum": 100, "maximum": 1500, "description": "Longest traced side in millimetres (default 560)." },
                "propose_back": { "type": "boolean", "default": true, "description": "Mirror a back piece when the sheet has only one contour." },
                "steps": { "type": "integer", "minimum": 1, "description": "Solver steps per fit run (default 110)." },
                "spacing_mm": { "type": "number", "minimum": 2, "maximum": 200, "description": "Mesh target spacing in millimetres (default 30)." },
                "substeps": { "type": "integer", "minimum": 1, "description": "Solver substeps per step (default 2)." },
                "iterations": { "type": "integer", "minimum": 1, "description": "Constraint iterations per substep (default 8)." },
                "body_size": { "type": "string", "enum": ["s", "m", "l"], "default": "m" },
                "body_pose": { "type": "string", "enum": ["a_pose", "t_pose", "arms_down", "sitting"], "default": "a_pose" },
                "fit_iterations": { "type": "integer", "minimum": 0, "maximum": 4, "default": 2, "description": "Automatic fit re-runs after the baseline." },
                "frame_stride": { "type": "integer", "minimum": 0, "default": 0, "description": "Capture animation frames every N steps (0 disables)." },
                "target_edge_mm": { "type": "number", "minimum": 2, "maximum": 500, "default": 25, "description": "Target quad edge length for retopology in millimetres." },
                "uv_method": { "type": "string", "enum": ["seam_aware", "shelf"], "default": "seam_aware", "description": "UV unwrap method." },
                "retopo_mode": { "type": "string", "enum": ["target_edge", "field_aligned"], "default": "target_edge", "description": "Retopology mode: existing target-edge remesh, or field-aligned edge loops that follow the curvature field." },
                "texture_pattern": { "type": "string", "enum": ["plain", "stripes", "checks", "denim_twill"], "default": "plain", "description": "Fabric-paint pattern baked from the UV layout." },
                "texture_size": { "type": "integer", "minimum": 64, "maximum": 4096, "default": 512, "description": "Square texture size in pixels." },
                "base_color": { "type": "string", "pattern": "^#?[0-9a-fA-F]{6}$", "description": "Base fabric colour as 6 hex digits, for example #566e94." },
                "accent_color": { "type": "string", "pattern": "^#?[0-9a-fA-F]{6}$", "description": "Accent colour for stripes, checks, and twill as 6 hex digits." },
                "stripe_width": { "type": "number", "minimum": 0, "description": "Accent band width in UV units (default 0.30)." },
                "stripe_spacing": { "type": "number", "exclusiveMinimum": 0, "description": "Pattern period in UV units (default 0.60)." }
            }), &["path"])
        }),
        json!({
            "name": "retopologize_mesh",
            "description": "Retopologise the most recent simulation result into a quad-dominant mesh with a target output edge length (default 25 mm) or an optional target quad budget using the existing QEM plus Catmull-Clark remesher. Recomputes the selected UV layout and reports real UV island overlap. Stores the retopo mesh and UV layout for export_textured_mesh. Fails if no simulation is available.",
            "inputSchema": object_schema(json!({
                "target_edge_mm": { "type": "number", "minimum": 2, "maximum": 500, "default": 25, "description": "Target mean quad edge length in millimetres; provide this or target_quads, not both." },
                "target_quads": { "type": "integer", "minimum": 4, "description": "Optional upper quad budget (QEM decimation then Catmull-Clark); seam constraints may keep the actual count above the budget." },
                "uv_method": { "type": "string", "enum": ["seam_aware", "shelf"], "default": "seam_aware", "description": "UV layout method." },
                "mode": { "type": "string", "enum": ["target_edge", "field_aligned"], "default": "target_edge", "description": "Retopology mode: existing target-edge remesh, or field-aligned edge loops that follow the curvature field." },
                "relax_iterations": { "type": "integer", "minimum": 0, "maximum": 16, "default": 2, "description": "Field-guided relaxation passes for field_aligned mode." }
            }), &[])
        }),
        json!({
            "name": "unwrap_uv",
            "description": "Unwrap the most recent simulation result with the seam-aware LSCM UV layout (or the legacy shelf layout) and run a real island-by-island overlap check. Returns UV counts, seam and boundary cuts, padding, atlas coverage, distortion stats, and overlap_free. Stores the UV layout for bake_fabric_texture and export_textured_mesh. Fails if no simulation is available.",
            "inputSchema": object_schema(json!({
                "uv_method": { "type": "string", "enum": ["seam_aware", "shelf"], "default": "seam_aware", "description": "UV layout method." }
            }), &[])
        }),
        json!({
            "name": "bake_fabric_texture",
            "description": "Bake a deterministic fabric-paint texture atlas from a UV layout: plain color, stripes, checks, or denim twill. The rasteriser fills covered UV texels and encodes a real PNG; the image is stored for later textured exports. Uses the stored UV layout unless uv_method is given, and fails if no simulation is available.",
            "inputSchema": object_schema(json!({
                "pattern": { "type": "string", "enum": ["plain", "stripes", "checks", "denim_twill"], "default": "plain", "description": "Fabric paint pattern." },
                "size": { "type": "integer", "minimum": 64, "maximum": 4096, "default": 512, "description": "Square texture size in pixels." },
                "base_color": { "type": "string", "pattern": "^#?[0-9a-fA-F]{6}$", "description": "Base colour as 6 hex digits (default #566e94)." },
                "accent_color": { "type": "string", "pattern": "^#?[0-9a-fA-F]{6}$", "description": "Accent colour as 6 hex digits (default #e8e2d4)." },
                "stripe_width": { "type": "number", "minimum": 0, "description": "Accent band width in UV units (default 0.30)." },
                "stripe_spacing": { "type": "number", "exclusiveMinimum": 0, "description": "Pattern period in UV units (default 0.60)." },
                "uv_method": { "type": "string", "enum": ["seam_aware", "shelf"], "description": "Recompute the UV layout with this method before baking; omit to use the stored layout." }
            }), &[])
        }),
        json!({
            "name": "export_textured_mesh",
            "description": "Write a textured mesh from the most recent simulation result and a baked fabric-paint texture. Formats: obj writes <stem>.obj plus <stem>.mtl and <stem>_texture.png with UVs and map_Kd; retopo writes a textured all-quad retopo OBJ, MTL, and PNG using the stored retopo mesh or a new target-edge/target-quads retopo; fbx writes ASCII FBX 7.4 referencing muslin_fabric_texture.png and writes that PNG; gltf and glb embed the baked PNG as the material baseColorTexture with TEXCOORD_0. Without texture arguments the last baked texture is reused; otherwise the paint is baked from the arguments and UV layout. Fails if no simulation is available.",
            "inputSchema": object_schema(json!({
                "path": { "type": "string", "description": "Destination mesh path." },
                "format": { "type": "string", "enum": ["obj", "retopo", "fbx", "gltf", "glb"], "description": "Output format." },
                "texture_pattern": { "type": "string", "enum": ["plain", "stripes", "checks", "denim_twill"], "description": "Optional fabric paint pattern override; omit to reuse the stored texture." },
                "texture_size": { "type": "integer", "minimum": 64, "maximum": 4096, "description": "Square texture size when baking from arguments (default 512)." },
                "base_color": { "type": "string", "pattern": "^#?[0-9a-fA-F]{6}$", "description": "Optional base colour override." },
                "accent_color": { "type": "string", "pattern": "^#?[0-9a-fA-F]{6}$", "description": "Optional accent colour override." },
                "stripe_width": { "type": "number", "minimum": 0, "description": "Optional accent band width in UV units." },
                "stripe_spacing": { "type": "number", "exclusiveMinimum": 0, "description": "Optional pattern period in UV units." },
                "uv_method": { "type": "string", "enum": ["seam_aware", "shelf"], "default": "seam_aware", "description": "UV layout method." },
                "target_edge_mm": { "type": "number", "minimum": 2, "maximum": 500, "description": "Target quad edge length for retopo format when recomputing the mesh." },
                "target_quads": { "type": "integer", "minimum": 4, "description": "Optional quad budget for retopo format." }
            }), &["path", "format"])
        }),
        json!({
            "name": "uv_mark_seam",
            "description": "Mark one simulated-mesh edge as a manual UV seam in the session's UV edit document. The edge is validated against the current simulation result; the layout is recomputed with the extra cut, packed, transformed, and checked for island overlap. Stores the document in the current pattern so save_pattern persists it in the .muslin JSON. Fails if no simulation is available.",
            "inputSchema": object_schema(json!({
                "a": { "type": "integer", "minimum": 0, "description": "First mesh vertex index." },
                "b": { "type": "integer", "minimum": 0, "description": "Second mesh vertex index." }
            }), &["a", "b"])
        }),
        json!({
            "name": "uv_unmark_seam",
            "description": "Remove a manual UV seam edge from the session's UV edit document, then recompute the UV layout, island transforms, overlap check, and pattern document. Fails if no simulation is available.",
            "inputSchema": object_schema(json!({
                "a": { "type": "integer", "minimum": 0, "description": "First mesh vertex index." },
                "b": { "type": "integer", "minimum": 0, "description": "Second mesh vertex index." }
            }), &["a", "b"])
        }),
        json!({
            "name": "uv_move_island",
            "description": "Move one UV island by a UV-space offset in the session's UV edit document, clamp the moved UVs to the atlas, recompute the overlap check, and store the document in the pattern. Returns the island list with transforms and the live overlap badge.",
            "inputSchema": object_schema(json!({
                "island": { "type": "integer", "minimum": 0, "description": "Island index from uv_list_islands." },
                "dx": { "type": "number", "description": "Horizontal offset in UV units." },
                "dy": { "type": "number", "description": "Vertical offset in UV units." }
            }), &["island", "dx", "dy"])
        }),
        json!({
            "name": "uv_rotate_island",
            "description": "Rotate one UV island in degrees about its bounding-box centre in the session's UV edit document, then recompute the layout, overlap check, and stored pattern document.",
            "inputSchema": object_schema(json!({
                "island": { "type": "integer", "minimum": 0, "description": "Island index from uv_list_islands." },
                "degrees": { "type": "number", "description": "Rotation in degrees (positive is counter-clockwise in UV space)." }
            }), &["island", "degrees"])
        }),
        json!({
            "name": "uv_scale_island",
            "description": "Scale one UV island by a positive factor about its bounding-box centre in the session's UV edit document, then recompute the layout, overlap check, and stored pattern document.",
            "inputSchema": object_schema(json!({
                "island": { "type": "integer", "minimum": 0, "description": "Island index from uv_list_islands." },
                "factor": { "type": "number", "exclusiveMinimum": 0, "description": "Uniform scale factor (1 keeps the size)." }
            }), &["island", "factor"])
        }),
        json!({
            "name": "uv_repack",
            "description": "Clear all island move/rotate/scale transforms and repack the UV islands from scratch. Records an undo snapshot in the UV edit document, then recomputes the layout, overlap check, and stored pattern document.",
            "inputSchema": object_schema(json!({}), &[])
        }),
        json!({
            "name": "uv_undo",
            "description": "Undo the last manual UV seam or island transform change. Undo and redo snapshots are stored in the UV edit document and persist in the pattern file.",
            "inputSchema": object_schema(json!({}), &[])
        }),
        json!({
            "name": "uv_redo",
            "description": "Redo the next manual UV seam or island transform change from the redo stack in the UV edit document.",
            "inputSchema": object_schema(json!({}), &[])
        }),
        json!({
            "name": "uv_list_islands",
            "description": "List the UV islands of the current simulation result using the session's manual seam and transform document: index, piece, triangle and vertex counts, flatten method, atlas size, and transform. Also returns the overlap badge and UV stats.",
            "inputSchema": object_schema(json!({}), &[])
        }),
        json!({
            "name": "uv_overlap",
            "description": "Run the island-by-island triangle overlap check on the current manual UV layout and return the overlap-free badge, overlapping pair count, and overlapping island count.",
            "inputSchema": object_schema(json!({}), &[])
        }),
        json!({
            "name": "add_notch",
            "description": "Add a notch mark to an outline segment of a pattern piece. Notches are drawn in the 2D pattern, exported to SVG and DXF, and mapped to cloth particles in the sewn simulation result. Marks the simulation stale.",
            "inputSchema": object_schema(json!({
                "piece": { "type": "string", "description": "Piece identifier." },
                "segment": { "type": "string", "description": "Outline segment identifier." },
                "t": { "type": "number", "minimum": 0, "maximum": 1, "description": "Position along the segment by arc length in [0, 1]." },
                "kind": { "type": "string", "enum": ["single", "double", "v"], "default": "single", "description": "Notch shape." },
                "depth_mm": { "type": "number", "minimum": 0.5, "maximum": 100, "default": 8, "description": "Slit depth into the piece in millimetres." },
                "label": { "type": "string", "description": "Optional matching label." },
                "id": { "type": "string", "description": "Optional notch identifier (default notch-N)." }
            }), &["piece", "segment", "t"])
        }),
        json!({
            "name": "set_notch",
            "description": "Change an existing notch's segment, position, kind, depth, or label. Marks the simulation stale and returns the updated notch and markings summary.",
            "inputSchema": object_schema(json!({
                "id": { "type": "string", "description": "Notch identifier." },
                "segment": { "type": "string", "description": "New outline segment identifier." },
                "t": { "type": "number", "minimum": 0, "maximum": 1, "description": "New position along the segment in [0, 1]." },
                "kind": { "type": "string", "enum": ["single", "double", "v"], "description": "New notch shape." },
                "depth_mm": { "type": "number", "minimum": 0.5, "maximum": 100, "description": "New slit depth in millimetres." },
                "label": { "type": "string", "description": "New matching label." }
            }), &["id"])
        }),
        json!({
            "name": "remove_notch",
            "description": "Remove a notch mark by identifier from the current pattern. Marks the simulation stale.",
            "inputSchema": object_schema(json!({
                "id": { "type": "string", "description": "Notch identifier." }
            }), &["id"])
        }),
        json!({
            "name": "list_notches",
            "description": "List every notch mark on the current pattern with piece, segment, position, kind, depth, and label.",
            "inputSchema": object_schema(json!({}), &[])
        }),
        json!({
            "name": "set_seam_allowance",
            "description": "Set a seam allowance in millimetres for a whole piece (omit segment) or one outline edge (with segment). Zero removes the rule. The allowance offsets the cloth outline used by the sewn simulation and is drawn in the 2D pattern, SVG, and DXF exports. Marks the simulation stale.",
            "inputSchema": object_schema(json!({
                "piece": { "type": "string", "description": "Piece identifier." },
                "segment": { "type": "string", "description": "Optional outline segment identifier for a per-edge rule; omit for the per-piece default." },
                "allow_mm": { "type": "number", "minimum": 0, "maximum": 100, "description": "Seam allowance in millimetres." }
            }), &["piece", "allow_mm"])
        }),
        json!({
            "name": "list_seam_allowances",
            "description": "List every seam allowance rule on the current pattern: piece, optional segment id, and allowance in millimetres.",
            "inputSchema": object_schema(json!({}), &[])
        }),
    ]
}
