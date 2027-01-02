#![cfg_attr(feature = "threads", feature(stdarch_wasm_atomic_wait))]
//! Muslin Web: a small C ABI around `muslin-core` for the browser build.
//!
//! The desktop editor is a wgpu application. This crate runs the repository's
//! own pattern templates (`templates::create_pattern`), particle cloth solver
//! (`sim::simulate`) and exporters (OBJ, glTF, GLB, SVG preview, simulation
//! JSON) as plain Rust compiled to `wasm32-unknown-unknown`, with no imports
//! and no wasm-bindgen. The browser build runs the real solver and reports the
//! real step count and summary the core returns.

use muslin_core::decimate::{MeshProcessOptions, RemeshMode};
use muslin_core::edit::{self, PointField};
use muslin_core::export::{
    export_diagnostics, export_fbx_binary_with_options, export_fbx_with_options,
    export_obj_with_options, export_obj_with_texture, render_preview_svg, MeshState, ObjOptions,
    PreviewOptions,
};
use muslin_core::fabric::FabricKind;
use muslin_core::gltf::{
    export_glb_bytes, export_glb_bytes_with_texture, export_gltf_string,
    export_gltf_string_with_texture, GltfOptions,
};
use muslin_core::grading::{self, GradeSize};
use muslin_core::markings;
use muslin_core::math::Vec2;
use muslin_core::meshio::{import_obj_string, mesh_document_summary};
use muslin_core::pattern::{
    Buttonhole, NotchKind, PinGroup, PinTarget, Pleat, PleatKind, Tack, TackTarget, Trim,
    TrimAttachment, TrimKind,
};
use muslin_core::pattern_import::{import_pattern_str, PatternFormat, PatternImportOptions};
use muslin_core::sim::{simulate, SimConfig, SimulationResult};

#[cfg(feature = "threads")]
mod threads;

/// Marker struct kept so the threaded module has a crate-local item to use.
pub(crate) struct MuslinJobMarker;
use muslin_core::templates::{create_pattern, TemplateKind};
use muslin_core::texture::{FabricPaint, FabricPattern};
use muslin_core::uv::{triangle_uvs, uv_island_uv_slots, UvLayout, UvMethod};
use muslin_core::uv_edit::{pick_uv_edge, UvEditDocument};
use muslin_core::Pattern;
use serde_json::{json, Value};
use std::str::FromStr;
use std::sync::Mutex;

const TEMPLATES: [(&str, &str, bool); 6] = [
    ("drape", "Two-panel drape", false),
    ("panel", "Pinned panel", false),
    ("tshirt", "T-shirt on avatar", true),
    ("layered", "Layered outfit on avatar", true),
    ("stack", "Three-layer stack", false),
    ("ensemble", "Shirt and pleated skirt", true),
];

/// Patterns kept for undo. Each edit stores the pattern before the change.
const UNDO_DEPTH: usize = 8;

struct State {
    pattern: Option<Pattern>,
    result: Option<SimulationResult>,
    imported_avatar: Option<muslin_core::ImportedAvatar>,
    avatar_bytes: Vec<u8>,
    last_config: Option<SimConfig>,
    undo: Vec<Pattern>,
    redo: Vec<Pattern>,
    uv_doc: Option<UvEditDocument>,
    uv_layout: Option<UvLayout>,
    input: Vec<u8>,
    output: Vec<u8>,
    message: String,
}

impl State {
    fn new() -> Self {
        State {
            pattern: None,
            result: None,
            imported_avatar: None,
            avatar_bytes: Vec::new(),
            last_config: None,
            undo: Vec::new(),
            redo: Vec::new(),
            uv_doc: None,
            uv_layout: None,
            input: Vec::new(),
            output: Vec::new(),
            message: String::new(),
        }
    }

    fn stats(&self) -> Value {
        match &self.result {
            Some(r) => json!({
                "ok": true,
                "coreVersion": muslin_core::VERSION,
                "hasResult": true,
                "patternName": r.pattern_name,
                "summary": r.summary,
                "particles": r.positions_m.len(),
                "triangles": r.triangles.len(),
                "pieces": r.pieces.len(),
                "frames": r.frames.len(),
                "message": self.message,
            }),
            None => json!({
                "ok": true,
                "coreVersion": muslin_core::VERSION,
                "hasResult": false,
                "hasPattern": self.pattern.is_some(),
                "undoDepth": self.undo.len(),
                "redoDepth": self.redo.len(),
                "particles": 0,
                "triangles": 0,
                "pieces": 0,
                "frames": 0,
                "message": self.message,
            }),
        }
    }
}

static STATE: Mutex<Option<State>> = Mutex::new(None);

fn with_state<T>(f: impl FnOnce(&mut State) -> Result<T, String>) -> Option<T> {
    let mut guard = match STATE.lock() {
        Ok(g) => g,
        Err(p) => p.into_inner(),
    };
    let state = guard.get_or_insert_with(State::new);
    match f(state) {
        Ok(v) => Some(v),
        Err(e) => {
            state.message = e;
            None
        }
    }
}

fn f64_of(v: &Value, key: &str, default: f64) -> f64 {
    v.get(key)
        .and_then(Value::as_f64)
        .filter(|x| x.is_finite())
        .unwrap_or(default)
}

fn usize_of(v: &Value, key: &str, default: usize) -> usize {
    f64_of(v, key, default as f64).round().max(0.0) as usize
}

fn next_free_id(prefix: &str, used: &[String]) -> String {
    let mut n = 1;
    loop {
        let id = format!("{prefix}-{n}");
        if !used.iter().any(|u| u == &id) {
            return id;
        }
        n += 1;
    }
}

fn optional_release(input: &Value, op: &str) -> Result<Option<usize>, String> {
    match input.get("releaseStep") {
        None | Some(Value::Null) => Ok(None),
        Some(v) => v
            .as_u64()
            .map(|n| Some(n as usize))
            .ok_or_else(|| format!("{op} releaseStep must be a whole number of steps")),
    }
}

fn str_field<'a>(v: &'a Value, key: &str, op: &str) -> Result<&'a str, String> {
    v.get(key)
        .and_then(Value::as_str)
        .ok_or_else(|| format!("{op} needs '{key}'"))
}

fn vec2_field(v: &Value, key: &str, op: &str) -> Result<Vec2, String> {
    let item = v
        .get(key)
        .ok_or_else(|| format!("{op} needs '{key}' as [x, y]"))?;
    if let Some(arr) = item.as_array() {
        if arr.len() == 2 {
            if let (Some(x), Some(y)) = (arr[0].as_f64(), arr[1].as_f64()) {
                return Ok(Vec2::new(x, y));
            }
        }
    }
    if let (Some(x), Some(y)) = (
        item.get("x").and_then(Value::as_f64),
        item.get("y").and_then(Value::as_f64),
    ) {
        return Ok(Vec2::new(x, y));
    }
    Err(format!(
        "{op} needs '{key}' as [x, y] or {{\"x\":..,\"y\":..}}"
    ))
}

/// Parse `items` for `transform_selection` and `delete_selection`.
fn selection_items(input: &Value, op: &str) -> Result<Vec<edit::SelectionItem>, String> {
    let array = input
        .get("items")
        .and_then(Value::as_array)
        .ok_or_else(|| format!("{op} needs 'items' as an array"))?;
    let mut items = Vec::with_capacity(array.len());
    for item in array {
        let kind = item
            .get("type")
            .and_then(Value::as_str)
            .ok_or_else(|| format!("{op}: every item needs a 'type'"))?;
        let piece = || -> Result<String, String> {
            item.get("piece")
                .and_then(Value::as_str)
                .map(str::to_owned)
                .ok_or_else(|| format!("{op}: item '{kind}' needs 'piece'"))
        };
        let selection = match kind {
            "point" => {
                let field = match item.get("field").and_then(Value::as_str).unwrap_or("to") {
                    "start" => PointField::Start,
                    "to" => PointField::To,
                    "c1" => PointField::C1,
                    "c2" => PointField::C2,
                    other => return Err(format!("{op}: unknown point field '{other}'")),
                };
                edit::SelectionItem::Point {
                    piece: piece()?,
                    segment: item
                        .get("segment")
                        .and_then(Value::as_str)
                        .map(str::to_owned),
                    field,
                }
            }
            "piece" => edit::SelectionItem::Piece { piece: piece()? },
            "dart" => edit::SelectionItem::Dart {
                piece: piece()?,
                line: str_field(item, "line", op)?.to_owned(),
            },
            "trim" => edit::SelectionItem::Trim {
                trim: str_field(item, "trim", op)?.to_owned(),
            },
            "buttonhole" => edit::SelectionItem::Buttonhole {
                buttonhole: str_field(item, "buttonhole", op)?.to_owned(),
            },
            "pin" => edit::SelectionItem::Pin {
                pin: str_field(item, "pin", op)?.to_owned(),
            },
            "tack" => edit::SelectionItem::Tack {
                tack: str_field(item, "tack", op)?.to_owned(),
            },
            "pleat" => edit::SelectionItem::Pleat {
                pleat: str_field(item, "pleat", op)?.to_owned(),
            },
            "seam_allowance" => edit::SelectionItem::SeamAllowance { piece: piece()? },
            other => return Err(format!("{op}: unknown item type '{other}'")),
        };
        items.push(selection);
    }
    Ok(items)
}

fn template_of(v: &Value, key: &str) -> Result<TemplateKind, String> {
    let id = v.get(key).and_then(Value::as_str).unwrap_or("drape");
    TemplateKind::from_str(id).map_err(|e| format!("template error: {e}"))
}

fn parse_input(s: &State) -> Result<Value, String> {
    if s.input.is_empty() {
        return Ok(json!({}));
    }
    serde_json::from_slice(&s.input).map_err(|e| format!("invalid JSON input: {e}"))
}

fn finish_json(result: Option<Value>) -> u32 {
    match result {
        Some(v) => {
            let text = v.to_string();
            with_state(|s| {
                s.output = text.into_bytes();
                Ok(())
            });
            0
        }
        None => 1,
    }
}

#[no_mangle]
pub extern "C" fn tm_version_ptr() -> *const u8 {
    muslin_core::VERSION.as_ptr()
}

#[no_mangle]
pub extern "C" fn tm_version_len() -> usize {
    muslin_core::VERSION.len()
}

#[no_mangle]
pub extern "C" fn tm_input_ptr(len: usize) -> *mut u8 {
    let n = len.min(64 << 20);
    with_state(|s| {
        s.input.clear();
        s.input.resize(n, 0);
        Ok(s.input.as_mut_ptr())
    })
    .unwrap_or(std::ptr::null_mut())
}

#[no_mangle]
pub extern "C" fn tm_output_ptr() -> *const u8 {
    with_state(|s| Ok(s.output.as_ptr())).unwrap_or(std::ptr::null())
}

#[no_mangle]
pub extern "C" fn tm_output_len() -> usize {
    with_state(|s| Ok(s.output.len())).unwrap_or(0)
}

#[no_mangle]
pub extern "C" fn tm_message_ptr() -> *const u8 {
    with_state(|s| Ok(s.message.as_ptr())).unwrap_or(std::ptr::null())
}

#[no_mangle]
pub extern "C" fn tm_message_len() -> usize {
    with_state(|s| Ok(s.message.len())).unwrap_or(0)
}

/// List the built-in start patterns as JSON.
#[no_mangle]
pub extern "C" fn tm_templates() -> u32 {
    let list: Vec<Value> = TEMPLATES
        .iter()
        .map(|(id, name, avatar)| json!({ "id": id, "name": name, "avatar": avatar }))
        .collect();
    let text = Value::Array(list).to_string();
    with_state(|s| {
        s.output = text.into_bytes();
        Ok(())
    });
    0
}

/// Build a pattern from a built-in template; output is the pattern JSON.
#[no_mangle]
pub extern "C" fn tm_new() -> u32 {
    let r = with_state(|s| {
        let input = parse_input(s)?;
        let kind = template_of(&input, "template")?;
        let name = input.get("name").and_then(Value::as_str);
        let pattern = create_pattern(kind, name);
        let text = serde_json::to_string(&pattern).map_err(|e| e.to_string())?;
        s.pattern = Some(pattern);
        s.result = None;
        s.undo.clear();
        s.redo.clear();
        s.uv_doc = None;
        s.uv_layout = None;
        s.output = text.into_bytes();
        s.message = format!("Pattern '{}' from template '{}'", kind, kind);
        Ok(())
    });
    match r {
        Some(()) => 0,
        None => 1,
    }
}

/// Run the real cloth solver for one template; output is the summary plus
/// final positions and triangle indices as JSON.
/// Full rig JSON shared by `tm_simulate`, `tm_rig_apply` and `tm_load_shared_drape`.
fn rig_json_full(rig: &muslin_core::RigData) -> Value {
    json!({
        "schemaVersion": rig.schema_version,
        "vertexCount": rig.vertex_joints.len(),
        "jointCount": rig.joints.len(),
        "joints": rig.joints.iter().map(|j| json!({
            "name": j.name,
            "parent": j.parent,
            "restPositionM": j.rest_position_m,
            "localTranslationM": j.local_translation_m,
        })).collect::<Vec<Value>>(),
        "clips": rig.clips.iter().map(|c| json!({
            "name": c.name,
            "timesS": c.times_s,
            "easings": c.easings.iter().map(|e| e.as_str()).collect::<Vec<&str>>(),
            "trackCount": c.tracks.len(),
            "tracks": c.tracks.iter().map(|t| json!({
                "joint": t.joint,
                "rotations": t.rotations,
                "translations": t.translations,
            })).collect::<Vec<Value>>(),
        })).collect::<Vec<Value>>(),
        "ikHandles": rig.ik_handles.iter().map(|h| json!({
            "id": h.id,
            "joint": h.joint,
            "chainRoot": h.chain_root,
            "targetPositionM": h.target_position_m,
            "iterations": h.iterations,
        })).collect::<Vec<Value>>(),
        "secondaryRig": rig.secondary_rig.as_deref().map(rig_json_full),
    })
}

#[no_mangle]
pub extern "C" fn tm_simulate() -> u32 {
    let r = with_state(|s| {
        let input = parse_input(s)?;
        let kind = template_of(&input, "template")?;
        let name = input.get("name").and_then(Value::as_str);
        // Simulate the current pattern, including any edits made through
        // `tm_edit`. A fresh pattern from the template is built only when no
        // pattern is loaded yet or the caller asks for a reset.
        let reset = input
            .get("resetPattern")
            .and_then(Value::as_bool)
            .unwrap_or(false);
        let pattern = match (&s.pattern, reset) {
            (Some(existing), false) => existing.clone(),
            _ => create_pattern(kind, name),
        };
        let mut config = SimConfig::default();
        let fabric_name = input
            .get("fabric")
            .and_then(Value::as_str)
            .unwrap_or("cotton_poplin");
        let fabric = FabricKind::from_str(fabric_name).map_err(|e| format!("fabric error: {e}"))?;
        config.apply_fabric(fabric);
        config.steps = usize_of(&input, "steps", 80).clamp(1, 1000);
        config.substeps = usize_of(&input, "substeps", 1).clamp(1, 16);
        config.iterations = usize_of(&input, "iterations", 4).clamp(1, 64);
        config.spacing_mm = f64_of(&input, "spacingMm", 40.0).clamp(5.0, 120.0);
        config.flatten_tolerance_mm = f64_of(&input, "flattenToleranceMm", 0.5).clamp(0.05, 2.0);
        config.dt_s = f64_of(&input, "dtS", config.dt_s);
        config.avatar = input
            .get("avatar")
            .and_then(Value::as_bool)
            .unwrap_or(matches!(
                kind,
                TemplateKind::Tshirt | TemplateKind::Layered | TemplateKind::Ensemble
            ));
        config.wind_speed_m_s = f64_of(&input, "windSpeedMS", 0.0).max(0.0);
        config.pressure_pa = f64_of(&input, "pressurePa", 0.0);
        config.self_collision = input
            .get("selfCollision")
            .and_then(Value::as_bool)
            .unwrap_or(config.self_collision);
        if let Some(size) = input.get("bodySize").and_then(Value::as_str) {
            config.body_size = muslin_core::BodySize::from_str(size)
                .map_err(|e| format!("body size error: {e}"))?;
        }
        if let Some(pose) = input.get("bodyPose").and_then(Value::as_str) {
            config.body_pose = muslin_core::BodyPose::from_str(pose)
                .map_err(|e| format!("body pose error: {e}"))?;
        }
        let imported = match input.get("importedAvatar") {
            Some(Value::Null) | None => s.imported_avatar.clone(),
            Some(value) => Some(
                serde_json::from_value::<muslin_core::ImportedAvatar>(value.clone())
                    .map_err(|e| format!("imported avatar error: {e}"))?,
            ),
        };
        if let Some(motion) = input.get("bodyMotion").and_then(Value::as_str) {
            config.body_motion = muslin_core::BodyMotion::from_str(motion)
                .map_err(|e| format!("body motion error: {e}"))?;
        }
        config.body_motion_cycles = input
            .get("bodyMotionCycles")
            .and_then(Value::as_u64)
            .map(|v| v.clamp(1, 100) as u32)
            .unwrap_or(config.body_motion_cycles);
        config.rig_animation = input
            .get("rigAnimation")
            .and_then(Value::as_bool)
            .unwrap_or(false);
        if let Some(avatar) = imported {
            config.imported_avatar = Some(avatar);
            config.avatar = true;
        }
        if let Some(value) = input.get("avatarMeasurements").filter(|v| !v.is_null()) {
            config.avatar_measurements = Some(
                serde_json::from_value::<muslin_core::AvatarMeasurements>(value.clone())
                    .map_err(|e| format!("avatar measurements error: {e}"))?,
            );
        }
        if let Some(value) = input.get("poseBlend").filter(|v| !v.is_null()) {
            config.pose_blend = Some(
                serde_json::from_value::<muslin_core::PoseBlend>(value.clone())
                    .map_err(|e| format!("pose blend error: {e}"))?,
            );
        }
        config
            .validate()
            .map_err(|e| format!("simulation config error: {e}"))?;
        let record_frames = input
            .get("frames")
            .and_then(Value::as_bool)
            .unwrap_or(false);
        let frame_stride = usize_of(&input, "frameStride", 10).clamp(1, 1000);
        let result = if record_frames {
            muslin_core::simulate_with_frames(&pattern, &config, frame_stride, |_| {})
                .map_err(|e| format!("simulation failed: {e}"))?
        } else {
            simulate(&pattern, &config).map_err(|e| format!("simulation failed: {e}"))?
        };
        let frames: Vec<Value> = result
            .frames
            .iter()
            .map(|frame| {
                let flat: Vec<f32> = frame
                    .positions_m
                    .iter()
                    .flat_map(|p| [p.x as f32, p.y as f32, p.z as f32])
                    .collect();
                let body: Option<Vec<f32>> = frame.body_positions_m.as_ref().map(|b| {
                    b.iter()
                        .flat_map(|p| [p.x as f32, p.y as f32, p.z as f32])
                        .collect()
                });
                json!({
                    "step": frame.step,
                    "simulatedTimeS": frame.simulated_time_s,
                    "positions": flat,
                    "bodyPositions": body,
                })
            })
            .collect();
        let positions: Vec<f32> = result
            .positions_m
            .iter()
            .flat_map(|p| [p.x as f32, p.y as f32, p.z as f32])
            .collect();
        let triangles: Vec<u32> = result
            .triangles
            .iter()
            .flat_map(|t| [t[0], t[1], t[2]])
            .collect();
        let pattern_positions: Vec<f32> = result
            .pattern_positions_mm
            .iter()
            .flat_map(|p| [p.x as f32, p.y as f32])
            .collect();
        let avatar_mesh = match &config.imported_avatar {
            Some(imported) => muslin_core::imported_avatar_mesh(imported, 0.0)
                .map_err(|e| format!("avatar mesh error: {e}"))?,
            None => muslin_core::mannequin_mesh_custom(
                config.body_size,
                config.body_pose,
                config.avatar_measurements,
                config.pose_blend,
            ),
        };
        let avatar_positions: Vec<f32> = avatar_mesh
            .positions_m
            .iter()
            .flat_map(|p| [p.x as f32, p.y as f32, p.z as f32])
            .collect();
        let avatar_normals: Vec<f32> = avatar_mesh
            .normals_m
            .iter()
            .flat_map(|n| [n.x as f32, n.y as f32, n.z as f32])
            .collect();
        let avatar_indices: Vec<u32> = avatar_mesh
            .triangles
            .iter()
            .flat_map(|t| [t[0], t[1], t[2]])
            .collect();
        let out = json!({
            "ok": true,
            "coreVersion": muslin_core::VERSION,
            "template": kind.to_string(),
            "patternName": result.pattern_name,
            "solver": format!("{:?}", result.config.solver),
            "steps": result.summary.step_count,
            "simulatedTimeS": result.summary.simulated_time_s,
            "particles": result.positions_m.len(),
            "triangles": result.triangles.len(),
            "pieces": result.pieces.len(),
            "pieceRegions": result.pieces.iter().map(|piece| json!({
                "id": piece.id,
                "particles": [piece.particle_range[0], piece.particle_range[1]],
            })).collect::<Vec<Value>>(),
            "positions": positions,
            "patternPositions": pattern_positions,
            "frames": frames,
            "frameStride": if record_frames { frame_stride } else { 0 },
            "avatarMesh": {
                "source": if config.imported_avatar.is_some() { "imported" } else { "mannequin" },
                "bodySize": format!("{:?}", config.body_size),
                "bodyPose": format!("{:?}", config.body_pose),
                "animated": config.imported_avatar.as_ref().map(|a| a.is_animated()).unwrap_or(false),
                "clip": config.imported_avatar.as_ref().and_then(|a| a.animation_name()),
                "durationS": config.imported_avatar.as_ref().map(|a| a.duration_s()).unwrap_or(0.0),
                "vertices": avatar_mesh.positions_m.len(),
                "triangles": avatar_mesh.triangles.len(),
                "positions": avatar_positions,
                "normals": avatar_normals,
                "indices": avatar_indices,
            },
            "bodyMotion": config.body_motion.as_str(),
            "bodyMotionCycles": config.body_motion_cycles,
            "bodyMotionPeakDisplacementM": result.summary.body_motion_peak_displacement_m,
            "rigAnimation": config.rig_animation,
            "rig": result.rig.as_ref().map(rig_json_full),
            "triangleIndices": triangles,
            "trims": result.trims.iter().map(|trim| {
                let verts = trim.evaluated_vertices(&result.positions_m, &result.triangles);
                let flat: Vec<f32> = verts
                    .iter()
                    .flat_map(|v| [v.x as f32, v.y as f32, v.z as f32])
                    .collect();
                json!({
                    "id": trim.id,
                    "name": trim.name,
                    "kind": trim.kind.as_str(),
                    "material": trim.material.as_str(),
                    "color": trim.material.material().base_color.to_vec(),
                    "piece": trim.piece,
                    "vertices": flat,
                    "triangles": trim.triangles.iter().flat_map(|t| [t[0], t[1], t[2]]).collect::<Vec<u32>>(),
                    "threadTriangles": trim.thread_triangles.iter().flat_map(|t| [t[0], t[1], t[2]]).collect::<Vec<u32>>(),
                    "buttonhole": trim.buttonhole,
                    "fastened": trim.fastened,
                    "openFraction": trim.open_fraction,
                })
            }).collect::<Vec<Value>>(),
            "buttonholes": result.buttonholes.iter().map(|hole| {
                let verts = hole.evaluated_vertices(&result.positions_m, &result.triangles);
                let flat: Vec<f32> = verts
                    .iter()
                    .flat_map(|v| [v.x as f32, v.y as f32, v.z as f32])
                    .collect();
                json!({
                    "id": hole.id,
                    "name": hole.name,
                    "piece": hole.piece,
                    "vertices": flat,
                    "triangles": hole.triangles.iter().flat_map(|t| [t[0], t[1], t[2]]).collect::<Vec<u32>>(),
                })
            }).collect::<Vec<Value>>(),
            "sewing": result.sewing,
            "summary": result.summary,
            "config": {
                "steps": config.steps,
                "dtS": config.dt_s,
                "substeps": config.substeps,
                "iterations": config.iterations,
                "spacingMm": config.spacing_mm,
                "fabric": fabric.as_str(),
                "avatar": config.avatar,
                "windSpeedMS": config.wind_speed_m_s,
                "bodyMotion": config.body_motion.as_str(),
                "bodyMotionCycles": config.body_motion_cycles,
                "rigAnimation": config.rig_animation,
            },
        });
        if reset || s.pattern.is_none() {
            s.pattern = Some(pattern);
            s.undo.clear();
            s.redo.clear();
        }
        s.result = Some(result);
        s.last_config = Some(config);
        s.uv_doc = None;
        s.uv_layout = None;
        s.output = out.to_string().into_bytes();
        s.message = format!(
            "Simulation finished: {} steps, {} particles, {} triangles",
            s.result.as_ref().map(|r| r.summary.step_count).unwrap_or(0),
            s.result.as_ref().map(|r| r.positions_m.len()).unwrap_or(0),
            s.result.as_ref().map(|r| r.triangles.len()).unwrap_or(0),
        );
        Ok(())
    });
    match r {
        Some(()) => 0,
        None => 1,
    }
}

#[no_mangle]
pub extern "C" fn tm_pattern_json() -> u32 {
    let r = with_state(|s| {
        let pattern = s
            .pattern
            .as_ref()
            .ok_or_else(|| "no pattern yet: build one first".to_string())?;
        let text = serde_json::to_string_pretty(pattern).map_err(|e| e.to_string())?;
        s.output = text.into_bytes();
        s.message = format!("Pattern JSON ({} bytes)", s.output.len());
        Ok(())
    });
    match r {
        Some(()) => 0,
        None => 1,
    }
}

/// Map the current 2D pattern onto the avatar body with the core's avatar wrap placement
/// (`muslin_core::avatar_wrap_map`), the same numbers and error messages as the desktop
/// drape. Input is optional JSON `{ "bodySize": "s|m|l", "bodyPose": "a_pose|t_pose|
/// arms_down|sitting" }`. Output is JSON with particles, wrapped positions, pattern
/// positions, triangles, pieces, layer spacing and the avatar mesh for the 3D preview.
#[no_mangle]
pub extern "C" fn tm_avatar_wrap() -> u32 {
    let r = with_state(|s| {
        let input: Value = if s.input.is_empty() {
            json!({})
        } else {
            serde_json::from_slice(&s.input).map_err(|e| format!("invalid JSON input: {e}"))?
        };
        let pattern = s
            .pattern
            .as_ref()
            .ok_or_else(|| "no pattern yet: build one first".to_string())?
            .clone();
        let mut config = SimConfig::default();
        if let Some(size) = input.get("bodySize").and_then(Value::as_str) {
            config.body_size = muslin_core::BodySize::from_str(size)
                .map_err(|e| format!("body size error: {e}"))?;
        }
        if let Some(pose) = input.get("bodyPose").and_then(Value::as_str) {
            config.body_pose = muslin_core::BodyPose::from_str(pose)
                .map_err(|e| format!("body pose error: {e}"))?;
        }
        if let Some(value) = input.get("avatarMeasurements").filter(|v| !v.is_null()) {
            config.avatar_measurements = Some(
                serde_json::from_value::<muslin_core::AvatarMeasurements>(value.clone())
                    .map_err(|e| format!("avatar measurements error: {e}"))?,
            );
        }
        if let Some(value) = input.get("poseBlend").filter(|v| !v.is_null()) {
            config.pose_blend = Some(
                serde_json::from_value::<muslin_core::PoseBlend>(value.clone())
                    .map_err(|e| format!("pose blend error: {e}"))?,
            );
        }
        let imported_override = match input.get("importedAvatar").filter(|v| !v.is_null()) {
            Some(value) => Some(
                serde_json::from_value::<muslin_core::ImportedAvatar>(value.clone())
                    .map_err(|e| format!("imported avatar error: {e}"))?,
            ),
            None => None,
        };
        let map = muslin_core::avatar_wrap_map(&pattern, &config).map_err(|e| e.to_string())?;
        let positions: Vec<f32> = map
            .positions_m
            .iter()
            .flat_map(|p| [p.x as f32, p.y as f32, p.z as f32])
            .collect();
        let pattern_positions: Vec<f32> = map
            .pattern_positions_mm
            .iter()
            .flat_map(|p| [p.x as f32, p.y as f32])
            .collect();
        let triangles: Vec<u32> = map
            .triangles
            .iter()
            .flat_map(|t| [t[0], t[1], t[2]])
            .collect();
        let imported_for_mesh = imported_override.as_ref().or(s.imported_avatar.as_ref());
        let avatar_mesh = match imported_for_mesh {
            Some(imported) => muslin_core::imported_avatar_mesh(imported, 0.0)
                .map_err(|e| format!("avatar mesh error: {e}"))?,
            None => muslin_core::mannequin_mesh_custom(
                config.body_size,
                config.body_pose,
                config.avatar_measurements,
                config.pose_blend,
            ),
        };
        let avatar_positions: Vec<f32> = avatar_mesh
            .positions_m
            .iter()
            .flat_map(|p| [p.x as f32, p.y as f32, p.z as f32])
            .collect();
        let avatar_normals: Vec<f32> = avatar_mesh
            .normals_m
            .iter()
            .flat_map(|n| [n.x as f32, n.y as f32, n.z as f32])
            .collect();
        let avatar_indices: Vec<u32> = avatar_mesh
            .triangles
            .iter()
            .flat_map(|t| [t[0], t[1], t[2]])
            .collect();
        let out = json!({
            "ok": true,
            "particles": map.positions_m.len(),
            "triangles": map.triangles.len(),
            "positions": positions,
            "patternPositions": pattern_positions,
            "triangleIndices": triangles,
            "pieces": map.pieces.iter().map(|(id, range)| json!({
                "id": id,
                "particles": [range[0], range[1]],
            })).collect::<Vec<Value>>(),
            "layerSpacingM": map.layer_spacing_m,
            "bodySize": config.body_size.as_str(),
            "bodyPose": config.body_pose.as_str(),
            "avatarMesh": {
                "source": if imported_for_mesh.is_some() { "imported" } else { "mannequin" },
                "bodySize": format!("{:?}", config.body_size),
                "bodyPose": format!("{:?}", config.body_pose),
                "vertices": avatar_mesh.positions_m.len(),
                "triangles": avatar_mesh.triangles.len(),
                "positions": avatar_positions,
                "normals": avatar_normals,
                "indices": avatar_indices,
            },
        });
        s.message = format!(
            "Mapped {} particles onto the {} {} avatar ({} triangles, layer spacing {:.1} mm)",
            map.positions_m.len(),
            config.body_size.as_str(),
            config.body_pose.as_str(),
            map.triangles.len(),
            map.layer_spacing_m * 1000.0
        );
        s.output = out.to_string().into_bytes();
        Ok(())
    });
    match r {
        Some(()) => 0,
        None => 1,
    }
}

/// Structured validation issues for the current pattern (`muslin_core::validation_issues`).
/// Output is a JSON array of `{ message, piece_id, segment_id }`. The wording is the core
/// validator's wording, the same that the desktop app shows.
#[no_mangle]
pub extern "C" fn tm_validation() -> u32 {
    let r = with_state(|s| {
        let pattern = s
            .pattern
            .as_ref()
            .ok_or_else(|| "no pattern yet: build one first".to_string())?;
        let issues = muslin_core::validation_issues(pattern);
        let text = serde_json::to_string(&issues).map_err(|e| e.to_string())?;
        let count = issues.len();
        s.output = text.into_bytes();
        s.message = format!("{count} validation issue(s)");
        Ok(())
    });
    match r {
        Some(()) => 0,
        None => 1,
    }
}

/// Fabric preset catalogue from `muslin_core::FabricKind::ALL` and each preset's material.
#[no_mangle]
pub extern "C" fn tm_fabrics() -> u32 {
    let r = with_state(|s| {
        let list: Vec<Value> = muslin_core::FabricKind::ALL
            .iter()
            .map(|kind| {
                let info = kind.info();
                let mat = kind.material();
                json!({
                    "id": info.id,
                    "name": info.name,
                    "category": info.category,
                    "description": info.description,
                    "base_color": mat.base_color,
                    "roughness": mat.roughness,
                    "thickness_mm": info.params.thickness_mm,
                    "density_g_m2": info.params.density_g_m2,
                    "stretch": info.params.stretch_stiffness,
                    "bend": info.params.bend_stiffness,
                    "shear": info.params.shear_stiffness,
                    "friction": info.params.friction,
                })
            })
            .collect();
        let text = serde_json::to_string(&list).map_err(|e| e.to_string())?;
        s.message = format!("{} fabric presets", list.len());
        s.output = text.into_bytes();
        Ok(())
    });
    match r {
        Some(()) => 0,
        None => 1,
    }
}

/// Full-square fabric texture preview baked by `muslin_core::solid_fabric_texture`.
/// Input is JSON `{ "fabric": id, "pattern"?: "plain"|..., "size"?: px }`; output is PNG bytes.
#[no_mangle]
pub extern "C" fn tm_fabric_preview() -> u32 {
    let r = with_state(|s| {
        let input: Value = if s.input.trim_ascii().is_empty() {
            json!({})
        } else {
            serde_json::from_slice(&s.input).map_err(|e| format!("bad preview input: {e}"))?
        };
        let fabric_id = input
            .get("fabric")
            .and_then(Value::as_str)
            .unwrap_or("cotton_poplin");
        let kind = muslin_core::FabricKind::from_str(fabric_id)
            .map_err(|e| format!("fabric error: {e}"))?;
        let pattern_name = input
            .get("pattern")
            .and_then(Value::as_str)
            .unwrap_or("plain");
        let pattern = muslin_core::FabricPattern::parse(pattern_name)
            .map_err(|e| format!("texture pattern error: {e}"))?;
        let size = input.get("size").and_then(Value::as_u64).unwrap_or(256) as u32;
        let texture = muslin_core::solid_fabric_texture(kind, pattern, size)
            .map_err(|e| format!("texture error: {e}"))?;
        s.message = format!(
            "{} x {} PNG, {} bytes, pattern {}",
            texture.width,
            texture.height,
            texture.png_rgb.len(),
            pattern
        );
        s.output = texture.png_rgb;
        Ok(())
    });
    match r {
        Some(()) => 0,
        None => 1,
    }
}

/// Avatar size and pose presets from the same core enums as the desktop editor.
#[no_mangle]
pub extern "C" fn tm_avatar_options() -> u32 {
    let r = with_state(|s| {
        let sizes: Vec<Value> = muslin_core::BodySize::ALL
            .iter()
            .map(|v| json!({ "id": v.as_str(), "label": v.label() }))
            .collect();
        let poses: Vec<Value> = muslin_core::BodyPose::ALL
            .iter()
            .map(|v| json!({ "id": v.as_str(), "label": v.label() }))
            .collect();
        let text = serde_json::to_string(&json!({ "sizes": sizes, "poses": poses }))
            .map_err(|e| e.to_string())?;
        s.message = format!("{} sizes, {} poses", sizes.len(), poses.len());
        s.output = text.into_bytes();
        Ok(())
    });
    match r {
        Some(()) => 0,
        None => 1,
    }
}

/// Import an avatar file from the input bytes (OBJ text, glTF JSON, or GLB binary) through the
/// core importer. Output is JSON `{ "summary": {...}, "avatar": ImportedAvatar }`.
#[no_mangle]
pub extern "C" fn tm_avatar_import() -> u32 {
    let r = with_state(|s| {
        let bytes = s.input.clone();
        if bytes.is_empty() {
            return Err("choose an avatar file first".to_string());
        }
        let is_gltf = bytes.len() >= 12 && &bytes[0..4] == b"glTF";
        let trimmed = bytes
            .iter()
            .position(|b| !b.is_ascii_whitespace())
            .and_then(|start| bytes.get(start))
            .copied()
            .unwrap_or(0);
        let avatar = if is_gltf || trimmed == b'{' {
            muslin_core::import_avatar_gltf_bytes(&bytes, "avatar", 1.78, None, None)
                .map_err(|e| format!("avatar import error: {e}"))?
        } else {
            let text = String::from_utf8(bytes.clone())
                .map_err(|e| format!("avatar OBJ is not valid UTF-8 text: {e}"))?;
            muslin_core::import_avatar_obj_str(&text, "avatar", 1.78)
                .map_err(|e| format!("avatar import error: {e}"))?
        };
        avatar
            .validate()
            .map_err(|e| format!("avatar import error: {e}"))?;
        let clips: Vec<String> = if matches!(avatar.source_format.as_str(), "gltf" | "glb") {
            muslin_core::body::gltf_animation_names(&bytes).unwrap_or_default()
        } else {
            Vec::new()
        };
        let summary = json!({
            "name": avatar.name,
            "sourceFormat": avatar.source_format,
            "vertices": avatar.vertices_m.len(),
            "triangles": avatar.triangles.len(),
            "animated": avatar.is_animated(),
            "durationS": avatar.duration_s(),
            "clip": avatar.animation_name(),
            "clips": clips,
        });
        let text = serde_json::to_string(&json!({ "summary": summary, "avatar": avatar }))
            .map_err(|e| e.to_string())?;
        s.message = format!(
            "Avatar imported: {} vertices, {} triangles",
            avatar.vertices_m.len(),
            avatar.triangles.len()
        );
        s.imported_avatar = Some(avatar);
        s.avatar_bytes = bytes;
        s.output = text.into_bytes();
        Ok(())
    });
    match r {
        Some(()) => 0,
        None => 1,
    }
}

/// Forget the imported avatar held on the main engine.
#[no_mangle]
pub extern "C" fn tm_avatar_clear() -> u32 {
    let r = with_state(|s| {
        s.imported_avatar = None;
        s.avatar_bytes.clear();
        s.output = b"{}".to_vec();
        s.message = "Imported avatar cleared".to_owned();
        Ok(())
    });
    match r {
        Some(()) => 0,
        None => 1,
    }
}

/// Select an animation clip by name on the imported glTF/GLB avatar held on the main engine.
/// Input is JSON `{ "clip": "<name>" }`; output matches `tm_avatar_import` (`summary` + `avatar`).
#[no_mangle]
pub extern "C" fn tm_avatar_clip() -> u32 {
    let r = with_state(|s| {
        if s.avatar_bytes.is_empty() {
            return Err("no imported glTF/GLB avatar to select a clip on".to_string());
        }
        let input: Value = if s.input.trim_ascii().is_empty() {
            json!({})
        } else {
            serde_json::from_slice(&s.input).map_err(|e| format!("invalid JSON input: {e}"))?
        };
        let clip = input
            .get("clip")
            .and_then(Value::as_str)
            .filter(|c| !c.is_empty())
            .ok_or_else(|| "avatar clip error: clip name is required".to_string())?;
        let bytes = s.avatar_bytes.clone();
        let avatar =
            muslin_core::import_avatar_gltf_bytes(&bytes, "avatar", 1.78, Some(clip), None)
                .map_err(|e| format!("avatar import error: {e}"))?;
        avatar
            .validate()
            .map_err(|e| format!("avatar import error: {e}"))?;
        let clips = muslin_core::body::gltf_animation_names(&bytes).unwrap_or_default();
        let summary = json!({
            "name": avatar.name,
            "sourceFormat": avatar.source_format,
            "vertices": avatar.vertices_m.len(),
            "triangles": avatar.triangles.len(),
            "animated": avatar.is_animated(),
            "durationS": avatar.duration_s(),
            "clip": avatar.animation_name(),
            "clips": clips,
        });
        let text = serde_json::to_string(&json!({ "summary": summary, "avatar": avatar }))
            .map_err(|e| e.to_string())?;
        s.message = format!(
            "Avatar clip selected: {}",
            avatar.animation_name().unwrap_or("none")
        );
        s.imported_avatar = Some(avatar);
        s.output = text.into_bytes();
        Ok(())
    });
    match r {
        Some(()) => 0,
        None => 1,
    }
}

/// Animated body mesh for one captured simulation frame. Input is JSON `{ "frame": <index> }`.
/// For an imported glTF/GLB clip it returns the posed vertices recorded by the solver at that
/// frame; for built-in body motion it meshes the mannequin at the same phase the solver used.
#[no_mangle]
pub extern "C" fn tm_body_frame() -> u32 {
    let r = with_state(|s| {
        let result = s
            .result
            .as_ref()
            .ok_or_else(|| "no simulation result yet: run the simulation first".to_string())?;
        let input: Value = if s.input.trim_ascii().is_empty() {
            json!({})
        } else {
            serde_json::from_slice(&s.input).map_err(|e| format!("invalid JSON input: {e}"))?
        };
        let index = input.get("frame").and_then(Value::as_u64).unwrap_or(0) as usize;
        let frame = result.frames.get(index).ok_or_else(|| {
            format!(
                "frame {index} out of range ({} frames)",
                result.frames.len()
            )
        })?;
        let (mesh, motion, phase) = if let Some(body) = &frame.body_positions_m {
            (
                muslin_core::avatar_mesh_from_positions(body, &result.triangles),
                "clip".to_owned(),
                0.0,
            )
        } else if let Some(config) = &s.last_config {
            if config.body_motion == muslin_core::BodyMotion::None {
                return Err("this result has no animated body".to_string());
            }
            let phase =
                muslin_core::body_motion_phase(config.body_motion_cycles, config.steps, frame.step);
            (
                muslin_core::mannequin_mesh_animated(
                    config.body_size,
                    config.body_pose,
                    config.avatar_measurements,
                    config.pose_blend,
                    config.body_motion,
                    phase,
                ),
                config.body_motion.as_str().to_owned(),
                phase,
            )
        } else {
            return Err("this result has no animated body".to_string());
        };
        let positions: Vec<f32> = mesh
            .positions_m
            .iter()
            .flat_map(|p| [p.x as f32, p.y as f32, p.z as f32])
            .collect();
        let normals: Vec<f32> = mesh
            .normals_m
            .iter()
            .flat_map(|n| [n.x as f32, n.y as f32, n.z as f32])
            .collect();
        let indices: Vec<u32> = mesh
            .triangles
            .iter()
            .flat_map(|t| [t[0], t[1], t[2]])
            .collect();
        let out = json!({
            "ok": true,
            "frame": index,
            "step": frame.step,
            "simulatedTimeS": frame.simulated_time_s,
            "bodyMotion": motion,
            "phase": phase,
            "vertices": mesh.positions_m.len(),
            "triangles": mesh.triangles.len(),
            "positions": positions,
            "normals": normals,
            "indices": indices,
        });
        s.output = serde_json::to_string(&out)
            .map_err(|e| e.to_string())?
            .into_bytes();
        Ok(())
    });
    match r {
        Some(()) => 0,
        None => 1,
    }
}

/// Self-collision contact overlay for one simulation frame. Input is JSON
/// `{ "frame"?: number }`; without `frame` the final positions are used. Output is
/// `{ frame, frameCount, overlay }` where `overlay` is `muslin_core::CollisionOverlay`.
#[no_mangle]
pub extern "C" fn tm_collision_overlay() -> u32 {
    let r = with_state(|s| {
        let result = s
            .result
            .as_ref()
            .ok_or_else(|| "no simulation result yet: run the simulation first".to_string())?;
        let input: Value = if s.input.trim_ascii().is_empty() {
            json!({})
        } else {
            serde_json::from_slice(&s.input).map_err(|e| format!("bad overlay input: {e}"))?
        };
        let requested = input
            .get("frame")
            .and_then(Value::as_u64)
            .map(|v| v as usize);
        let frames = &result.frames;
        let frame_count = frames.len().max(1);
        let (frame_index, positions) = if frames.is_empty() {
            (0usize, result.positions_m.as_slice())
        } else {
            let index = requested.unwrap_or(0).min(frames.len() - 1);
            (index, frames[index].positions_m.as_slice())
        };
        let overlay = muslin_core::collision_overlay_vec3(result, positions);
        let text = serde_json::to_string(&json!({
            "frame": frame_index,
            "frameCount": frame_count,
            "overlay": overlay,
        }))
        .map_err(|e| e.to_string())?;
        s.message = format!(
            "{} self-collision contact pair(s), frame {}/{}",
            overlay.contact_pairs,
            frame_index + 1,
            frame_count
        );
        s.output = text.into_bytes();
        Ok(())
    });
    match r {
        Some(()) => 0,
        None => 1,
    }
}

/// Preview one seam mapping before the relation is added: lengths, difference in millimetres
/// and the warning text, all from `muslin_core::preview_seam_mapping`. Input is JSON
/// `{ "pieceA", "seamA", "pieceB", "seamB", "tolerancePercent"? }`.
#[no_mangle]
pub extern "C" fn tm_seam_preview() -> u32 {
    let r = with_state(|s| {
        let pattern = s
            .pattern
            .as_ref()
            .ok_or_else(|| "no pattern yet: build one first".to_string())?;
        let input: Value =
            serde_json::from_slice(&s.input).map_err(|e| format!("bad seam preview input: {e}"))?;
        let str_field = |key: &str| {
            input
                .get(key)
                .and_then(Value::as_str)
                .map(str::to_owned)
                .ok_or_else(|| format!("missing field '{key}'"))
        };
        let a = muslin_core::SeamRef {
            piece: str_field("pieceA")?,
            seam: str_field("seamA")?,
        };
        let b = muslin_core::SeamRef {
            piece: str_field("pieceB")?,
            seam: str_field("seamB")?,
        };
        let tolerance = input
            .get("tolerancePercent")
            .and_then(Value::as_f64)
            .unwrap_or(muslin_core::DEFAULT_TOLERANCE_PERCENT);
        let preview = muslin_core::preview_seam_mapping(pattern, &a, &b, tolerance)
            .map_err(|e| format!("seam preview error: {e}"))?;
        let text = serde_json::to_string(&preview).map_err(|e| e.to_string())?;
        s.message = preview.warning.clone();
        s.output = text.into_bytes();
        Ok(())
    });
    match r {
        Some(()) => 0,
        None => 1,
    }
}

/// 2D pattern-space geometry for the pattern's trims and buttonholes. Input is ignored.
/// Trims are built with `muslin_core::build_trim_mesh` and buttonholes with
/// `muslin_core::build_buttonhole_mesh`, so the 2D view draws the core's own placement.
/// Each trim record also carries its `material` id and `color`: the linear RGB base
/// colour of that fabric preset from `FabricKind::material()` (the same factors that
/// glTF/GLB export writes as `baseColorFactor`).
#[no_mangle]
pub extern "C" fn tm_attachments() -> u32 {
    let r = with_state(|s| {
        let pattern = s
            .pattern
            .as_ref()
            .ok_or_else(|| "no pattern yet: build one first".to_string())?;
        let mut trims: Vec<Value> = Vec::new();
        for trim in &pattern.trims {
            let piece = pattern.piece(&trim.piece).ok_or_else(|| {
                format!(
                    "trim '{}' references unknown piece '{}'",
                    trim.id, trim.piece
                )
            })?;
            let mesh = muslin_core::build_trim_mesh(piece, trim)
                .map_err(|e| format!("trim '{}' mesh error: {e}", trim.id))?;
            trims.push(json!({
                "id": trim.id,
                "name": trim.name,
                "kind": trim.kind.as_str(),
                "piece": trim.piece,
                "material": trim.material.as_str(),
                "color": trim.material.material().base_color.to_vec(),
                "vertices": mesh.vertices.iter().map(|v| [v.pos.x, v.pos.y]).collect::<Vec<[f64; 2]>>(),
                "triangles": mesh.triangles,
                "threadTriangles": mesh.thread_triangles,
                "buttonhole": trim.buttonhole,
                "fastened": trim.fastened,
                "openFraction": trim.open_fraction,
            }));
        }
        let mut buttonholes: Vec<Value> = Vec::new();
        for hole in &pattern.buttonholes {
            let piece = pattern.piece(&hole.piece).ok_or_else(|| {
                format!(
                    "buttonhole '{}' references unknown piece '{}'",
                    hole.id, hole.piece
                )
            })?;
            let mesh = muslin_core::build_buttonhole_mesh(piece, hole)
                .map_err(|e| format!("buttonhole '{}' mesh error: {e}", hole.id))?;
            buttonholes.push(json!({
                "id": hole.id,
                "name": hole.name,
                "piece": hole.piece,
                "at": [hole.at.x, hole.at.y],
                "angleDeg": hole.angle_deg,
                "lengthMm": hole.length_mm,
                "vertices": mesh.vertices.iter().map(|v| [v.pos.x, v.pos.y]).collect::<Vec<[f64; 2]>>(),
                "triangles": mesh.triangles,
            }));
        }
        // Pins, tacks, pleats and seam-allowance markers use the core helpers
        // `edit::selection_item_anchor` and `edit::tack_target_polyline` so the 2D view
        // draws exactly the anchors the core transforms and deletes.
        let pins: Vec<Value> = pattern
            .pins
            .iter()
            .map(|pin| {
                let item = edit::SelectionItem::Pin {
                    pin: pin.id.clone(),
                };
                let anchor = edit::selection_item_anchor(pattern, &item);
                json!({
                    "id": pin.id,
                    "piece": pin.piece,
                    "kind": if matches!(pin.target, PinTarget::Seam { .. }) { "seam" } else { "point" },
                    "seam": match &pin.target { PinTarget::Seam { seam } => Some(seam.clone()), _ => None },
                    "at": anchor.map(|p| [p.x, p.y]),
                    "releaseStep": pin.release_step,
                })
            })
            .collect();
        let tacks: Vec<Value> = pattern
            .tacks
            .iter()
            .map(|tack| {
                let (target_piece, target_kind, target_segment, target_seam, target_at) =
                    match &tack.target {
                        TackTarget::Point { piece, at } => {
                            (piece.clone(), "point", None, None, Some([at.x, at.y]))
                        }
                        TackTarget::Line { piece, .. } => (piece.clone(), "line", None, None, None),
                        TackTarget::Edge {
                            piece,
                            segment,
                            seam,
                        } => (piece.clone(), "edge", segment.clone(), seam.clone(), None),
                    };
                let line = edit::tack_target_polyline(pattern, &tack.target)
                    .map(|(a, b)| [[a.x, a.y], [b.x, b.y]]);
                json!({
                    "id": tack.id,
                    "name": tack.name,
                    "pieceA": tack.piece_a,
                    "atA": [tack.at_a.x, tack.at_a.y],
                    "targetKind": target_kind,
                    "targetPiece": target_piece,
                    "targetAt": target_at,
                    "targetLine": line,
                    "segment": target_segment,
                    "seam": target_seam,
                    "releaseStep": tack.release_step,
                })
            })
            .collect();
        let pleats: Vec<Value> = pattern
            .pleats
            .iter()
            .map(|pleat| {
                let item = edit::SelectionItem::Pleat {
                    pleat: pleat.id.clone(),
                };
                let anchor = edit::selection_item_anchor(pattern, &item);
                json!({
                    "id": pleat.id,
                    "name": pleat.name,
                    "piece": pleat.piece,
                    "start": [pleat.start.x, pleat.start.y],
                    "end": [pleat.end.x, pleat.end.y],
                    "at": anchor.map(|p| [p.x, p.y]),
                    "widthMm": pleat.width_mm,
                    "depthMm": pleat.depth_mm,
                    "kind": pleat.kind.as_str(),
                })
            })
            .collect();
        let seam_allowances: Vec<Value> = {
            let mut pieces_with_rules: Vec<String> = Vec::new();
            for rule in &pattern.seam_allowances {
                if !pieces_with_rules.contains(&rule.piece) {
                    pieces_with_rules.push(rule.piece.clone());
                }
            }
            pieces_with_rules
                .iter()
                .filter_map(|piece_id| {
                    let piece = pattern.piece(piece_id)?;
                    let mut min_x = f64::INFINITY;
                    let mut max_x = f64::NEG_INFINITY;
                    let mut min_y = f64::INFINITY;
                    let mut max_y = f64::NEG_INFINITY;
                    let mut any = false;
                    let mut include = |p: Vec2| {
                        any = true;
                        min_x = min_x.min(p.x);
                        max_x = max_x.max(p.x);
                        min_y = min_y.min(p.y);
                        max_y = max_y.max(p.y);
                    };
                    include(piece.outline.start);
                    for seg in &piece.outline.segments {
                        include(seg.geometry.to());
                    }
                    if !any {
                        return None;
                    }
                    let rules: Vec<Value> = pattern
                        .seam_allowances
                        .iter()
                        .filter(|r| r.piece == *piece_id)
                        .map(|r| {
                            json!({
                                "segment": r.segment,
                                "allowMm": r.allow_mm,
                            })
                        })
                        .collect();
                    let base = pattern
                        .seam_allowances
                        .iter()
                        .find(|r| r.piece == *piece_id && r.segment.is_none())
                        .map(|r| r.allow_mm)
                        .unwrap_or(0.0);
                    Some(json!({
                        "piece": piece_id,
                        "at": [(min_x + max_x) * 0.5, (min_y + max_y) * 0.5],
                        "allowMm": base,
                        "rules": rules,
                    }))
                })
                .collect()
        };
        s.output = json!({
            "ok": true,
            "trims": trims,
            "buttonholes": buttonholes,
            "pins": pins,
            "tacks": tacks,
            "pleats": pleats,
            "seamAllowances": seam_allowances,
        })
        .to_string()
        .into_bytes();
        s.message = format!(
            "Attachment geometry: {} trim(s), {} buttonhole(s), {} pin(s), {} tack(s), {} pleat(s), {} seam-allowance rule set(s)",
            trims.len(),
            buttonholes.len(),
            pins.len(),
            tacks.len(),
            pleats.len(),
            seam_allowances.len()
        );
        Ok(())
    });
    match r {
        Some(()) => 0,
        None => 1,
    }
}

#[no_mangle]
pub extern "C" fn tm_result_json() -> u32 {
    let r = with_state(|s| {
        let result = s
            .result
            .as_ref()
            .ok_or_else(|| "no simulation result yet: run the simulation first".to_string())?;
        let text = result
            .to_json()
            .map_err(|e| format!("result JSON error: {e}"))?;
        s.output = text.into_bytes();
        s.message = format!("Simulation result JSON ({} bytes)", s.output.len());
        Ok(())
    });
    match r {
        Some(()) => 0,
        None => 1,
    }
}

/// Apply one edit to the current pattern through the core's own edit and
/// grading code. Input is a JSON object with an `op` field:
///
/// - `{"op":"set_point","piece":"front","segment":"top","field":"to","x":-250,"y":470}`
///   moves one outline point (`field` is `start`, `to`, `c1` or `c2`).
/// - `{"op":"grade","base":"m","target":"l"}` re-grades the pattern with
///   `grading::grade_pattern` (same size table as the desktop Grading panel).
/// - `{"op":"resize_pleat","pleat":"id","widthMm":40}` resizes a pleat.
/// - `{"op":"set_dart_intake","piece":"id","line":"id","intakeMm":12}`
///   sets the intake of a full dart.
/// - `{"op":"rotate_dart","piece":"id","line":"id","degrees":15}`, `move_dart`
///   (`dxMm`, `dyMm`) and `transfer_dart` (`apex`, `mouthCenter`).
/// - `{"op":"set_seam_allowance","piece":"id","segment":"top","mm":10}` sets a
///   seam allowance (piece default when `segment` is absent; 0 removes it).
/// - `{"op":"sew_seams","pieceA":"a","seamA":"x","pieceB":"b","seamB":"y"}` adds
///   a sewing relation; `{"op":"remove_sewing","sewing":"id"}` removes one.
/// - `{"op":"add_pleat","piece":"id","start":[x,y],"end":[x,y],"widthMm":20,
///   "depthMm":10}`, and `{"op":"remove_pleat","pleat":"id"}`.
/// - `{"op":"add_blank_piece","id":"id","name":"Pocket","points":[[x,y],...]}`
///   adds a polygon piece drawn from scratch.
/// - `{"op":"add_trim","piece":"id","kind":"button|zipper|piping","attach":"seam|line",
///   "seam":"id","material":"denim","openFraction":0.0}` adds a trim through
///   `edit::add_trim` (`material` is a core fabric preset id; `openFraction` is
///   the starting zipper opening in 0..=1); `remove_trim`,
///   `fasten_button` (`trim`, `buttonhole`, `fastened`) and `set_zipper_open`
///   (`trim`, `openFraction`) wrap the matching `muslin_core::edit` calls.
/// - `{"op":"add_buttonhole","piece":"id","at":[x,y],"angleDeg":0,"lengthMm":18}`
///   adds a buttonhole; `remove_buttonhole` removes one.
/// - `{"op":"add_pin","piece":"id","seam":"id"}` or `"point":[x,y]` adds a
///   pin group (`edit::add_pin`); `remove_pin` removes one.
/// - `{"op":"add_tack","pieceA":"a","atA":[x,y],"targetPiece":"b",
///   "targetAt":[x,y]}` (or `lineStart`/`lineEnd`) adds a tack (`edit::add_tack`);
///   `remove_tack` removes one.
///
/// The output is the new pattern JSON. Each accepted edit is undoable with
/// `tm_undo`; a rejected edit leaves the pattern unchanged.
#[no_mangle]
pub extern "C" fn tm_edit() -> u32 {
    let r = with_state(|s| {
        let input = parse_input(s)?;
        let op = input
            .get("op")
            .and_then(Value::as_str)
            .ok_or_else(|| "edit needs an 'op' field".to_string())?;
        let current = s
            .pattern
            .clone()
            .ok_or_else(|| "no pattern yet: build one first".to_string())?;
        let mut candidate = current.clone();
        // A pattern edit can change the mesh, so a UV edit bound to the old
        // simulated mesh is dropped rather than kept stale.
        candidate.uv_edit = None;
        match op {
            "set_point" => {
                let piece = input
                    .get("piece")
                    .and_then(Value::as_str)
                    .ok_or_else(|| "set_point needs 'piece'".to_string())?;
                let segment = input.get("segment").and_then(Value::as_str);
                let field = match input.get("field").and_then(Value::as_str).unwrap_or("to") {
                    "start" => PointField::Start,
                    "to" => PointField::To,
                    "c1" => PointField::C1,
                    "c2" => PointField::C2,
                    other => return Err(format!("unknown point field '{other}'")),
                };
                let x = input
                    .get("x")
                    .and_then(Value::as_f64)
                    .ok_or_else(|| "set_point needs a numeric 'x'".to_string())?;
                let y = input
                    .get("y")
                    .and_then(Value::as_f64)
                    .ok_or_else(|| "set_point needs a numeric 'y'".to_string())?;
                let segment = if field == PointField::Start {
                    None
                } else {
                    segment
                };
                edit::set_outline_point(&mut candidate, piece, segment, field, Vec2::new(x, y))
                    .map_err(|e| format!("edit error: {e}"))?;
            }
            "grade" => {
                let base = input
                    .get("base")
                    .and_then(Value::as_str)
                    .ok_or_else(|| "grade needs 'base'".to_string())?;
                let target = input
                    .get("target")
                    .and_then(Value::as_str)
                    .ok_or_else(|| "grade needs 'target'".to_string())?;
                let base = GradeSize::from_str(base).map_err(|e| format!("grade error: {e}"))?;
                let target =
                    GradeSize::from_str(target).map_err(|e| format!("grade error: {e}"))?;
                candidate = grading::grade_pattern(&candidate, base, target)
                    .map_err(|e| format!("grade error: {e}"))?;
            }
            "resize_pleat" => {
                let pleat = input
                    .get("pleat")
                    .and_then(Value::as_str)
                    .ok_or_else(|| "resize_pleat needs 'pleat'".to_string())?;
                let width = input.get("widthMm").and_then(Value::as_f64);
                let depth = input.get("depthMm").and_then(Value::as_f64);
                edit::resize_pleat(&mut candidate, pleat, width, depth)
                    .map_err(|e| format!("edit error: {e}"))?;
            }
            "set_dart_intake" => {
                let piece = input
                    .get("piece")
                    .and_then(Value::as_str)
                    .ok_or_else(|| "set_dart_intake needs 'piece'".to_string())?;
                let line = input
                    .get("line")
                    .and_then(Value::as_str)
                    .ok_or_else(|| "set_dart_intake needs 'line'".to_string())?;
                let intake = input
                    .get("intakeMm")
                    .and_then(Value::as_f64)
                    .ok_or_else(|| "set_dart_intake needs a numeric 'intakeMm'".to_string())?;
                edit::set_dart_intake(&mut candidate, piece, line, intake)
                    .map_err(|e| format!("edit error: {e}"))?;
            }
            "add_piece" => {
                let piece = str_field(&input, "piece", "add_piece")?;
                let id = str_field(&input, "id", "add_piece")?;
                let mut copy = candidate
                    .piece(piece)
                    .cloned()
                    .ok_or_else(|| format!("edit error: pattern has no piece '{piece}'"))?;
                if candidate.piece(id).is_some() {
                    return Err(format!("edit error: piece '{id}' already exists"));
                }
                copy.id = id.to_owned();
                if let Some(name) = input.get("name").and_then(Value::as_str) {
                    if !name.trim().is_empty() {
                        copy.name = name.to_owned();
                    }
                }
                edit::upsert_piece(&mut candidate, copy).map_err(|e| format!("edit error: {e}"))?;
            }
            "remove_piece" => {
                let piece = str_field(&input, "piece", "remove_piece")?;
                edit::remove_piece(&mut candidate, piece)
                    .map_err(|e| format!("edit error: {e}"))?;
            }
            "rename_piece" => {
                let piece = str_field(&input, "piece", "rename_piece")?;
                let name = str_field(&input, "name", "rename_piece")?;
                edit::rename_piece(&mut candidate, piece, name)
                    .map_err(|e| format!("edit error: {e}"))?;
            }
            "duplicate_piece" => {
                let piece = str_field(&input, "piece", "duplicate_piece")?;
                let id = str_field(&input, "id", "duplicate_piece")?;
                let name = str_field(&input, "name", "duplicate_piece")?;
                edit::duplicate_piece(&mut candidate, piece, id, name)
                    .map_err(|e| format!("edit error: {e}"))?;
            }
            "mirror_piece" => {
                let piece = str_field(&input, "piece", "mirror_piece")?;
                edit::mirror_piece(&mut candidate, piece)
                    .map_err(|e| format!("edit error: {e}"))?;
            }
            "grade_set" => {
                let base = input
                    .get("base")
                    .and_then(Value::as_str)
                    .ok_or_else(|| "grade_set needs 'base'".to_string())?;
                let base = GradeSize::from_str(base).map_err(|e| format!("grade error: {e}"))?;
                let sizes: Vec<GradeSize> = match input.get("sizes").and_then(Value::as_array) {
                    Some(list) if !list.is_empty() => list
                        .iter()
                        .map(|v| {
                            let text = v
                                .as_str()
                                .ok_or_else(|| "grade_set sizes must be strings".to_string())?;
                            GradeSize::from_str(text).map_err(|e| format!("grade error: {e}"))
                        })
                        .collect::<Result<Vec<_>, _>>()?,
                    _ => GradeSize::ALL.to_vec(),
                };
                let spacing = f64_of(&input, "spacingMm", 40.0);
                edit::grade_set(&mut candidate, base, &sizes, spacing)
                    .map_err(|e| format!("edit error: {e}"))?;
            }
            "add_point" => {
                let piece = str_field(&input, "piece", "add_point")?;
                let segment = str_field(&input, "segment", "add_point")?;
                let t = input.get("t").and_then(Value::as_f64).unwrap_or(0.5);
                edit::add_point(&mut candidate, piece, segment, t)
                    .map_err(|e| format!("edit error: {e}"))?;
            }
            "remove_point" => {
                let piece = str_field(&input, "piece", "remove_point")?;
                let segment = str_field(&input, "segment", "remove_point")?;
                edit::remove_point(&mut candidate, piece, segment)
                    .map_err(|e| format!("edit error: {e}"))?;
            }
            "add_dart" => {
                let piece = str_field(&input, "piece", "add_dart")?;
                let line = str_field(&input, "line", "add_dart")?;
                let name = input.get("name").and_then(Value::as_str).unwrap_or("");
                let apex = vec2_field(&input, "apex", "add_dart")?;
                let leg_a = vec2_field(&input, "legA", "add_dart")?;
                let leg_b = vec2_field(&input, "legB", "add_dart")?;
                edit::add_dart(&mut candidate, piece, line, name, apex, leg_a, leg_b)
                    .map_err(|e| format!("edit error: {e}"))?;
            }
            "remove_dart" => {
                let piece = str_field(&input, "piece", "remove_dart")?;
                let line = str_field(&input, "line", "remove_dart")?;
                edit::remove_dart(&mut candidate, piece, line)
                    .map_err(|e| format!("edit error: {e}"))?;
            }
            "add_notch" => {
                let piece = str_field(&input, "piece", "add_notch")?;
                let segment = str_field(&input, "segment", "add_notch")?;
                let t = input.get("t").and_then(Value::as_f64).unwrap_or(0.5);
                let kind_text = input
                    .get("kind")
                    .and_then(Value::as_str)
                    .unwrap_or("single");
                let kind = kind_text
                    .parse::<NotchKind>()
                    .map_err(|e| format!("edit error: {e}"))?;
                let depth = input.get("depthMm").and_then(Value::as_f64).unwrap_or(8.0);
                let label = input
                    .get("label")
                    .and_then(Value::as_str)
                    .map(str::to_owned);
                let id = input.get("id").and_then(Value::as_str).map(str::to_owned);
                markings::add_notch(&mut candidate, piece, segment, t, kind, depth, label, id)
                    .map_err(|e| format!("edit error: {e}"))?;
            }
            "remove_notch" => {
                let notch = str_field(&input, "notch", "remove_notch")?;
                markings::remove_notch(&mut candidate, notch)
                    .map_err(|e| format!("edit error: {e}"))?;
            }
            "add_seam" => {
                let piece = str_field(&input, "piece", "add_seam")?;
                let seam = str_field(&input, "seam", "add_seam")?;
                let name = input.get("name").and_then(Value::as_str).unwrap_or("");
                let mut segments: Vec<String> = Vec::new();
                if let Some(arr) = input.get("segments").and_then(Value::as_array) {
                    for item in arr {
                        if let Some(id) = item.as_str() {
                            segments.push(id.to_owned());
                        }
                    }
                }
                if let Some(id) = input.get("segment").and_then(Value::as_str) {
                    if !segments.iter().any(|s| s == id) {
                        segments.push(id.to_owned());
                    }
                }
                edit::add_seam(&mut candidate, piece, seam, name, segments)
                    .map_err(|e| format!("edit error: {e}"))?;
            }
            "remove_seam" => {
                let piece = str_field(&input, "piece", "remove_seam")?;
                let seam = str_field(&input, "seam", "remove_seam")?;
                edit::remove_seam(&mut candidate, piece, seam)
                    .map_err(|e| format!("edit error: {e}"))?;
            }
            "set_seam_allowance" => {
                let piece = str_field(&input, "piece", "set_seam_allowance")?;
                let mm = input
                    .get("mm")
                    .and_then(Value::as_f64)
                    .ok_or_else(|| "set_seam_allowance needs a numeric 'mm'".to_string())?;
                if let Some(segment) = input.get("segment").and_then(Value::as_str) {
                    if !segment.is_empty() {
                        markings::set_edge_seam_allowance(&mut candidate, piece, segment, mm)
                            .map_err(|e| format!("edit error: {e}"))?;
                    } else {
                        markings::set_piece_seam_allowance(&mut candidate, piece, mm)
                            .map_err(|e| format!("edit error: {e}"))?;
                    }
                } else {
                    markings::set_piece_seam_allowance(&mut candidate, piece, mm)
                        .map_err(|e| format!("edit error: {e}"))?;
                }
            }
            "sew_seams" => {
                let piece_a = str_field(&input, "pieceA", "sew_seams")?;
                let seam_a = str_field(&input, "seamA", "sew_seams")?;
                let piece_b = str_field(&input, "pieceB", "sew_seams")?;
                let seam_b = str_field(&input, "seamB", "sew_seams")?;
                let name = input.get("name").and_then(Value::as_str);
                let reverse_b = input
                    .get("reverseB")
                    .and_then(Value::as_bool)
                    .unwrap_or(false);
                edit::sew_seams(
                    &mut candidate,
                    piece_a,
                    seam_a,
                    piece_b,
                    seam_b,
                    name,
                    reverse_b,
                )
                .map_err(|e| format!("edit error: {e}"))?;
                if let Some(ease) = input
                    .get("ease")
                    .and_then(Value::as_str)
                    .and_then(muslin_core::SeamEase::from_str)
                {
                    if let Some(relation) = candidate.sewing.last_mut() {
                        relation.ease = Some(ease);
                    }
                }
            }
            "remove_sewing" => {
                let sewing = str_field(&input, "sewing", "remove_sewing")?;
                edit::remove_sewing(&mut candidate, sewing)
                    .map_err(|e| format!("edit error: {e}"))?;
            }
            "add_pleat" => {
                let piece = str_field(&input, "piece", "add_pleat")?;
                let landing = candidate
                    .pieces
                    .iter()
                    .find(|pc| pc.id == piece)
                    .cloned()
                    .ok_or_else(|| format!("edit error: pattern has no piece '{piece}'"))?;
                let id = match input.get("id").and_then(Value::as_str) {
                    Some(id) if !id.trim().is_empty() => id.to_owned(),
                    _ => {
                        let mut n = candidate.pleats.len() + 1;
                        loop {
                            let candidate_id = format!("pleat-{n}");
                            if !candidate.pleats.iter().any(|pl| pl.id == candidate_id) {
                                break candidate_id;
                            }
                            n += 1;
                        }
                    }
                };
                let start = vec2_field(&input, "start", "add_pleat")?;
                let end = vec2_field(&input, "end", "add_pleat")?;
                let width = input
                    .get("widthMm")
                    .and_then(Value::as_f64)
                    .ok_or_else(|| "add_pleat needs a numeric 'widthMm'".to_string())?;
                let depth = input
                    .get("depthMm")
                    .and_then(Value::as_f64)
                    .ok_or_else(|| "add_pleat needs a numeric 'depthMm'".to_string())?;
                let kind_text = input.get("kind").and_then(Value::as_str).unwrap_or("knife");
                let kind = kind_text
                    .parse::<PleatKind>()
                    .map_err(|e| format!("edit error: {e}"))?;
                let name = input
                    .get("name")
                    .and_then(Value::as_str)
                    .filter(|n| !n.trim().is_empty())
                    .map(str::to_owned)
                    .unwrap_or_else(|| format!("Pleat on {}", landing.name));
                let pleat = Pleat {
                    id,
                    name,
                    piece: piece.to_owned(),
                    start,
                    end,
                    width_mm: width,
                    depth_mm: depth,
                    kind,
                    count: usize_of(&input, "count", 1).clamp(1, 64) as u32,
                    spacing_mm: f64_of(&input, "spacingMm", 0.0),
                    fold_direction: f64_of(&input, "foldDirection", 1.0).round() as i32,
                };
                edit::add_pleat(&mut candidate, pleat).map_err(|e| format!("edit error: {e}"))?;
            }
            "remove_pleat" => {
                let pleat = str_field(&input, "pleat", "remove_pleat")?;
                edit::remove_pleat(&mut candidate, pleat)
                    .map_err(|e| format!("edit error: {e}"))?;
            }
            "rotate_dart" => {
                let piece = str_field(&input, "piece", "rotate_dart")?;
                let line = str_field(&input, "line", "rotate_dart")?;
                let degrees = input
                    .get("degrees")
                    .and_then(Value::as_f64)
                    .ok_or_else(|| "rotate_dart needs a numeric 'degrees'".to_string())?;
                edit::rotate_dart(&mut candidate, piece, line, degrees)
                    .map_err(|e| format!("edit error: {e}"))?;
            }
            "transfer_dart" => {
                let piece = str_field(&input, "piece", "transfer_dart")?;
                let line = str_field(&input, "line", "transfer_dart")?;
                let apex = vec2_field(&input, "apex", "transfer_dart")?;
                let mouth = vec2_field(&input, "mouthCenter", "transfer_dart")?;
                edit::transfer_dart(&mut candidate, piece, line, apex, mouth)
                    .map_err(|e| format!("edit error: {e}"))?;
            }
            "move_dart" => {
                let piece = str_field(&input, "piece", "move_dart")?;
                let line = str_field(&input, "line", "move_dart")?;
                let dx = input
                    .get("dxMm")
                    .and_then(Value::as_f64)
                    .ok_or_else(|| "move_dart needs a numeric 'dxMm'".to_string())?;
                let dy = input
                    .get("dyMm")
                    .and_then(Value::as_f64)
                    .ok_or_else(|| "move_dart needs a numeric 'dyMm'".to_string())?;
                edit::move_dart(&mut candidate, piece, line, dx, dy)
                    .map_err(|e| format!("edit error: {e}"))?;
            }
            "add_blank_piece" => {
                let id = str_field(&input, "id", "add_blank_piece")?;
                let name = input.get("name").and_then(Value::as_str).unwrap_or("");
                let points: Vec<Vec2> = input
                    .get("points")
                    .and_then(Value::as_array)
                    .ok_or_else(|| "add_blank_piece needs 'points' as [[x, y], ...]".to_string())?
                    .iter()
                    .map(|item| {
                        let arr = item.as_array().filter(|a| a.len() == 2).ok_or_else(|| {
                            "add_blank_piece points must be [x, y] pairs".to_string()
                        })?;
                        let x = arr[0].as_f64().ok_or_else(|| {
                            "add_blank_piece point x must be a number".to_string()
                        })?;
                        let y = arr[1].as_f64().ok_or_else(|| {
                            "add_blank_piece point y must be a number".to_string()
                        })?;
                        Ok(Vec2::new(x, y))
                    })
                    .collect::<Result<Vec<Vec2>, String>>()?;
                let layer = input.get("layer").and_then(Value::as_i64).unwrap_or(0) as i32;
                edit::add_blank_piece(&mut candidate, id, name, &points, layer)
                    .map_err(|e| format!("edit error: {e}"))?;
            }
            "add_trim" => {
                let piece = str_field(&input, "piece", "add_trim")?;
                let kind_text = input
                    .get("kind")
                    .and_then(Value::as_str)
                    .unwrap_or("button");
                let kind = kind_text
                    .parse::<TrimKind>()
                    .map_err(|e| format!("edit error: {e}"))?;
                let attach = input
                    .get("attach")
                    .and_then(Value::as_str)
                    .unwrap_or("seam");
                let attachment = if attach == "line" {
                    TrimAttachment::InternalLine {
                        line: str_field(&input, "line", "add_trim")?.to_owned(),
                    }
                } else {
                    TrimAttachment::Seam {
                        seam: str_field(&input, "seam", "add_trim")?.to_owned(),
                    }
                };
                let used: Vec<String> = candidate.trims.iter().map(|t| t.id.clone()).collect();
                let id = match input.get("id").and_then(Value::as_str) {
                    Some(id) if !id.trim().is_empty() => id.to_owned(),
                    _ => next_free_id("trim", &used),
                };
                let material = match input.get("material").and_then(Value::as_str) {
                    Some(text) => text
                        .parse::<FabricKind>()
                        .map_err(|e| format!("edit error: {e}"))?,
                    None => FabricKind::default(),
                };
                let default_size = match kind {
                    TrimKind::Button => 18.0,
                    TrimKind::Zipper => 20.0,
                    TrimKind::Piping => 10.0,
                };
                let trim = Trim {
                    name: input
                        .get("name")
                        .and_then(Value::as_str)
                        .filter(|n| !n.trim().is_empty())
                        .map(str::to_owned)
                        .unwrap_or_else(|| format!("{} {}", kind.as_str(), id)),
                    id,
                    piece: piece.to_owned(),
                    kind,
                    attachment,
                    spacing_mm: f64_of(&input, "spacingMm", 60.0),
                    size_mm: f64_of(&input, "sizeMm", default_size),
                    offset_mm: f64_of(&input, "offsetMm", 0.0),
                    start_mm: f64_of(&input, "startMm", 0.0),
                    material,
                    buttonhole: None,
                    fastened: true,
                    open_fraction: f64_of(&input, "openFraction", 0.0),
                };
                edit::add_trim(&mut candidate, trim).map_err(|e| format!("edit error: {e}"))?;
            }
            "remove_trim" => {
                let trim = str_field(&input, "trim", "remove_trim")?;
                edit::remove_trim(&mut candidate, trim).map_err(|e| format!("edit error: {e}"))?;
            }
            "fasten_button" => {
                let trim = str_field(&input, "trim", "fasten_button")?;
                let hole = input.get("buttonhole").and_then(Value::as_str);
                let fastened = input
                    .get("fastened")
                    .and_then(Value::as_bool)
                    .unwrap_or(true);
                edit::fasten_button(&mut candidate, trim, hole, fastened)
                    .map_err(|e| format!("edit error: {e}"))?;
            }
            "set_zipper_open" => {
                let trim = str_field(&input, "trim", "set_zipper_open")?;
                let open = input
                    .get("openFraction")
                    .and_then(Value::as_f64)
                    .ok_or_else(|| "set_zipper_open needs a numeric 'openFraction'".to_string())?;
                edit::set_zipper_open(&mut candidate, trim, open)
                    .map_err(|e| format!("edit error: {e}"))?;
            }
            "set_trim" => {
                let trim_id = str_field(&input, "trim", "set_trim")?;
                let mut trim = candidate
                    .trims
                    .iter()
                    .find(|t| t.id == trim_id)
                    .cloned()
                    .ok_or_else(|| format!("edit error: trim '{trim_id}' not found"))?;
                if let Some(kind) = input.get("kind").and_then(Value::as_str) {
                    trim.kind = kind
                        .parse::<TrimKind>()
                        .map_err(|e| format!("edit error: {e}"))?;
                }
                if let Some(attach) = input.get("attach").and_then(Value::as_str) {
                    trim.attachment = if attach == "line" {
                        TrimAttachment::InternalLine {
                            line: str_field(&input, "line", "set_trim")?.to_owned(),
                        }
                    } else {
                        TrimAttachment::Seam {
                            seam: str_field(&input, "seam", "set_trim")?.to_owned(),
                        }
                    };
                }
                if let Some(name) = input
                    .get("name")
                    .and_then(Value::as_str)
                    .filter(|n| !n.trim().is_empty())
                {
                    trim.name = name.to_owned();
                }
                if let Some(v) = input.get("spacingMm").and_then(Value::as_f64) {
                    trim.spacing_mm = v;
                }
                if let Some(v) = input.get("sizeMm").and_then(Value::as_f64) {
                    trim.size_mm = v;
                }
                if let Some(v) = input.get("offsetMm").and_then(Value::as_f64) {
                    trim.offset_mm = v;
                }
                if let Some(v) = input.get("startMm").and_then(Value::as_f64) {
                    trim.start_mm = v;
                }
                if let Some(v) = input.get("openFraction").and_then(Value::as_f64) {
                    trim.open_fraction = v;
                }
                if let Some(material) = input.get("material").and_then(Value::as_str) {
                    trim.material = material
                        .parse::<FabricKind>()
                        .map_err(|e| format!("edit error: {e}"))?;
                }
                edit::set_trim(&mut candidate, trim).map_err(|e| format!("edit error: {e}"))?;
            }
            "set_buttonhole" => {
                let hole_id = str_field(&input, "buttonhole", "set_buttonhole")?;
                let mut hole = candidate
                    .buttonholes
                    .iter()
                    .find(|h| h.id == hole_id)
                    .cloned()
                    .ok_or_else(|| format!("edit error: buttonhole '{hole_id}' not found"))?;
                if let Some(piece) = input.get("piece").and_then(Value::as_str) {
                    hole.piece = piece.to_owned();
                }
                if input.get("at").is_some() {
                    hole.at = vec2_field(&input, "at", "set_buttonhole")?;
                }
                if let Some(v) = input.get("angleDeg").and_then(Value::as_f64) {
                    hole.angle_deg = v;
                }
                if let Some(v) = input.get("lengthMm").and_then(Value::as_f64) {
                    hole.length_mm = v;
                }
                if let Some(name) = input
                    .get("name")
                    .and_then(Value::as_str)
                    .filter(|n| !n.trim().is_empty())
                {
                    hole.name = name.to_owned();
                }
                edit::set_buttonhole(&mut candidate, hole)
                    .map_err(|e| format!("edit error: {e}"))?;
            }
            "set_pin" => {
                let pin_id = str_field(&input, "pin", "set_pin")?;
                let mut pin = candidate
                    .pins
                    .iter()
                    .find(|p| p.id == pin_id)
                    .cloned()
                    .ok_or_else(|| format!("edit error: pin group '{pin_id}' not found"))?;
                if let Some(piece) = input.get("piece").and_then(Value::as_str) {
                    pin.piece = piece.to_owned();
                }
                if let Some(seam) = input
                    .get("seam")
                    .and_then(Value::as_str)
                    .filter(|s| !s.is_empty())
                {
                    pin.target = PinTarget::Seam {
                        seam: seam.to_owned(),
                    };
                } else if input.get("point").is_some() {
                    pin.target = PinTarget::Point {
                        at: vec2_field(&input, "point", "set_pin")?,
                    };
                }
                if input.get("releaseStep").is_some() {
                    pin.release_step = optional_release(&input, "set_pin")?;
                }
                edit::set_pin(&mut candidate, pin).map_err(|e| format!("edit error: {e}"))?;
            }
            "set_tack" => {
                let tack_id = str_field(&input, "tack", "set_tack")?;
                let mut tack = candidate
                    .tacks
                    .iter()
                    .find(|t| t.id == tack_id)
                    .cloned()
                    .ok_or_else(|| format!("edit error: tack '{tack_id}' not found"))?;
                if let Some(piece) = input.get("pieceA").and_then(Value::as_str) {
                    tack.piece_a = piece.to_owned();
                }
                if input.get("atA").is_some() {
                    tack.at_a = vec2_field(&input, "atA", "set_tack")?;
                }
                let current_piece = match &tack.target {
                    TackTarget::Point { piece, .. }
                    | TackTarget::Line { piece, .. }
                    | TackTarget::Edge { piece, .. } => piece.clone(),
                };
                let target_piece = input
                    .get("targetPiece")
                    .and_then(Value::as_str)
                    .map(str::to_owned)
                    .unwrap_or(current_piece);
                if input.get("targetSegment").is_some() || input.get("targetSeam").is_some() {
                    // A whole outline edge or seam line target on the target piece.
                    let segment = input
                        .get("targetSegment")
                        .and_then(Value::as_str)
                        .filter(|s| !s.is_empty())
                        .map(str::to_owned);
                    let seam = input
                        .get("targetSeam")
                        .and_then(Value::as_str)
                        .filter(|s| !s.is_empty())
                        .map(str::to_owned);
                    tack.target = TackTarget::Edge {
                        piece: target_piece,
                        segment,
                        seam,
                    };
                } else if input.get("lineStart").is_some() || input.get("lineEnd").is_some() {
                    tack.target = TackTarget::Line {
                        piece: target_piece,
                        start: vec2_field(&input, "lineStart", "set_tack")?,
                        end: vec2_field(&input, "lineEnd", "set_tack")?,
                    };
                } else if input.get("targetAt").is_some() {
                    tack.target = TackTarget::Point {
                        piece: target_piece,
                        at: vec2_field(&input, "targetAt", "set_tack")?,
                    };
                } else if input.get("targetPiece").is_some() {
                    tack.target = match &tack.target {
                        TackTarget::Point { at, .. } => TackTarget::Point {
                            piece: target_piece,
                            at: *at,
                        },
                        TackTarget::Line { start, end, .. } => TackTarget::Line {
                            piece: target_piece,
                            start: *start,
                            end: *end,
                        },
                        TackTarget::Edge { segment, seam, .. } => TackTarget::Edge {
                            piece: target_piece,
                            segment: segment.clone(),
                            seam: seam.clone(),
                        },
                    };
                }
                if input.get("releaseStep").is_some() {
                    tack.release_step = optional_release(&input, "set_tack")?;
                }
                if let Some(name) = input
                    .get("name")
                    .and_then(Value::as_str)
                    .filter(|n| !n.trim().is_empty())
                {
                    tack.name = name.to_owned();
                }
                edit::set_tack(&mut candidate, tack).map_err(|e| format!("edit error: {e}"))?;
            }
            "add_buttonhole" => {
                let piece = str_field(&input, "piece", "add_buttonhole")?;
                let at = vec2_field(&input, "at", "add_buttonhole")?;
                let used: Vec<String> =
                    candidate.buttonholes.iter().map(|h| h.id.clone()).collect();
                let id = match input.get("id").and_then(Value::as_str) {
                    Some(id) if !id.trim().is_empty() => id.to_owned(),
                    _ => next_free_id("buttonhole", &used),
                };
                let hole = Buttonhole {
                    name: input
                        .get("name")
                        .and_then(Value::as_str)
                        .filter(|n| !n.trim().is_empty())
                        .map(str::to_owned)
                        .unwrap_or_else(|| format!("Buttonhole {id}")),
                    id,
                    piece: piece.to_owned(),
                    at,
                    angle_deg: f64_of(&input, "angleDeg", 0.0),
                    length_mm: f64_of(&input, "lengthMm", 18.0),
                };
                edit::add_buttonhole(&mut candidate, hole)
                    .map_err(|e| format!("edit error: {e}"))?;
            }
            "remove_buttonhole" => {
                let hole = str_field(&input, "buttonhole", "remove_buttonhole")?;
                edit::remove_buttonhole(&mut candidate, hole)
                    .map_err(|e| format!("edit error: {e}"))?;
            }
            "add_pin" => {
                let piece = str_field(&input, "piece", "add_pin")?;
                let target = if let Some(seam) = input
                    .get("seam")
                    .and_then(Value::as_str)
                    .filter(|s| !s.is_empty())
                {
                    PinTarget::Seam {
                        seam: seam.to_owned(),
                    }
                } else {
                    PinTarget::Point {
                        at: vec2_field(&input, "point", "add_pin")?,
                    }
                };
                let used: Vec<String> = candidate.pins.iter().map(|p| p.id.clone()).collect();
                let id = match input.get("id").and_then(Value::as_str) {
                    Some(id) if !id.trim().is_empty() => id.to_owned(),
                    _ => next_free_id("pin", &used),
                };
                let pin = PinGroup {
                    id,
                    piece: piece.to_owned(),
                    target,
                    release_step: optional_release(&input, "add_pin")?,
                };
                edit::add_pin(&mut candidate, pin).map_err(|e| format!("edit error: {e}"))?;
            }
            "remove_pin" => {
                let pin = str_field(&input, "pin", "remove_pin")?;
                edit::remove_pin(&mut candidate, pin).map_err(|e| format!("edit error: {e}"))?;
            }
            "add_tack" => {
                let piece_a = str_field(&input, "pieceA", "add_tack")?;
                let at_a = vec2_field(&input, "atA", "add_tack")?;
                let target_piece = str_field(&input, "targetPiece", "add_tack")?;
                let target =
                    if input.get("targetSegment").is_some() || input.get("targetSeam").is_some() {
                        TackTarget::Edge {
                            piece: target_piece.to_owned(),
                            segment: input
                                .get("targetSegment")
                                .and_then(Value::as_str)
                                .filter(|s| !s.is_empty())
                                .map(str::to_owned),
                            seam: input
                                .get("targetSeam")
                                .and_then(Value::as_str)
                                .filter(|s| !s.is_empty())
                                .map(str::to_owned),
                        }
                    } else if input.get("targetAt").is_some() {
                        TackTarget::Point {
                            piece: target_piece.to_owned(),
                            at: vec2_field(&input, "targetAt", "add_tack")?,
                        }
                    } else {
                        TackTarget::Line {
                            piece: target_piece.to_owned(),
                            start: vec2_field(&input, "lineStart", "add_tack")?,
                            end: vec2_field(&input, "lineEnd", "add_tack")?,
                        }
                    };
                let used: Vec<String> = candidate.tacks.iter().map(|t| t.id.clone()).collect();
                let id = match input.get("id").and_then(Value::as_str) {
                    Some(id) if !id.trim().is_empty() => id.to_owned(),
                    _ => next_free_id("tack", &used),
                };
                let tack = Tack {
                    name: input
                        .get("name")
                        .and_then(Value::as_str)
                        .filter(|n| !n.trim().is_empty())
                        .map(str::to_owned)
                        .unwrap_or_else(|| format!("Tack {id}")),
                    id,
                    piece_a: piece_a.to_owned(),
                    at_a,
                    target,
                    release_step: optional_release(&input, "add_tack")?,
                };
                edit::add_tack(&mut candidate, tack).map_err(|e| format!("edit error: {e}"))?;
            }
            "remove_tack" => {
                let tack = str_field(&input, "tack", "remove_tack")?;
                edit::remove_tack(&mut candidate, tack).map_err(|e| format!("edit error: {e}"))?;
            }
            "transform_selection" => {
                let items = selection_items(&input, "transform_selection")?;
                let pivot = if input.get("pivot").is_some() {
                    vec2_field(&input, "pivot", "transform_selection")?
                } else {
                    Vec2::new(0.0, 0.0)
                };
                let translation = if input.get("translation").is_some() {
                    vec2_field(&input, "translation", "transform_selection")?
                } else {
                    Vec2::new(0.0, 0.0)
                };
                let transform = edit::SelectionTransform {
                    pivot,
                    translation,
                    rotation_deg: f64_of(&input, "rotationDeg", 0.0),
                };
                edit::transform_selection(&mut candidate, &items, &transform)
                    .map_err(|e| format!("edit error: {e}"))?;
            }
            "delete_selection" => {
                let items = selection_items(&input, "delete_selection")?;
                edit::delete_selection(&mut candidate, &items)
                    .map_err(|e| format!("edit error: {e}"))?;
            }
            other => return Err(format!("unknown edit op '{other}'")),
        }
        let text = serde_json::to_string(&candidate).map_err(|e| e.to_string())?;
        s.undo.push(current);
        if s.undo.len() > UNDO_DEPTH {
            s.undo.remove(0);
        }
        s.redo.clear();
        s.pattern = Some(candidate);
        s.result = None;
        s.uv_doc = None;
        s.uv_layout = None;
        s.output = text.into_bytes();
        s.message = format!("Pattern edited ({op}) and validated by muslin-core");
        Ok(())
    });
    match r {
        Some(()) => 0,
        None => 1,
    }
}

fn uv_payload(
    s: &State,
    doc: &UvEditDocument,
    layout: &UvLayout,
    result: &SimulationResult,
) -> Result<Value, String> {
    let overlap = doc
        .overlap
        .clone()
        .map(|value| serde_json::to_value(value).map_err(|e| e.to_string()))
        .transpose()?;
    let seams = doc.seam_set();
    let slots = uv_island_uv_slots(result, layout, &seams);
    let island_boxes: Vec<Value> = slots
        .iter()
        .enumerate()
        .map(|(index, vertices)| {
            let mut min_u = f64::INFINITY;
            let mut max_u = f64::NEG_INFINITY;
            let mut min_v = f64::INFINITY;
            let mut max_v = f64::NEG_INFINITY;
            for &vertex in vertices {
                if let Some(uv) = layout.uvs.get(vertex as usize) {
                    min_u = min_u.min(uv[0]);
                    max_u = max_u.max(uv[0]);
                    min_v = min_v.min(uv[1]);
                    max_v = max_v.max(uv[1]);
                }
            }
            json!({
                "index": index,
                "minU": if min_u.is_finite() { min_u } else { 0.0 },
                "minV": if min_v.is_finite() { min_v } else { 0.0 },
                "maxU": if max_u.is_finite() { max_u } else { 0.0 },
                "maxV": if max_v.is_finite() { max_v } else { 0.0 },
            })
        })
        .collect();
    let mut seam_uv_edges: Vec<[f64; 4]> = Vec::new();
    for (triangle_index, triangle) in result.triangles.iter().enumerate() {
        let corners = triangle_uvs(layout, triangle_index, triangle);
        for k in 0..3 {
            let a = triangle[k];
            let b = triangle[(k + 1) % 3];
            let key = (a.min(b), a.max(b));
            if seams.contains(&key) {
                let pa = corners[k];
                let pb = corners[(k + 1) % 3];
                seam_uv_edges.push([pa[0], pa[1], pb[0], pb[1]]);
            }
        }
    }
    Ok(json!({
        "ok": true,
        "triangles": result.triangles,
        "islandBoxes": island_boxes,
        "seamUvEdges": seam_uv_edges,
        "islands": layout.islands,
        "uvs": layout.uvs,
        "cornerUvs": layout.corner_uvs,
        "stats": layout.stats,
        "islandCount": layout.island_count,
        "seamCutEdges": layout.seam_cut_edges,
        "boundaryCutEdges": layout.boundary_cut_edges,
        "atlasCoverage": layout.atlas_coverage,
        "manualSeams": doc.manual_seams,
        "transforms": doc.transforms,
        "islandTransforms": (0..layout.islands.len())
            .map(|island| doc.island_transform(island))
            .collect::<Vec<_>>(),
        "overlap": overlap,
        "undoDepth": doc.undo.len(),
        "redoDepth": doc.redo.len(),
        "pattern": s.pattern,
        "message": s.message,
    }))
}

fn apply_uv(
    s: &mut State,
    doc: &mut UvEditDocument,
    result: &SimulationResult,
    note: String,
) -> Result<Value, String> {
    let (layout, _overlap) = doc
        .apply(result)
        .map_err(|e| format!("UV edit failed: {e}"))?;
    s.message = note;
    if let Some(pattern) = s.pattern.as_mut() {
        pattern.uv_edit = Some(doc.clone());
    }
    s.uv_doc = Some(doc.clone());
    s.uv_layout = Some(layout.clone());
    uv_payload(s, doc, &layout, result)
}

/// Manual UV seam and island edit on the simulated mesh, using
/// `muslin_core::uv_edit::UvEditDocument`. Input is a JSON object with an
/// `op` field; every changing op applies the document through the core,
/// stores it in `Pattern::uv_edit`, and returns the UV layout (UVs, islands,
/// distortion stats, overlap report, undo/redo depths) plus the pattern JSON:
///
/// - `{"op":"new"}` (or `"reset"`) starts a fresh document from the last result.
/// - `{"op":"restore"}` loads `Pattern::uv_edit` and checks it matches the mesh.
/// - `{"op":"pick","u":0.5,"v":0.5}` picks the nearest mesh edge in UV space.
/// - `{"op":"toggle_edge","a":0,"b":1}` marks or unmarks a manual UV seam.
/// - `{"op":"move","island":0,"du":0.1,"dv":0}` / `"rotate"` (`degrees`) /
///   `"scale"` (`factor`) transform one island; `{"op":"repack"}` clears
///   transforms; `"undo"` and `"redo"` step through the document history.
#[no_mangle]
pub extern "C" fn tm_uv() -> u32 {
    let r = with_state(|s| {
        let input = parse_input(s)?;
        let op = input
            .get("op")
            .and_then(Value::as_str)
            .ok_or_else(|| "uv edit needs an 'op' field".to_string())?;
        let result = s
            .result
            .clone()
            .ok_or_else(|| "no simulation result yet: run the simulation first".to_string())?;
        if op == "new" || op == "reset" {
            let name = s
                .pattern
                .as_ref()
                .map(|p| p.name.clone())
                .unwrap_or_default();
            let mut doc = UvEditDocument::new(name, &result);
            return apply_uv(
                s,
                &mut doc,
                &result,
                "UV edit started with a seam-aware layout from the last simulation".to_string(),
            );
        }
        if op == "restore" {
            let mut doc = s
                .pattern
                .as_ref()
                .and_then(|p| p.uv_edit.clone())
                .ok_or_else(|| "pattern has no saved UV edit".to_string())?;
            let note = format!(
                "Restored UV edit from the pattern: {} manual seam(s)",
                doc.manual_seams.len()
            );
            return apply_uv(s, &mut doc, &result, note);
        }
        if op == "pick" {
            let u = f64_of(&input, "u", 0.0);
            let v = f64_of(&input, "v", 0.0);
            let max_distance = f64_of(&input, "maxDistance", 0.035);
            let layout = s
                .uv_layout
                .as_ref()
                .ok_or_else(|| "UV editor is not open: run op new first".to_string())?;
            let edge = pick_uv_edge(&result, layout, [u, v], max_distance);
            return Ok(json!({
                "ok": true,
                "edge": edge.map(|(a, b)| [a, b]),
                "message": format!("Picked UV edge {:?}", edge),
            }));
        }
        let mut doc = s
            .uv_doc
            .clone()
            .ok_or_else(|| "UV editor is not open: run op new first".to_string())?;
        let island_count = s
            .uv_layout
            .as_ref()
            .map(|layout| layout.islands.len())
            .unwrap_or(0);
        let note = match op {
            "toggle_edge" => {
                let a = usize_of(&input, "a", 0) as u32;
                let b = usize_of(&input, "b", 0) as u32;
                let key = (a.min(b), a.max(b));
                let marked = doc
                    .manual_seams
                    .iter()
                    .any(|&[x, y]| (x.min(y), x.max(y)) == key);
                if marked {
                    doc.unmark_seam(&result, a, b)
                        .map_err(|e| format!("UV edit error: {e}"))?;
                    format!("Unmarked UV seam on edge {}-{}", key.0, key.1)
                } else {
                    doc.mark_seam(&result, a, b)
                        .map_err(|e| format!("UV edit error: {e}"))?;
                    format!("Marked UV seam on edge {}-{}", key.0, key.1)
                }
            }
            "mark" => {
                let a = usize_of(&input, "a", 0) as u32;
                let b = usize_of(&input, "b", 0) as u32;
                doc.mark_seam(&result, a, b)
                    .map_err(|e| format!("UV edit error: {e}"))?;
                format!("Marked UV seam on edge {}-{}", a.min(b), a.max(b))
            }
            "unmark" => {
                let a = usize_of(&input, "a", 0) as u32;
                let b = usize_of(&input, "b", 0) as u32;
                doc.unmark_seam(&result, a, b)
                    .map_err(|e| format!("UV edit error: {e}"))?;
                format!("Unmarked UV seam on edge {}-{}", a.min(b), a.max(b))
            }
            "move" => {
                let island = usize_of(&input, "island", 0);
                let du = f64_of(&input, "du", 0.0);
                let dv = f64_of(&input, "dv", 0.0);
                doc.move_island(island, du, dv, island_count)
                    .map_err(|e| format!("UV edit error: {e}"))?;
                format!("Moved UV island {island} by ({du:.3}, {dv:.3})")
            }
            "rotate" => {
                let island = usize_of(&input, "island", 0);
                let degrees = f64_of(&input, "degrees", 0.0);
                doc.rotate_island(island, degrees, island_count)
                    .map_err(|e| format!("UV edit error: {e}"))?;
                format!("Rotated UV island {island} by {degrees:.1} degrees")
            }
            "scale" => {
                let island = usize_of(&input, "island", 0);
                let factor = f64_of(&input, "factor", 1.0);
                doc.scale_island(island, factor, island_count)
                    .map_err(|e| format!("UV edit error: {e}"))?;
                format!("Scaled UV island {island} by {factor:.3}")
            }
            "repack" => {
                let changed = doc.repack();
                if changed {
                    "Repacked UV islands and cleared island transforms".to_string()
                } else {
                    "No island transforms to clear".to_string()
                }
            }
            "undo" => {
                if doc.undo() {
                    "Undid the last UV edit".to_string()
                } else {
                    "Nothing to undo in the UV edit".to_string()
                }
            }
            "redo" => {
                if doc.redo() {
                    "Redid the last UV edit".to_string()
                } else {
                    "Nothing to redo in the UV edit".to_string()
                }
            }
            other => return Err(format!("unknown UV edit op '{other}'")),
        };
        apply_uv(s, &mut doc, &result, note)
    });
    finish_json(r)
}

fn swap_pattern(s: &mut State, from_undo: bool) -> Result<(), String> {
    let (from, to) = if from_undo {
        (&mut s.undo, &mut s.redo)
    } else {
        (&mut s.redo, &mut s.undo)
    };
    let previous = from.pop().ok_or_else(|| {
        if from_undo {
            "nothing to undo".to_string()
        } else {
            "nothing to redo".to_string()
        }
    })?;
    if let Some(current) = s.pattern.replace(previous) {
        to.push(current);
    }
    s.result = None;
    s.uv_doc = None;
    s.uv_layout = None;
    let pattern = s.pattern.as_ref().expect("pattern was just set");
    let text = serde_json::to_string(pattern).map_err(|e| e.to_string())?;
    s.output = text.into_bytes();
    s.message = format!(
        "Pattern {} (undo depth {}, redo depth {})",
        if from_undo { "restored" } else { "reapplied" },
        s.undo.len(),
        s.redo.len()
    );
    Ok(())
}

/// Undo the last pattern edit; output is the restored pattern JSON.
#[no_mangle]
pub extern "C" fn tm_undo() -> u32 {
    let r = with_state(|s| swap_pattern(s, true));
    match r {
        Some(()) => 0,
        None => 1,
    }
}

/// Redo the last undone pattern edit; output is the restored pattern JSON.
#[no_mangle]
pub extern "C" fn tm_redo() -> u32 {
    let r = with_state(|s| swap_pattern(s, false));
    match r {
        Some(()) => 0,
        None => 1,
    }
}

/// Import an SVG or DXF pattern file through the core parser
/// (`muslin_core::import_pattern_str`), including outlines, holes, grain lines, notches,
/// piece and per-edge seam allowances, matching-edge seams, and the exact ignored-metadata
/// report. The input buffer holds the UTF-8 file text; the format is detected from the text.
#[no_mangle]
pub extern "C" fn tm_import_pattern() -> u32 {
    let r = with_state(|s| {
        let text = String::from_utf8(s.input.clone())
            .map_err(|e| format!("pattern file is not UTF-8: {e}"))?;
        if text.trim().is_empty() {
            return Err("choose an SVG or DXF pattern file first".to_string());
        }
        let trimmed = text.trim_start();
        let (format, label) = if trimmed.starts_with('<') {
            (PatternFormat::Svg, "svg")
        } else if text.contains("SECTION") {
            (PatternFormat::Dxf, "dxf")
        } else {
            return Err(
                "unsupported pattern file: expected an SVG document or an ASCII DXF with a SECTION"
                    .to_string(),
            );
        };
        let options = PatternImportOptions::default();
        let (pattern, report) = import_pattern_str(&text, "imported_pattern", format, &options)
            .map_err(|e| format!("pattern import failed: {e}"))?;
        let ignored = if report.ignored_metadata.is_empty() {
            "none".to_owned()
        } else {
            report.ignored_metadata.join(", ")
        };
        let out = serde_json::to_string(&json!({ "pattern": pattern, "report": report }))
            .map_err(|e| e.to_string())?;
        s.pattern = Some(pattern);
        s.result = None;
        s.undo.clear();
        s.redo.clear();
        s.uv_doc = None;
        s.uv_layout = None;
        s.message = format!(
            "Imported {} pattern: {} pieces, {} holes, {} grain lines, {} notches, {} seam allowance rules, {} annotations; approximations: {}; refusals: {}; ignored metadata: {}",
            label,
            report.piece_count,
            report.hole_count,
            report.grainline_count,
            report.notch_count,
            report.seam_allowance_count,
            report.annotation_count,
            if report.approximations.is_empty() { "none".to_owned() } else { report.approximations.join(" | ") },
            if report.refusals.is_empty() { "none".to_owned() } else { report.refusals.join(" | ") },
            ignored
        );
        s.output = out.into_bytes();
        Ok(())
    });
    match r {
        Some(()) => 0,
        None => 1,
    }
}

/// Open a `.muslin` pattern file (the core's pattern document JSON).
/// The input buffer holds the file bytes; the output is the canonical
/// pattern JSON. The core reader validates the document before it is kept,
/// and the edit history starts fresh.
#[no_mangle]
pub extern "C" fn tm_load_pattern() -> u32 {
    let r = with_state(|s| {
        let text = String::from_utf8(s.input.clone())
            .map_err(|e| format!("pattern file is not UTF-8: {e}"))?;
        // Lenient reader, like the desktop Open dialog: keep a malformed-semantics file so
        // the validation panel can list every issue and highlight the geometry.
        let pattern =
            Pattern::from_json_lenient(&text).map_err(|e| format!("pattern load failed: {e}"))?;
        let issues = muslin_core::validation_issues(&pattern);
        let out = serde_json::to_string(&pattern).map_err(|e| e.to_string())?;
        s.message = format!(
            "Pattern '{}' loaded from .muslin: {} pieces, {} bytes, {} validation issue(s)",
            pattern.name,
            pattern.pieces.len(),
            out.len(),
            issues.len()
        );
        s.pattern = Some(pattern);
        s.result = None;
        s.undo.clear();
        s.redo.clear();
        s.uv_doc = None;
        s.uv_layout = None;
        s.output = out.into_bytes();
        Ok(())
    });
    match r {
        Some(()) => 0,
        None => 1,
    }
}

/// Load a simulation result computed elsewhere (the Web Worker runs the
/// solver on its own wasm instance). Input is the terrain-free simulation
/// result JSON from `SimulationResult::to_json`; the core parses and
/// validates it, then exports use it like a local run.
/// Rebuilds a real `SimulationResult` from a v4 full share link's carried final
/// drape mesh: the pattern and run settings rebuild the same core mesh topology,
/// the carried positions are checked against it, and the result is validated by
/// `SimulationResult::validate` before it becomes the current result.
#[no_mangle]
pub extern "C" fn tm_load_shared_drape() -> u32 {
    let r = with_state(|s| {
        let input = parse_input(s)?;
        let pattern_value = input
            .get("pattern")
            .cloned()
            .ok_or_else(|| "shared drape is missing the pattern".to_string())?;
        let pattern: Pattern = serde_json::from_value(pattern_value)
            .map_err(|e| format!("shared drape pattern error: {e}"))?;
        let summary: muslin_core::SimulationSummary = serde_json::from_value(
            input
                .get("summary")
                .cloned()
                .ok_or_else(|| "shared drape is missing its summary".to_string())?,
        )
        .map_err(|e| format!("shared drape summary error: {e}"))?;
        let flat = input
            .get("positions")
            .and_then(Value::as_array)
            .ok_or_else(|| "shared drape is missing its final positions".to_string())?;
        if flat.is_empty() || flat.len() % 3 != 0 {
            return Err("shared drape positions must be a non-empty multiple of 3".to_string());
        }
        let mut positions = Vec::with_capacity(flat.len() / 3);
        for chunk in flat.chunks(3) {
            let x = chunk[0]
                .as_f64()
                .ok_or_else(|| "shared drape position is not a number".to_string())?;
            let y = chunk[1]
                .as_f64()
                .ok_or_else(|| "shared drape position is not a number".to_string())?;
            let z = chunk[2]
                .as_f64()
                .ok_or_else(|| "shared drape position is not a number".to_string())?;
            positions.push(muslin_core::math::Vec3::new(x, y, z));
        }
        let mut config = SimConfig::default();
        let fabric_name = input
            .get("fabric")
            .and_then(Value::as_str)
            .unwrap_or("cotton_poplin");
        let fabric = FabricKind::from_str(fabric_name).map_err(|e| format!("fabric error: {e}"))?;
        config.apply_fabric(fabric);
        config.steps = usize_of(&input, "steps", 80).clamp(1, 1000);
        config.substeps = usize_of(&input, "substeps", 1).clamp(1, 16);
        config.iterations = usize_of(&input, "iterations", 4).clamp(1, 64);
        config.spacing_mm = f64_of(&input, "spacingMm", 45.0).clamp(5.0, 120.0);
        config.flatten_tolerance_mm = f64_of(&input, "flattenToleranceMm", 0.5).clamp(0.05, 2.0);
        config.wind_speed_m_s = f64_of(&input, "windSpeedMS", 0.0).max(0.0);
        config.avatar = input
            .get("avatar")
            .and_then(Value::as_bool)
            .unwrap_or(false);
        config.self_collision = input
            .get("selfCollision")
            .and_then(Value::as_bool)
            .unwrap_or(false);
        if let Some(size) = input.get("bodySize").and_then(Value::as_str) {
            config.body_size = muslin_core::BodySize::from_str(size)
                .map_err(|e| format!("body size error: {e}"))?;
        }
        if let Some(pose) = input.get("bodyPose").and_then(Value::as_str) {
            config.body_pose = muslin_core::BodyPose::from_str(pose)
                .map_err(|e| format!("body pose error: {e}"))?;
        }
        config
            .validate()
            .map_err(|e| format!("shared drape config error: {e}"))?;
        let topology = muslin_core::mesh::build_topology(&pattern, &config.mesh_config())
            .map_err(|e| format!("shared drape topology error: {e}"))?;
        if topology.pattern_positions_mm.len() != positions.len() {
            return Err(format!(
                "shared drape has {} particles but this pattern and spacing rebuild {} particles; the link's layout was made with a different pattern or spacing",
                positions.len(), topology.pattern_positions_mm.len()
            ));
        }
        if topology.triangles.len() != summary.triangle_count {
            return Err(format!(
                "shared drape has {} triangles in its summary but this pattern rebuilds {} triangles",
                summary.triangle_count, topology.triangles.len()
            ));
        }
        let triangles: Vec<[u32; 3]> = topology
            .triangles
            .iter()
            .map(|t| [t[0] as u32, t[1] as u32, t[2] as u32])
            .collect();
        let pieces: Vec<muslin_core::ResultPieceRegion> = topology
            .pieces
            .iter()
            .map(|p| muslin_core::ResultPieceRegion {
                id: p.piece_id.clone(),
                name: p.name.clone(),
                particle_range: [p.particle_range.start, p.particle_range.end],
                triangle_range: [p.triangle_range.start, p.triangle_range.end],
            })
            .collect();
        let seam_lines: Vec<muslin_core::ResultSeamLine> = topology
            .seam_particles
            .iter()
            .map(|c| muslin_core::ResultSeamLine {
                piece: c.piece.clone(),
                seam: c.seam.clone(),
                particles: c.particles.clone(),
            })
            .collect();
        let notch_marks: Vec<muslin_core::sim::ResultNotchMark> = topology
            .notch_particles
            .iter()
            .map(|n| muslin_core::sim::ResultNotchMark {
                notch: n.notch.clone(),
                piece: n.piece.clone(),
                particle: n.particle,
                label: n.label.clone(),
                kind: n.kind,
            })
            .collect();
        let shared_rig: Option<muslin_core::rig::RigData> = match input.get("rig") {
            Some(value) if !value.is_null() => {
                let rig: muslin_core::rig::RigData = serde_json::from_value(value.clone())
                    .map_err(|e| format!("shared rig error: {e}"))?;
                rig.validate(positions.len())
                    .map_err(|e| format!("shared rig is not valid: {e}"))?;
                Some(rig)
            }
            _ => None,
        };
        let result = SimulationResult {
            schema_version: muslin_core::RESULT_SCHEMA_VERSION,
            muslin_version: muslin_core::VERSION.to_owned(),
            pattern_name: topology.pattern_name.clone(),
            config: config.clone(),
            pieces,
            sewing: topology.sewing_reports.clone(),
            summary,
            positions_m: positions,
            triangles: triangles.clone(),
            pattern_positions_mm: topology.pattern_positions_mm.clone(),
            frames: Vec::new(),
            seam_lines,
            notch_marks,
            pinned_particles: topology.pinned_particles.clone(),
            tacks: Vec::new(),
            trims: Vec::new(),
            buttonholes: Vec::new(),
            avatar_mesh: None,
            rig: shared_rig,
        };
        result
            .validate()
            .map_err(|e| format!("shared drape result is not valid: {e}"))?;
        let positions_flat: Vec<f32> = result
            .positions_m
            .iter()
            .flat_map(|p| [p.x as f32, p.y as f32, p.z as f32])
            .collect();
        let pattern_positions_flat: Vec<f32> = result
            .pattern_positions_mm
            .iter()
            .flat_map(|p| [p.x as f32, p.y as f32])
            .collect();
        let triangle_indices: Vec<u32> = result
            .triangles
            .iter()
            .flat_map(|t| [t[0], t[1], t[2]])
            .collect();
        let avatar_mesh = muslin_core::mannequin_mesh_custom(
            config.body_size,
            config.body_pose,
            config.avatar_measurements,
            config.pose_blend,
        );
        let avatar_positions: Vec<f32> = avatar_mesh
            .positions_m
            .iter()
            .flat_map(|p| [p.x as f32, p.y as f32, p.z as f32])
            .collect();
        let avatar_normals: Vec<f32> = avatar_mesh
            .normals_m
            .iter()
            .flat_map(|n| [n.x as f32, n.y as f32, n.z as f32])
            .collect();
        let avatar_indices: Vec<u32> = avatar_mesh
            .triangles
            .iter()
            .flat_map(|t| [t[0], t[1], t[2]])
            .collect();
        let out = json!({
            "ok": true,
            "coreVersion": muslin_core::VERSION,
            "template": "",
            "patternName": result.pattern_name,
            "solver": "carried-drape",
            "steps": config.steps,
            "simulatedTimeS": result.summary.simulated_time_s,
            "particles": result.positions_m.len(),
            "triangles": result.triangles.len(),
            "pieces": result.pieces.len(),
            "pieceRegions": result.pieces.iter().map(|piece| json!({
                "id": piece.id,
                "particles": [piece.particle_range[0], piece.particle_range[1]],
            })).collect::<Vec<Value>>(),
            "positions": positions_flat,
            "patternPositions": pattern_positions_flat,
            "frames": [],
            "frameStride": 10,
            "avatarMesh": {
                "source": "mannequin",
                "bodySize": format!("{:?}", config.body_size),
                "bodyPose": format!("{:?}", config.body_pose),
                "vertices": avatar_mesh.positions_m.len(),
                "triangles": avatar_mesh.triangles.len(),
                "positions": avatar_positions,
                "normals": avatar_normals,
                "indices": avatar_indices,
            },
            "bodyMotion": "none",
            "bodyMotionCycles": 1,
            "bodyMotionPeakDisplacementM": 0.0,
            "rigAnimation": false,
            "rig": null,
            "triangleIndices": triangle_indices,
            "trims": [],
            "buttonholes": [],
            "sewing": result.sewing,
            "summary": result.summary,
            "config": {
                "steps": config.steps,
                "dtS": config.dt_s,
                "substeps": config.substeps,
                "iterations": config.iterations,
                "spacingMm": config.spacing_mm,
                "fabric": fabric.as_str(),
                "avatar": config.avatar,
                "windSpeedMS": config.wind_speed_m_s,
                "bodyMotion": "none",
                "bodyMotionCycles": 1,
                "rigAnimation": false,
            },
        });
        s.pattern = Some(pattern);
        s.result = Some(result);
        s.last_config = Some(config);
        s.uv_doc = None;
        s.uv_layout = None;
        s.undo.clear();
        s.redo.clear();
        s.output = out.to_string().into_bytes();
        s.message = format!(
            "Shared drape restored: {} particles, {} triangles, {} steps",
            s.result.as_ref().map(|r| r.positions_m.len()).unwrap_or(0),
            s.result.as_ref().map(|r| r.triangles.len()).unwrap_or(0),
            s.result.as_ref().map(|r| r.summary.step_count).unwrap_or(0),
        );
        Ok(())
    });
    match r {
        Some(()) => 0,
        None => 1,
    }
}

/// Full rig JSON (`RigData`, including joint clips with rotations/translations) of the current result; `null` when no rig.
#[no_mangle]
pub extern "C" fn tm_rig_json() -> u32 {
    let r = with_state(|s| {
        let text = match s.result.as_ref().and_then(|result| result.rig.as_ref()) {
            Some(rig) => serde_json::to_string(rig).map_err(|e| e.to_string())?,
            None => "null".to_owned(),
        };
        s.output = text.into_bytes();
        s.message = "ok".to_owned();
        Ok(())
    });
    match r {
        Some(()) => 0,
        None => 1,
    }
}

/// Import rig JSON (`RigData`) onto the current simulation result and validate it against
/// the result's cloth vertices. Input is rig JSON text; output is the imported rig JSON.
#[no_mangle]
pub extern "C" fn tm_rig_import() -> u32 {
    let r = with_state(|s| {
        let text = String::from_utf8(s.input.clone())
            .map_err(|e| format!("rig JSON is not UTF-8: {e}"))?;
        let rig: muslin_core::RigData =
            serde_json::from_str(&text).map_err(|e| format!("rig JSON error: {e}"))?;
        let result = s
            .result
            .as_mut()
            .ok_or_else(|| "no simulation result yet: run a simulation first".to_string())?;
        rig.validate(result.positions_m.len())
            .map_err(|e| format!("imported rig is not valid: {e}"))?;
        let output = serde_json::to_string(&rig).map_err(|e| e.to_string())?;
        s.message = format!(
            "Imported rig JSON: {} joints, {} clips, {} IK handles{}",
            rig.joints.len(),
            rig.clips.len(),
            rig.ik_handles.len(),
            if rig.secondary_rig.is_some() {
                " and a secondary rig"
            } else {
                ""
            }
        );
        result.rig = Some(rig);
        s.output = output.into_bytes();
        Ok(())
    });
    match r {
        Some(()) => 0,
        None => 1,
    }
}

#[no_mangle]
pub extern "C" fn tm_load_result() -> u32 {
    let r = with_state(|s| {
        let text =
            String::from_utf8(s.input.clone()).map_err(|e| format!("result is not UTF-8: {e}"))?;
        let result =
            SimulationResult::from_json(&text).map_err(|e| format!("result load failed: {e}"))?;
        s.message = format!(
            "Simulation result loaded: {} steps, {} particles",
            result.summary.step_count,
            result.positions_m.len()
        );
        s.last_config = Some(result.config.clone());
        s.result = Some(result);
        s.uv_doc = None;
        s.uv_layout = None;
        s.output.clear();
        Ok(())
    });
    match r {
        Some(()) => 0,
        None => 1,
    }
}

fn base64_encode(bytes: &[u8]) -> String {
    const TABLE: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(bytes.len().div_ceil(3) * 4);
    for chunk in bytes.chunks(3) {
        let b0 = chunk[0] as u32;
        let b1 = *chunk.get(1).unwrap_or(&0) as u32;
        let b2 = *chunk.get(2).unwrap_or(&0) as u32;
        let n = (b0 << 16) | (b1 << 8) | b2;
        out.push(TABLE[((n >> 18) & 63) as usize] as char);
        out.push(TABLE[((n >> 12) & 63) as usize] as char);
        if chunk.len() > 1 {
            out.push(TABLE[((n >> 6) & 63) as usize] as char);
        } else {
            out.push('=');
        }
        if chunk.len() > 2 {
            out.push(TABLE[(n & 63) as usize] as char);
        } else {
            out.push('=');
        }
    }
    out
}

/// Decode standard base64 (with optional whitespace). Returns a named error on bad input.
fn base64_decode(text: &str) -> std::result::Result<Vec<u8>, String> {
    let mut out = Vec::with_capacity(text.len() * 3 / 4);
    let mut buffer: u32 = 0;
    let mut bits = 0u32;
    for ch in text.bytes() {
        if ch.is_ascii_whitespace() {
            continue;
        }
        let value = match ch {
            b'A'..=b'Z' => ch - b'A',
            b'a'..=b'z' => ch - b'a' + 26,
            b'0'..=b'9' => ch - b'0' + 52,
            b'+' => 62,
            b'/' => 63,
            b'=' => continue,
            other => {
                return Err(format!(
                    "base64 input has an invalid character 0x{other:02x}"
                ))
            }
        };
        buffer = (buffer << 6) | u32::from(value);
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            out.push(((buffer >> bits) & 0xff) as u8);
        }
    }
    Ok(out)
}

fn parse_process(input: &Value) -> Result<MeshProcessOptions, String> {
    let process = input.get("process");
    let decimate = process
        .and_then(|p| p.get("decimateTriangles"))
        .and_then(Value::as_f64)
        .filter(|v| v.is_finite() && *v > 0.0)
        .map(|v| (v.round() as usize).max(4));
    let remesh_text = process
        .and_then(|p| p.get("remesh"))
        .and_then(Value::as_str)
        .unwrap_or("none");
    let remesh = RemeshMode::parse(remesh_text).map_err(|e| format!("remesh option error: {e}"))?;
    let target_edge_mm = process
        .and_then(|p| p.get("targetEdgeMm"))
        .and_then(Value::as_f64)
        .filter(|v| v.is_finite() && *v > 0.0);
    let options = MeshProcessOptions {
        decimate_triangles: decimate,
        remesh,
        target_edge_mm,
    };
    options
        .validate()
        .map_err(|e| format!("mesh density option error: {e}"))?;
    Ok(options)
}

fn parse_paint(input: &Value) -> Result<FabricPaint, String> {
    let mut paint = FabricPaint::default();
    if let Some(texture) = input.get("texture") {
        if let Some(pattern) = texture.get("pattern").and_then(Value::as_str) {
            paint.pattern =
                FabricPattern::parse(pattern).map_err(|e| format!("texture option error: {e}"))?;
        }
        if let Some(size) = texture.get("size").and_then(Value::as_f64) {
            paint.size = size.round().clamp(64.0, 1024.0) as u32;
        }
        let read_color = |key: &str| -> Option<[u8; 3]> {
            let arr = texture.get(key)?.as_array()?;
            if arr.len() != 3 {
                return None;
            }
            Some([
                arr[0].as_f64()?.round().clamp(0.0, 255.0) as u8,
                arr[1].as_f64()?.round().clamp(0.0, 255.0) as u8,
                arr[2].as_f64()?.round().clamp(0.0, 255.0) as u8,
            ])
        };
        if let Some(color) = read_color("baseColor") {
            paint.base_color = color;
        }
        if let Some(color) = read_color("accentColor") {
            paint.accent_color = color;
        }
    }
    paint
        .validate()
        .map_err(|e| format!("texture option error: {e}"))?;
    Ok(paint)
}

fn export_file(name: &str, mime: &str, bytes: &[u8]) -> Value {
    json!({
        "name": name,
        "mime": mime,
        "bytes": bytes.len(),
        "base64": base64_encode(bytes),
    })
}

/// Export with mesh-density and texture options. Returns the file list (base64) plus the core
/// mesh-process report (counts and UV distortion).
fn export_request(s: &State, input: &Value) -> Result<Value, String> {
    let result = s
        .result
        .as_ref()
        .ok_or_else(|| "no simulation result yet: run the simulation first".to_string())?;
    let format = input.get("format").and_then(Value::as_str).unwrap_or("obj");
    let mesh_state = match input
        .get("meshState")
        .and_then(Value::as_str)
        .unwrap_or("draped")
    {
        "flat" => MeshState::Flat,
        "draped" => MeshState::Draped,
        other => return Err(format!("unknown mesh state '{other}' (use draped or flat)")),
    };
    let process = parse_process(input)?;
    let manual = s.pattern.as_ref().and_then(|p| p.uv_edit.clone());
    let base = input
        .get("baseName")
        .and_then(Value::as_str)
        .filter(|b| !b.trim().is_empty())
        .unwrap_or("muslin");
    let obj_options = ObjOptions {
        uv_method: UvMethod::SeamAware,
        process: process.clone(),
        uv_edit: manual.clone(),
        mesh_state,
    };
    let gltf_options = GltfOptions {
        include_uvs: true,
        include_animation: false,
        include_colors: true,
        include_materials: true,
        uv_method: UvMethod::SeamAware,
        process,
        uv_edit: manual.clone(),
        mesh_state,
    };
    let report = if format == "svg" {
        None
    } else {
        let diagnostics = export_diagnostics(result, &obj_options)
            .map_err(|e| format!("export diagnostics failed: {e}"))?;
        Some(serde_json::to_value(diagnostics.mesh).map_err(|e| e.to_string())?)
    };
    let mut files: Vec<Value> = Vec::new();
    #[allow(clippy::needless_late_init)]
    let label: &str;
    match format {
        "obj" => {
            let text = export_obj_with_options(result, &obj_options)
                .map_err(|e| format!("OBJ export failed: {e}"))?;
            files.push(export_file(
                &format!("{base}.obj"),
                "text/plain",
                text.as_bytes(),
            ));
            label = "OBJ";
        }
        "gltf" => {
            let text = export_gltf_string(result, &gltf_options)
                .map_err(|e| format!("glTF export failed: {e}"))?;
            files.push(export_file(
                &format!("{base}.gltf"),
                "model/gltf+json",
                text.as_bytes(),
            ));
            label = "glTF";
        }
        "glb" => {
            let bytes = export_glb_bytes(result, &gltf_options)
                .map_err(|e| format!("GLB export failed: {e}"))?;
            files.push(export_file(
                &format!("{base}.glb"),
                "model/gltf-binary",
                &bytes,
            ));
            label = "GLB";
        }
        "fbx" => {
            let text = export_fbx_with_options(result, &obj_options)
                .map_err(|e| format!("FBX export failed: {e}"))?;
            files.push(export_file(
                &format!("{base}.fbx"),
                "text/plain",
                text.as_bytes(),
            ));
            label = "ASCII FBX";
        }
        "fbx-binary" => {
            let bytes = export_fbx_binary_with_options(result, &obj_options)
                .map_err(|e| format!("binary FBX export failed: {e}"))?;
            files.push(export_file(
                &format!("{base}.fbx"),
                "application/octet-stream",
                &bytes,
            ));
            label = "Binary FBX 7.4 (mesh, rig, skin, clips)";
        }
        "obj-textured" => {
            let paint = parse_paint(input)?;
            let textured = export_obj_with_texture(result, &obj_options, &paint)
                .map_err(|e| format!("textured OBJ export failed: {e}"))?;
            files.push(export_file(
                &format!("{base}.obj"),
                "text/plain",
                textured.obj.as_bytes(),
            ));
            files.push(export_file(
                "muslin.mtl",
                "text/plain",
                textured.mtl.as_bytes(),
            ));
            files.push(export_file(
                "muslin_fabric_texture.png",
                "image/png",
                &textured.texture.png_rgb,
            ));
            label = "Textured OBJ";
        }
        "gltf-textured" => {
            let paint = parse_paint(input)?;
            let text = export_gltf_string_with_texture(result, &gltf_options, &paint)
                .map_err(|e| format!("textured glTF export failed: {e}"))?;
            files.push(export_file(
                &format!("{base}.gltf"),
                "model/gltf+json",
                text.as_bytes(),
            ));
            label = "Textured glTF";
        }
        "glb-textured" => {
            let paint = parse_paint(input)?;
            let bytes = export_glb_bytes_with_texture(result, &gltf_options, &paint)
                .map_err(|e| format!("textured GLB export failed: {e}"))?;
            files.push(export_file(
                &format!("{base}.glb"),
                "model/gltf-binary",
                &bytes,
            ));
            label = "Textured GLB";
        }
        "svg" => {
            let text = render_preview_svg(
                result,
                &PreviewOptions {
                    width: 1200,
                    height: 800,
                },
            )
            .map_err(|e| format!("SVG preview failed: {e}"))?;
            files.push(export_file(
                &format!("{base}.svg"),
                "image/svg+xml",
                text.as_bytes(),
            ));
            label = "SVG preview";
        }
        other => {
            return Err(format!(
                "unknown export format '{other}' (use obj, gltf, glb, fbx, fbx-binary, obj-textured, gltf-textured, glb-textured or svg)"
            ));
        }
    }
    let total: usize = files
        .iter()
        .filter_map(|f| f.get("bytes").and_then(Value::as_u64))
        .map(|b| b as usize)
        .sum();
    let message = format!(
        "{label} exported: {} file(s), {total} bytes, {} mesh{}",
        files.len(),
        match mesh_state {
            MeshState::Draped => "draped",
            MeshState::Flat => "flat pattern",
        },
        if manual.is_some() {
            " with the manual UV edit"
        } else {
            ""
        }
    );
    Ok(json!({
        "ok": true,
        "label": label,
        "format": format,
        "meshState": match mesh_state { MeshState::Draped => "draped", MeshState::Flat => "flat" },
        "manualUv": manual.is_some(),
        "files": files,
        "report": report,
        "message": message,
    }))
}

/// Parse an exported OBJ or ASCII FBX mesh through the core importers and report its counts.
#[no_mangle]
pub extern "C" fn tm_import_mesh() -> u32 {
    let r = with_state(|s| {
        let input = parse_input(s)?;
        let format = input
            .get("format")
            .and_then(Value::as_str)
            .unwrap_or("obj")
            .to_ascii_lowercase();
        let text = input.get("text").and_then(Value::as_str);
        let bytes = match input.get("base64").and_then(Value::as_str) {
            Some(b64) => Some(base64_decode(b64)?),
            None => None,
        };
        let (document, rig, imported_format) = match format.as_str() {
            "obj" => {
                let text = text.ok_or_else(|| "OBJ mesh import needs 'text'".to_string())?;
                (
                    import_obj_string(text).map_err(|e| format!("OBJ import failed: {e}"))?,
                    None,
                    "obj".to_owned(),
                )
            }
            "fbx" | "fbx-binary" => {
                let imported = if let Some(bytes) = &bytes {
                    muslin_core::import_fbx_auto(bytes)
                        .map_err(|e| format!("FBX import failed: {e}"))?
                } else {
                    let text =
                        text.ok_or_else(|| "FBX mesh import needs 'text' or 'base64'".to_string())?;
                    muslin_core::import_fbx_auto(text.as_bytes())
                        .map_err(|e| format!("FBX import failed: {e}"))?
                };
                (imported.document, imported.rig, imported.format)
            }
            other => {
                return Err(format!(
                    "unknown mesh import format '{other}' (use obj, fbx or fbx-binary)"
                ))
            }
        };
        let mut summary = mesh_document_summary(&document);
        summary["ok"] = json!(true);
        summary["requestedFormat"] = json!(format);
        summary["importedFormat"] = json!(imported_format);
        if let Some(rig) = &rig {
            summary["rig"] = json!({
                "joints": rig.joints.len(),
                "clips": rig.clips.iter().map(|clip| clip.name.clone()).collect::<Vec<_>>(),
                "skinnedVertices": rig.vertex_weights.len(),
                "sourceFrameCount": rig.source_frame_count,
            });
        }
        s.message = match &rig {
            Some(rig) => format!(
                "Imported {} mesh: {} vertices, {} triangles, {} groups, {} joints, {} clip(s)",
                imported_format.to_ascii_uppercase(),
                document.stats.vertices,
                document.stats.triangles,
                document.stats.groups,
                rig.joints.len(),
                rig.clips.len()
            ),
            None => format!(
                "Imported {} mesh: {} vertices, {} triangles, {} groups",
                imported_format.to_ascii_uppercase(),
                document.stats.vertices,
                document.stats.triangles,
                document.stats.groups
            ),
        };
        s.output = summary.to_string().into_bytes();
        Ok(())
    });
    match r {
        Some(()) => 0,
        None => 1,
    }
}

fn rig_vec3(v: &Value, key: &str) -> Result<[f64; 3], String> {
    if let Some(arr) = v.get(key).and_then(Value::as_array) {
        if arr.len() == 3 {
            return Ok([
                arr[0].as_f64().unwrap_or(f64::NAN),
                arr[1].as_f64().unwrap_or(f64::NAN),
                arr[2].as_f64().unwrap_or(f64::NAN),
            ]);
        }
    }
    Err(format!("rig action needs '{key}' as [x, y, z]"))
}

type SkinUndo = Option<(u64, Vec<[u16; 4]>, Vec<[f32; 4]>)>;

thread_local! {
    static SKIN_UNDO: std::cell::RefCell<SkinUndo> = const { std::cell::RefCell::new(None) };
}

fn skin_paint_json(report: &muslin_core::PaintReport) -> Value {
    json!({
        "joint": report.joint_index,
        "jointName": report.joint_name,
        "falloff": report.falloff,
        "radiusM": report.radius_m,
        "strength": report.strength,
        "affectedVertices": report.affected_vertices,
        "weightedVertices": report.weighted_vertices,
        "maxWeightDelta": report.max_weight_delta,
        "meanWeightDelta": report.mean_weight_delta,
        "weightSumMin": report.weight_sum_min,
        "weightSumMax": report.weight_sum_max,
    })
}

/// Edit the current result's rig through the same core functions as the desktop rig panel:
/// joint add/remove/rename/move/parent, bind-pose position, clip create/rename/delete and
/// authored joint keys, plus IK handles. Input is JSON with `action`:
/// `get`, `update_joint`, `add_joint`, `remove_joint`, `set_bind_pose`, `create_clip`,
/// `set_key`, `delete_key`, `set_easing`, `retarget`, `delete_clip`, `rename_clip`,
/// `add_ik`, `update_ik`, `remove_ik`, `apply_ik`, `pose_clip`. Output is
/// `{ok, message, rig}` with the full rig (joints, clips with easings, tracks, IK handles,
/// secondary rig); `apply_ik` also returns `ikReport` with the measured end-effector error
/// before and after the solve; `pose_clip` (input `clip`, `time`) also returns `pose` with
/// skinned cloth positions and joint world transforms for the live preview before export.
#[no_mangle]
pub extern "C" fn tm_rig_apply() -> u32 {
    let r = with_state(|s| {
        let input = parse_input(s)?;
        let action = str_field(&input, "action", "rig action")?.to_owned();
        let result = s
            .result
            .as_mut()
            .ok_or_else(|| "no simulation result yet: run a simulation first".to_string())?;
        if result.rig.is_none() {
            if result.frames.len() < 2 {
                return Err("result has no rig and fewer than two captured frames".to_string());
            }
            result.rig = Some(muslin_core::generate_rig(result));
        }
        if action == "pose_clip" {
            let clip = str_field(&input, "clip", "pose_clip")?.to_owned();
            let time = f64_of(&input, "time", 0.0);
            let rig = result.rig.as_ref().expect("rig ensured");
            let pose = muslin_core::pose_rig_clip(rig, &result.positions_m, &clip, time)
                .map_err(|e| e.to_string())?;
            let positions: Vec<f32> = pose
                .vertices_m
                .iter()
                .flat_map(|p| [p.x as f32, p.y as f32, p.z as f32])
                .collect();
            let rig_json = rig_json_full(rig);
            return Ok(json!({
                "ok": true,
                "message": format!(
                    "Posed clip '{}' at {:.3} s on {} vertices (max move {:.4} m)",
                    pose.clip,
                    pose.sampled_time_s,
                    pose.vertices_m.len(),
                    pose.max_displacement_m
                ),
                "rig": rig_json,
                "pose": {
                    "clip": pose.clip,
                    "timeS": pose.time_s,
                    "sampledTimeS": pose.sampled_time_s,
                    "durationS": pose.duration_s,
                    "iterations": 1,
                    "vertices": pose.vertices_m.len(),
                    "joints": pose.joint_world_positions_m.len(),
                    "jointWorldPositions": pose.joint_world_positions_m,
                    "jointWorldRotations": pose.joint_world_rotations,
                    "maxDisplacementM": pose.max_displacement_m,
                    "movedVertices": pose.moved_vertices,
                    "positions": positions,
                },
            }));
        }
        let mut ik_report: Option<muslin_core::IkSolveReport> = None;
        let positions_for_skin = result.positions_m.clone();
        let mut skin_extra: Option<Value> = None;
        let mut skin_paint: Option<Value> = None;
        let mut skin_preview: Option<Value> = None;
        let message = {
            let rig = result.rig.as_mut().expect("rig ensured");
            match action.as_str() {
                "get" => "Loaded rig".to_string(),
                "update_joint" => {
                    let index = usize_of(&input, "index", 0).min(rig.joints.len() - 1);
                    let old_name = rig.joints[index].name.clone();
                    let new_name = input
                        .get("name")
                        .and_then(Value::as_str)
                        .map(str::trim)
                        .filter(|n| !n.is_empty())
                        .map(str::to_owned)
                        .unwrap_or_else(|| old_name.clone());
                    if new_name != old_name {
                        muslin_core::rename_joint(rig, &old_name, &new_name)
                            .map_err(|e| e.to_string())?;
                    }
                    let position = [
                        f64_of(&input, "x", rig.joints[index].rest_position_m[0]),
                        f64_of(&input, "y", rig.joints[index].rest_position_m[1]),
                        f64_of(&input, "z", rig.joints[index].rest_position_m[2]),
                    ];
                    muslin_core::set_bind_pose_joint(rig, &new_name, position)
                        .map_err(|e| e.to_string())?;
                    let parent = match input.get("parent") {
                        None => rig.joints[index].parent,
                        Some(Value::Null) => None,
                        Some(v) => v.as_u64().map(|n| n as usize).or_else(|| {
                            v.as_str()
                                .and_then(|name| rig.joints.iter().position(|j| j.name == name))
                        }),
                    };
                    if rig.joints[index].parent != parent {
                        muslin_core::set_joint_parent(rig, &new_name, parent)
                            .map_err(|e| e.to_string())?;
                    }
                    format!("Updated joint [{index}] '{new_name}' bind pose and parent")
                }
                "add_joint" => {
                    let base = input
                        .get("name")
                        .and_then(Value::as_str)
                        .map(str::trim)
                        .filter(|n| !n.is_empty())
                        .map(str::to_owned)
                        .unwrap_or_else(|| format!("joint_{}", rig.joints.len()));
                    let mut name = base.clone();
                    let mut suffix = 2usize;
                    while rig.joints.iter().any(|j| j.name == name) {
                        name = format!("{base}_{suffix}");
                        suffix += 1;
                    }
                    let parent = match input.get("parent") {
                        None | Some(Value::Null) => None,
                        Some(v) => v.as_u64().map(|n| n as usize),
                    };
                    let position = [
                        f64_of(&input, "x", 0.0),
                        f64_of(&input, "y", 0.5),
                        f64_of(&input, "z", 0.0),
                    ];
                    let index = muslin_core::add_joint(rig, &name, parent, position)
                        .map_err(|e| e.to_string())?;
                    format!("Added joint [{index}] '{name}'")
                }
                "remove_joint" => {
                    let index = usize_of(&input, "index", 0).min(rig.joints.len() - 1);
                    let name = rig.joints[index].name.clone();
                    muslin_core::remove_joint(rig, index).map_err(|e| e.to_string())?;
                    format!("Removed joint [{index}] '{name}' and remapped skin and clips")
                }
                "set_bind_pose" => {
                    let joint = str_field(&input, "joint", "set_bind_pose")?;
                    let position = rig_vec3(&input, "position")?;
                    muslin_core::set_bind_pose_joint(rig, joint, position)
                        .map_err(|e| e.to_string())?;
                    format!(
                        "Set bind pose of '{joint}' to ({:.3}, {:.3}, {:.3}) m",
                        position[0], position[1], position[2]
                    )
                }
                "create_clip" => {
                    let name = str_field(&input, "name", "create_clip")?;
                    let times: Vec<f64> = input
                        .get("times")
                        .and_then(Value::as_array)
                        .map(|a| a.iter().filter_map(Value::as_f64).collect())
                        .filter(|v: &Vec<f64>| !v.is_empty())
                        .unwrap_or_else(|| vec![0.0, 0.5]);
                    let index =
                        muslin_core::create_clip(rig, name, &times).map_err(|e| e.to_string())?;
                    format!(
                        "Created clip '{name}' [{index}] with {} key(s)",
                        times.len()
                    )
                }
                "set_key" => {
                    let clip = str_field(&input, "clip", "set_key")?;
                    let joint = str_field(&input, "joint", "set_key")?;
                    let time = f64_of(&input, "time", 0.0);
                    let rotation = match input.get("rotation").and_then(Value::as_array) {
                        Some(arr) if arr.len() == 4 => [
                            arr[0].as_f64().unwrap_or(f64::NAN),
                            arr[1].as_f64().unwrap_or(f64::NAN),
                            arr[2].as_f64().unwrap_or(f64::NAN),
                            arr[3].as_f64().unwrap_or(f64::NAN),
                        ],
                        _ => [
                            f64_of(&input, "qx", 0.0),
                            f64_of(&input, "qy", 0.0),
                            f64_of(&input, "qz", 0.0),
                            f64_of(&input, "qw", 1.0),
                        ],
                    };
                    let translation = input
                        .get("translation")
                        .and_then(Value::as_array)
                        .filter(|a| a.len() == 3)
                        .map(|a| {
                            [
                                a[0].as_f64().unwrap_or(f64::NAN),
                                a[1].as_f64().unwrap_or(f64::NAN),
                                a[2].as_f64().unwrap_or(f64::NAN),
                            ]
                        });
                    muslin_core::set_clip_key(rig, clip, joint, time, rotation, translation)
                        .map_err(|e| e.to_string())?;
                    format!("Set key t={time:.3} s on clip '{clip}' joint '{joint}'")
                }
                "delete_key" => {
                    let clip = str_field(&input, "clip", "delete_key")?;
                    let time = f64_of(&input, "time", 0.0);
                    let index =
                        muslin_core::delete_clip_key(rig, clip, time).map_err(|e| e.to_string())?;
                    format!("Deleted key [{index}] at t={time:.3} s from clip '{clip}'")
                }
                "set_easing" => {
                    let clip = str_field(&input, "clip", "set_easing")?;
                    let time = f64_of(&input, "time", 0.0);
                    let easing_name = str_field(&input, "easing", "set_easing")?;
                    let easing = muslin_core::ClipEasing::from_name(easing_name).ok_or_else(|| {
                        format!(
                            "unknown easing '{easing_name}' (use linear, step, ease_in, ease_out or ease_in_out)"
                        )
                    })?;
                    let index = muslin_core::set_clip_easing(rig, clip, time, easing)
                        .map_err(|e| e.to_string())?;
                    format!(
                        "Set easing '{}' on segment [{index}] at t={time:.3} s in clip '{clip}'",
                        easing.as_str()
                    )
                }
                "retarget" => {
                    let clip = str_field(&input, "clip", "retarget")?;
                    let new_name = input
                        .get("newName")
                        .and_then(Value::as_str)
                        .map(str::trim)
                        .filter(|name| !name.is_empty());
                    let source = {
                        let mut copy = rig.clone();
                        copy.secondary_rig = None;
                        copy
                    };
                    let mut second = match rig.secondary_rig.take() {
                        Some(existing) if existing.joints.len() == source.joints.len() => *existing,
                        _ => {
                            let mut built = muslin_core::second_rig(&source);
                            built.clips.clear();
                            built
                        }
                    };
                    let retargeted =
                        muslin_core::retarget_clip(&source, clip, &mut second, new_name)
                            .map_err(|e| e.to_string())?;
                    let track_count = retargeted.tracks.len();
                    let name = retargeted.name.clone();
                    rig.secondary_rig = Some(Box::new(second));
                    format!(
                        "Retargeted clip '{}' onto the secondary rig as '{}' ({track_count} tracks)",
                        clip, name
                    )
                }
                "delete_clip" => {
                    let name = str_field(&input, "name", "delete_clip")?;
                    muslin_core::delete_clip(rig, name).map_err(|e| e.to_string())?;
                    format!("Deleted clip '{name}'")
                }
                "rename_clip" => {
                    let old = str_field(&input, "name", "rename_clip")?;
                    let new = str_field(&input, "newName", "rename_clip")?;
                    muslin_core::rename_clip(rig, old, new).map_err(|e| e.to_string())?;
                    format!("Renamed clip '{old}' to '{new}'")
                }
                "add_ik" => {
                    let joint = str_field(&input, "joint", "add_ik")?;
                    let target = rig_vec3(&input, "target")?;
                    let id = match input
                        .get("id")
                        .and_then(Value::as_str)
                        .map(str::trim)
                        .filter(|id| !id.is_empty())
                    {
                        Some(id) => id.to_owned(),
                        None => {
                            let mut suffix = rig.ik_handles.len() + 1;
                            let mut candidate = format!("ik_{suffix}");
                            while rig.ik_handles.iter().any(|h| h.id == candidate) {
                                suffix += 1;
                                candidate = format!("ik_{suffix}");
                            }
                            candidate
                        }
                    };
                    let chain_root = input
                        .get("chainRoot")
                        .and_then(Value::as_u64)
                        .map(|n| n as usize);
                    let iterations = input
                        .get("iterations")
                        .and_then(Value::as_u64)
                        .map(|n| n as u32);
                    let mut handle =
                        muslin_core::add_ik_handle(rig, &id, joint, target, chain_root)
                            .map_err(|e| e.to_string())?;
                    if let Some(count) = iterations {
                        handle = muslin_core::update_ik_handle(rig, &id, None, Some(count))
                            .map_err(|e| e.to_string())?;
                    }
                    format!(
                        "Added IK handle '{}' on {} chain root {} ({} iterations)",
                        handle.id, joint, handle.chain_root, handle.iterations
                    )
                }
                "update_ik" => {
                    let id = str_field(&input, "id", "update_ik")?;
                    let target = if input.get("target").is_some() && !input["target"].is_null() {
                        Some(rig_vec3(&input, "target")?)
                    } else {
                        None
                    };
                    let iterations = input
                        .get("iterations")
                        .and_then(Value::as_u64)
                        .map(|n| n as u32);
                    if target.is_none() && iterations.is_none() {
                        return Err("update_ik needs a target or iterations".to_string());
                    }
                    let handle = muslin_core::update_ik_handle(rig, id, target, iterations)
                        .map_err(|e| e.to_string())?;
                    format!(
                        "Updated IK handle '{}' target ({:.3}, {:.3}, {:.3}) m, {} iterations",
                        handle.id,
                        handle.target_position_m[0],
                        handle.target_position_m[1],
                        handle.target_position_m[2],
                        handle.iterations
                    )
                }
                "remove_ik" => {
                    let id = str_field(&input, "id", "remove_ik")?;
                    muslin_core::remove_ik_handle(rig, id).map_err(|e| e.to_string())?;
                    format!("Removed IK handle '{id}'")
                }
                "apply_ik" => {
                    let id = str_field(&input, "id", "apply_ik")?;
                    let clip = input.get("clip").and_then(Value::as_str);
                    let (name, report) = muslin_core::apply_ik_handle_report(rig, id, clip)
                        .map_err(|e| e.to_string())?;
                    ik_report = Some(report);
                    format!("Applied IK handle '{id}' into clip '{name}'")
                }
                "weights" => {
                    let joint = str_field(&input, "joint", "weights")?;
                    let index = rig
                        .joints
                        .iter()
                        .position(|j| j.name == joint)
                        .or_else(|| {
                            joint
                                .parse::<usize>()
                                .ok()
                                .filter(|i| *i < rig.joints.len())
                        })
                        .ok_or_else(|| format!("rig joint '{joint}' not found"))?;
                    let weights: Vec<f32> = rig
                        .vertex_joints
                        .iter()
                        .zip(rig.vertex_weights.iter())
                        .map(|(joints, ws)| {
                            joints
                                .iter()
                                .zip(ws.iter())
                                .filter(|(&j, _)| j as usize == index)
                                .map(|(_, &w)| w)
                                .sum::<f32>()
                        })
                        .collect();
                    skin_extra = Some(json!({
                        "skin": {
                            "joint": index,
                            "jointName": rig.joints[index].name,
                            "weights": weights,
                            "vertexCount": weights.len(),
                        }
                    }));
                    format!(
                        "Skin weights for joint '{}' ({} vertices)",
                        rig.joints[index].name,
                        rig.vertex_weights.len()
                    )
                }
                "paint_weights" => {
                    let joint = str_field(&input, "joint", "paint_weights")?;
                    let center = rig_vec3(&input, "center")?;
                    let radius = f64_of(&input, "radius", 0.12);
                    let strength = f64_of(&input, "strength", 0.6);
                    let falloff = input
                        .get("falloff")
                        .and_then(Value::as_str)
                        .unwrap_or("smooth");
                    let stroke = input.get("stroke").and_then(Value::as_u64).unwrap_or(0);
                    let need_snapshot = SKIN_UNDO.with(|cell| match &*cell.borrow() {
                        Some((id, _, _)) => *id != stroke,
                        None => true,
                    });
                    if need_snapshot {
                        let backup = (
                            stroke,
                            rig.vertex_joints.clone(),
                            rig.vertex_weights.clone(),
                        );
                        SKIN_UNDO.with(|cell| *cell.borrow_mut() = Some(backup));
                    }
                    let report = muslin_core::paint_skin_weights(
                        rig,
                        &positions_for_skin,
                        joint,
                        center,
                        radius,
                        strength,
                        falloff,
                    )
                    .map_err(|e| e.to_string())?;
                    skin_paint = Some(skin_paint_json(&report));
                    format!(
                        "Painted joint '{joint}' on {} vertex(es) ({falloff} falloff, max delta {:.4})",
                        report.affected_vertices, report.max_weight_delta
                    )
                }
                "reset_weights" => {
                    let report = muslin_core::reset_skin_weights(rig, &positions_for_skin)
                        .map_err(|e| e.to_string())?;
                    let mut value = skin_paint_json(&report);
                    value["reset"] = json!(true);
                    skin_paint = Some(value);
                    format!(
                        "Reset skin weights to the generated skin: {} vertex(es) changed, max delta {:.4}",
                        report.affected_vertices, report.max_weight_delta
                    )
                }
                "undo_weights" => {
                    let backup = SKIN_UNDO.with(|cell| cell.borrow_mut().take());
                    let Some((_, joints, weights)) = backup else {
                        return Err("no painted skin stroke to undo".to_string());
                    };
                    if joints.len() != positions_for_skin.len()
                        || weights.len() != positions_for_skin.len()
                    {
                        return Err(
                            "saved skin stroke does not match the current cloth vertices"
                                .to_string(),
                        );
                    }
                    let count = weights.len();
                    rig.vertex_joints = joints;
                    rig.vertex_weights = weights;
                    let mut value = json!({
                        "restored": true,
                        "vertexCount": count,
                        "affectedVertices": count,
                        "maxWeightDelta": 0.0_f32,
                        "weightSumMin": 1.0_f32,
                        "weightSumMax": 1.0_f32,
                    });
                    let (min, max) = {
                        let mut min = f32::INFINITY;
                        let mut max = f32::NEG_INFINITY;
                        for w in &rig.vertex_weights {
                            let s: f32 = w.iter().sum();
                            min = min.min(s);
                            max = max.max(s);
                        }
                        (min, max)
                    };
                    value["weightSumMin"] = json!(min);
                    value["weightSumMax"] = json!(max);
                    skin_paint = Some(value);
                    format!("Undid the last skin paint stroke on {count} vertex(es)")
                }
                "skin_preview" => {
                    let joint = str_field(&input, "joint", "skin_preview")?;
                    let axis = match input.get("axis") {
                        Some(Value::String(name)) => match name.as_str() {
                            "x" | "X" => [1.0, 0.0, 0.0],
                            "y" | "Y" => [0.0, 1.0, 0.0],
                            "z" | "Z" => [0.0, 0.0, 1.0],
                            other => {
                                return Err(format!(
                                    "skin preview axis must be x, y, z or [x, y, z], got '{other}'"
                                ))
                            }
                        },
                        Some(Value::Array(arr)) if arr.len() == 3 => [
                            arr[0].as_f64().unwrap_or(f64::NAN),
                            arr[1].as_f64().unwrap_or(f64::NAN),
                            arr[2].as_f64().unwrap_or(f64::NAN),
                        ],
                        _ => [0.0, 0.0, 1.0],
                    };
                    let angle_deg = f64_of(&input, "angleDeg", 45.0);
                    let posed = muslin_core::skin_pose_positions(
                        rig,
                        &positions_for_skin,
                        joint,
                        axis,
                        angle_deg,
                    )
                    .map_err(|e| e.to_string())?;
                    let (moved, max) = muslin_core::skin_displacement(&positions_for_skin, &posed);
                    let mut flat: Vec<f32> = Vec::with_capacity(posed.len() * 3);
                    for p in &posed {
                        flat.extend_from_slice(&[p.x as f32, p.y as f32, p.z as f32]);
                    }
                    skin_preview = Some(json!({
                        "jointName": joint,
                        "angleDeg": angle_deg,
                        "axis": axis,
                        "movedVertices": moved,
                        "maxDisplacementM": max,
                        "positions": flat,
                    }));
                    format!(
                        "Skin pose preview: joint '{joint}' rotated {angle_deg:.1} deg, {moved} vertices moved, max displacement {:.2} mm",
                        max * 1000.0
                    )
                }
                other => return Err(format!("unknown rig action '{other}'")),
            }
        };
        result.validate().map_err(|e| e.to_string())?;
        let rig_json = result.rig.as_ref().map(rig_json_full);
        let mut response = json!({ "ok": true, "message": message, "rig": rig_json });
        if let Some(report) = ik_report {
            response["ikReport"] = json!({
                "handleId": report.handle_id,
                "joint": report.joint,
                "chainRoot": report.chain_root,
                "chainJoints": report.chain_joints,
                "beforeErrorM": report.before_error_m,
                "afterErrorM": report.after_error_m,
                "iterations": report.iterations,
            });
        }
        if let Some(extra) = skin_extra {
            if let Some(map) = extra.as_object() {
                for (key, value) in map {
                    response[key] = value.clone();
                }
            }
        }
        if let Some(value) = skin_paint {
            response["skinPaint"] = value;
        }
        if let Some(value) = skin_preview {
            response["skinPreview"] = value;
        }
        Ok(response)
    });
    finish_json(r)
}

/// Export the current rig and cloth through the core glTF/GLB exporter (with the rig skin,
/// bind pose and every authored clip as glTF animations), or as rig JSON. Input is a format
/// string: `glb`, `gltf` or `rig_json`. Output bytes are the file contents.
#[no_mangle]
pub extern "C" fn tm_rig_export() -> u32 {
    let r =
        with_state(|s| {
            let raw = String::from_utf8_lossy(&s.input)
                .trim()
                .to_ascii_lowercase();
            let format = if raw.is_empty() {
                "glb".to_owned()
            } else {
                raw
            };
            let result = s
                .result
                .as_ref()
                .ok_or_else(|| "no simulation result yet: run a simulation first".to_string())?;
            let rig = result.rig.as_ref().ok_or_else(|| {
                "no rig yet: run a simulation with Rig animation enabled".to_string()
            })?;
            if format == "rig_json" {
                let text = serde_json::to_string_pretty(rig).map_err(|e| e.to_string())?;
                return Ok(text.into_bytes());
            }
            let options = GltfOptions {
                include_uvs: true,
                include_animation: true,
                include_colors: true,
                include_materials: true,
                uv_method: UvMethod::SeamAware,
                process: Default::default(),
                uv_edit: s.pattern.as_ref().and_then(|p| p.uv_edit.clone()),
                mesh_state: MeshState::Draped,
            };
            match format.as_str() {
                "glb" => export_glb_bytes(result, &options)
                    .map_err(|e| format!("GLB export failed: {e}")),
                "gltf" => export_gltf_string(result, &options)
                    .map(|text| text.into_bytes())
                    .map_err(|e| format!("glTF export failed: {e}")),
                other => Err(format!(
                    "unknown rig export format '{other}' (use glb, gltf or rig_json)"
                )),
            }
        });
    match r {
        Some(bytes) => with_state(|s| {
            s.output = bytes;
            s.message = "Exported rig".to_owned();
            Ok(())
        })
        .map(|()| 0)
        .unwrap_or(1),
        None => 1,
    }
}

/// Export the current simulation result: input is a format name, optionally
/// followed by `:flat` or `:draped` for OBJ, glTF and GLB (`obj`, `gltf`,
/// `glb`, `fbx`, `obj-textured`, `gltf-textured`, `glb-textured`, `svg`;
/// default state is the draped cloth). `flat` writes the pattern
/// rest positions in the pattern plane (Z = 0); `draped` writes the simulated
/// cloth particle positions. Both include the seam-allowance offset outline and
/// never contain the avatar, floor, sewing thread or simulation frames.
///
/// Input may also be a JSON object (`{"format":"obj","meshState":"draped",
/// "process":{"decimateTriangles":200,"remesh":"uniform","targetEdgeMm":20},
/// "texture":{"pattern":"stripes","size":512}}`). Then the output is JSON with
/// `files` (name, mime, bytes, base64), the core `report` (mesh-process counts and UV
/// distortion) and a message. A saved manual UV edit is carried through decimation/remesh.
/// Export the current edited pattern as an SVG 1.1 document with real `<text>`
/// annotations through the shared core `export_pattern_svg`.
#[no_mangle]
pub extern "C" fn tm_pattern_svg() -> u32 {
    let r = with_state(|s| {
        let pattern = s.pattern.clone().ok_or_else(|| {
            "no pattern loaded yet: choose a template or open a file first".to_string()
        })?;
        let svg = muslin_core::export_pattern_svg(&pattern);
        s.message = format!("Exported pattern SVG ({} bytes)", svg.len());
        s.output = svg.into_bytes();
        Ok(())
    });
    match r {
        Some(()) => 0,
        None => 1,
    }
}

#[no_mangle]
pub extern "C" fn tm_export() -> u32 {
    let r = with_state(|s| {
        if s.input.iter().find(|b| !b.is_ascii_whitespace()).copied() == Some(b'{') {
            let input = parse_input(s)?;
            let response = export_request(s, &input)?;
            s.message = response["message"].as_str().unwrap_or("export").to_owned();
            s.output = response.to_string().into_bytes();
            return Ok(());
        }
        let raw = String::from_utf8_lossy(&s.input)
            .trim()
            .to_ascii_lowercase();
        let (format, mesh_state) = match raw.split_once(':') {
            Some((fmt, state)) => (
                fmt.to_owned(),
                match state {
                    "flat" => MeshState::Flat,
                    "draped" => MeshState::Draped,
                    other => {
                        return Err(format!("unknown mesh state '{other}' (use draped or flat)"))
                    }
                },
            ),
            None => (raw, MeshState::Draped),
        };
        let result = s
            .result
            .as_ref()
            .ok_or_else(|| "no simulation result yet: run the simulation first".to_string())?;
        // A saved manual UV edit on the pattern is carried into OBJ, glTF and GLB.
        let manual = s.pattern.as_ref().and_then(|p| p.uv_edit.clone());
        let options = GltfOptions {
            include_uvs: true,
            include_animation: false,
            include_colors: true,
            include_materials: true,
            uv_method: UvMethod::SeamAware,
            process: Default::default(),
            uv_edit: manual.clone(),
            mesh_state,
        };
        let (bytes, label): (Vec<u8>, &str) = match format.as_str() {
            "obj" => (
                export_obj_with_options(
                    result,
                    &ObjOptions {
                        uv_method: UvMethod::SeamAware,
                        process: Default::default(),
                        uv_edit: manual,
                        mesh_state,
                    },
                )
                .map_err(|e| format!("OBJ export failed: {e}"))?
                .into_bytes(),
                "OBJ",
            ),
            "gltf" => (
                export_gltf_string(result, &options)
                    .map_err(|e| format!("glTF export failed: {e}"))?
                    .into_bytes(),
                "glTF",
            ),
            "glb" => (
                export_glb_bytes(result, &options)
                    .map_err(|e| format!("GLB export failed: {e}"))?,
                "GLB",
            ),
            "fbx-binary" => {
                let bytes = muslin_core::export_fbx_binary_with_options(
                    result,
                    &ObjOptions {
                        uv_method: UvMethod::SeamAware,
                        process: Default::default(),
                        uv_edit: manual,
                        mesh_state,
                    },
                )
                .map_err(|e| format!("binary FBX export failed: {e}"))?;
                s.message = format!("Exported binary FBX ({} bytes)", bytes.len());
                s.output = bytes;
                return Ok(());
            }
            "svg" => (
                render_preview_svg(
                    result,
                    &PreviewOptions {
                        width: 1200,
                        height: 800,
                    },
                )
                .map_err(|e| format!("SVG preview failed: {e}"))?
                .into_bytes(),
                "SVG preview",
            ),
            other => {
                return Err(format!(
                    "unknown export format '{other}' (use obj, gltf, glb or svg)"
                ))
            }
        };
        s.message = format!(
            "{label} exported ({} bytes, {} mesh){}",
            bytes.len(),
            if label == "SVG preview" {
                "preview"
            } else {
                match mesh_state {
                    MeshState::Draped => "draped",
                    MeshState::Flat => "flat pattern",
                }
            },
            if label == "SVG preview"
                || s.pattern
                    .as_ref()
                    .and_then(|p| p.uv_edit.as_ref())
                    .is_none()
            {
                ""
            } else {
                " with the manual UV edit"
            }
        );
        s.output = bytes;
        Ok(())
    });
    match r {
        Some(()) => 0,
        None => 1,
    }
}

#[no_mangle]
pub extern "C" fn tm_stats() -> u32 {
    let r = with_state(|s| Ok(s.stats()));
    finish_json(r)
}

/// Short-link base URL normalisation through `muslin_core::normalize_share_base`.
/// Input: raw base URL text. Output JSON `{ok, base}` or `{ok:false, error}`.
#[no_mangle]
pub extern "C" fn tm_share_base() -> u32 {
    let text =
        with_state(|s| Ok(String::from_utf8_lossy(&s.input).to_string())).unwrap_or_default();
    let result = match muslin_core::normalize_share_base(&text) {
        Ok(base) => json!({ "ok": true, "base": base }),
        Err(err) => json!({ "ok": false, "error": err.to_string() }),
    };
    finish_json(Some(result));
    0
}

/// Share payload validation through `muslin_core::validate_share_payload`.
/// Input: raw payload text. Output JSON `{ok, chars, cap, overCap, error?}`.
#[no_mangle]
pub extern "C" fn tm_share_payload() -> u32 {
    let text =
        with_state(|s| Ok(String::from_utf8_lossy(&s.input).to_string())).unwrap_or_default();
    let chars = text.chars().count();
    let cap = muslin_core::SHARE_PAYLOAD_MAX_CHARS;
    let over_cap = chars > cap;
    let result = match muslin_core::validate_share_payload(&text) {
        Ok(count) => json!({
            "ok": true,
            "chars": count,
            "cap": cap,
            "overCap": over_cap,
        }),
        Err(err) => json!({
            "ok": false,
            "chars": chars,
            "cap": cap,
            "overCap": over_cap,
            "error": err.to_string(),
        }),
    };
    finish_json(Some(result));
    0
}

/// Short link URL parsing through `muslin_core::parse_short_link_url`.
/// Input: URL text. Output JSON `{short:true, base, id}` or `{short:false}`.
#[no_mangle]
pub extern "C" fn tm_share_parse_short() -> u32 {
    let text =
        with_state(|s| Ok(String::from_utf8_lossy(&s.input).to_string())).unwrap_or_default();
    let result = match muslin_core::parse_short_link_url(&text) {
        Some((base, id)) => json!({ "short": true, "base": base, "id": id }),
        None => json!({ "short": false }),
    };
    finish_json(Some(result));
    0
}

/// Link history push through `muslin_core::push_share_history`.
/// Input JSON: `{"entries":[...],"entry":{...}}`. Output JSON:
/// `{ok:true, entries:[...], trimmed:bool, max:50}` or `{ok:false, error}`.
#[no_mangle]
pub extern "C" fn tm_share_history_push() -> u32 {
    let result = with_state(|s| {
        let text = String::from_utf8_lossy(&s.input).to_string();
        let input: Value =
            serde_json::from_str(&text).map_err(|e| format!("invalid history JSON: {e}"))?;
        let entries: Vec<muslin_core::ShareHistoryEntry> = match input.get("entries") {
            None | Some(Value::Null) => Vec::new(),
            Some(value) => serde_json::from_value(value.clone())
                .map_err(|e| format!("invalid history entries: {e}"))?,
        };
        let entry: muslin_core::ShareHistoryEntry = match input.get("entry") {
            Some(value) => serde_json::from_value(value.clone())
                .map_err(|e| format!("invalid history entry: {e}"))?,
            None => return Err("history push needs an entry".to_owned()),
        };
        let mut entries = entries;
        let trimmed = muslin_core::push_share_history(&mut entries, entry);
        Ok(json!({
            "ok": true,
            "entries": entries,
            "trimmed": trimmed,
            "max": muslin_core::SHARE_HISTORY_MAX,
        }))
    });
    if result.is_none() {
        let error = with_state(|s| Ok(s.message.clone()))
            .unwrap_or_else(|| "history push failed".to_owned());
        finish_json(Some(json!({ "ok": false, "error": error })));
        return 0;
    }
    finish_json(result);
    0
}

#[cfg(test)]
mod tests {
    use super::*;

    // The engine state is one global, so tests must not interleave.
    static TEST_LOCK: Mutex<()> = Mutex::new(());

    fn send(text: &str) {
        with_state(|s| {
            s.input = text.as_bytes().to_vec();
            Ok(())
        });
    }

    #[test]
    fn simulate_tshirt_runs_real_solver_and_exports() {
        let _guard = TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        send(
            r#"{"template":"drape","steps":12,"substeps":1,"iterations":4,"spacingMm":60,"fabric":"cotton_poplin","avatar":false}"#,
        );
        assert_eq!(tm_simulate(), 0);
        let out: Value =
            with_state(|s| serde_json::from_slice(&s.output).map_err(|e| e.to_string())).unwrap();
        assert_eq!(out["ok"], true);
        assert_eq!(out["steps"], 12);
        assert!(out["particles"].as_u64().unwrap() > 0);
        assert!(out["triangles"].as_u64().unwrap() > 0);
        assert_eq!(out["coreVersion"], muslin_core::VERSION);
        assert_eq!(
            out["positions"].as_array().unwrap().len() as u64,
            out["particles"].as_u64().unwrap() * 3
        );

        send("obj");
        let rc = tm_export();
        let msg = with_state(|s| Ok(s.message.clone())).unwrap();
        assert_eq!(rc, 0, "obj export failed: {msg}");
        let obj = String::from_utf8(with_state(|s| Ok(s.output.clone())).unwrap()).unwrap();
        assert!(obj.contains("v "));
        assert!(obj.contains("f "));

        send("glb");
        assert_eq!(tm_export(), 0);
        let glb = with_state(|s| Ok(s.output.clone())).unwrap();
        assert_eq!(&glb[..4], b"glTF");

        send("svg");
        assert_eq!(tm_export(), 0);
        let svg = String::from_utf8(with_state(|s| Ok(s.output.clone())).unwrap()).unwrap();
        assert!(
            svg.contains("<svg"),
            "svg prefix: {:?}",
            &svg[..svg.len().min(120)]
        );

        let rc = tm_result_json();
        let msg = with_state(|s| Ok(s.message.clone())).unwrap();
        assert_eq!(rc, 0, "tm_result_json failed: {msg}");
        let result_text = String::from_utf8(with_state(|s| Ok(s.output.clone())).unwrap()).unwrap();
        assert!(result_text.contains("\"muslin_version\""));

        assert_eq!(tm_pattern_json(), 0);
        let pattern_text =
            String::from_utf8(with_state(|s| Ok(s.output.clone())).unwrap()).unwrap();
        assert!(pattern_text.contains("\"pieces\""));

        for (id, _, _) in TEMPLATES {
            send(&format!("{{\"template\":\"{id}\"}}"));
            assert_eq!(tm_new(), 0, "template {id}");
            let p: Value =
                with_state(|s| serde_json::from_slice(&s.output).map_err(|e| e.to_string()))
                    .unwrap();
            assert!(!p["pieces"].as_array().unwrap().is_empty(), "template {id}");
        }
    }

    fn out_json() -> Value {
        with_state(|s| serde_json::from_slice::<Value>(&s.output).map_err(|e| e.to_string()))
            .unwrap()
    }

    #[test]
    fn edit_changes_the_pattern_and_the_simulation_uses_the_edit() {
        let _guard = TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        // Build the drape, then move the front panel's top-left corner.
        send(r#"{"template":"drape"}"#);
        assert_eq!(tm_new(), 0);
        send(
            r#"{"template":"drape","steps":8,"spacingMm":60,"fabric":"cotton_poplin","avatar":false}"#,
        );
        assert_eq!(tm_simulate(), 0);
        let before = out_json();
        let area_before = before["summary"]["total_area_m2"].as_f64().unwrap();

        send(r#"{"op":"set_point","piece":"front","segment":"top","field":"to","x":-240,"y":470}"#);
        assert_eq!(tm_edit(), 0);
        let edited: Value = out_json();
        let front = edited["pieces"]
            .as_array()
            .unwrap()
            .iter()
            .find(|p| p["id"] == "front")
            .unwrap();
        let top = front["outline"]["segments"]
            .as_array()
            .unwrap()
            .iter()
            .find(|s| s["id"] == "top")
            .unwrap();
        assert_eq!(
            top["to"],
            serde_json::json!([-240.0, 470.0]),
            "top was {} msg {:?}",
            top,
            with_state(|s| Ok(s.message.clone())).unwrap()
        );
        // The edit clears the stale result and can be undone and redone.
        assert_eq!(tm_stats(), 0);
        assert_eq!(out_json()["hasResult"], false);
        assert_eq!(tm_undo(), 0);
        let restored: Value = out_json();
        let top_restored = restored["pieces"]
            .as_array()
            .unwrap()
            .iter()
            .find(|p| p["id"] == "front")
            .unwrap()["outline"]["segments"]
            .as_array()
            .unwrap()
            .iter()
            .find(|s| s["id"] == "top")
            .unwrap()["to"]
            .clone();
        assert_eq!(top_restored, serde_json::json!([-300.0, 500.0]));
        assert_eq!(tm_redo(), 0);
        // A rejected edit leaves the pattern untouched and the message is set.
        send(r#"{"op":"set_point","piece":"nope","segment":"top","field":"to","x":0,"y":0}"#);
        assert_eq!(tm_edit(), 1);
        assert!(tm_stats() == 0);
        assert_eq!(
            tm_undo(),
            0,
            "only the one accepted edit is on the undo stack"
        );
        assert_eq!(tm_redo(), 0);

        // Simulating now runs on the edited pattern, not a fresh template.
        send(
            r#"{"template":"drape","steps":8,"spacingMm":60,"fabric":"cotton_poplin","avatar":false}"#,
        );
        assert_eq!(tm_simulate(), 0);
        let after = out_json();
        let area_after = after["summary"]["total_area_m2"].as_f64().unwrap();
        assert!(
            (area_after - area_before).abs() > 0.001,
            "area should change: {area_before} -> {area_after}"
        );

        // Grading: a T-shirt graded M -> L gets bigger; invalid sizes fail.
        send(r#"{"template":"tshirt"}"#);
        assert_eq!(tm_new(), 0);
        send(r#"{"op":"grade","base":"m","target":"l"}"#);
        assert_eq!(
            tm_edit(),
            0,
            "{}",
            with_state(|s| Ok(s.message.clone())).unwrap()
        );
        let graded: Value = out_json();
        send(
            r#"{"template":"tshirt","steps":4,"spacingMm":80,"fabric":"cotton_poplin","avatar":false}"#,
        );
        assert_eq!(
            tm_simulate(),
            0,
            "{}",
            with_state(|s| Ok(s.message.clone())).unwrap()
        );
        let graded_area = out_json()["summary"]["total_area_m2"].as_f64().unwrap();
        send(r#"{"template":"tshirt"}"#);
        assert_eq!(tm_new(), 0);
        send(
            r#"{"template":"tshirt","steps":4,"spacingMm":80,"fabric":"cotton_poplin","avatar":false}"#,
        );
        assert_eq!(
            tm_simulate(),
            0,
            "{}",
            with_state(|s| Ok(s.message.clone())).unwrap()
        );
        let base_area = out_json()["summary"]["total_area_m2"].as_f64().unwrap();
        assert!(
            graded_area > base_area * 1.05,
            "graded area {graded_area} should exceed base {base_area}"
        );
        assert!(!graded["pieces"].as_array().unwrap().is_empty());

        // Grading again from M to XL on the same pattern is valid and undoable.
        send(r#"{"op":"grade","base":"m","target":"xl"}"#);
        assert_eq!(
            tm_edit(),
            0,
            "{}",
            with_state(|s| Ok(s.message.clone())).unwrap()
        );
        assert_eq!(tm_undo(), 0);
    }

    #[test]
    fn seam_ease_and_gather_change_web_stitch_distribution() {
        use muslin_core::pattern::SeamEase;
        use muslin_core::Pattern;
        let _guard = TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        send(r#"{"template":"tshirt"}"#);
        assert_eq!(tm_new(), 0);
        assert_eq!(tm_pattern_json(), 0);
        let mut pattern: Pattern =
            serde_json::from_slice(&with_state(|s| Ok(s.output.clone())).unwrap()).unwrap();
        // Lengthen seam B of the first relation so the pair has a real difference.
        let relation = pattern.sewing[0].clone();
        let piece_index = pattern
            .pieces
            .iter()
            .position(|p| p.id == relation.b.piece)
            .unwrap();
        let segment_id = pattern.pieces[piece_index]
            .seam_lines
            .iter()
            .find(|seam| seam.id == relation.b.seam)
            .and_then(|seam| seam.segment_ids.first().cloned())
            .unwrap();
        let segment_index = pattern.pieces[piece_index]
            .outline
            .segment_index(&segment_id)
            .unwrap();
        let end = pattern.pieces[piece_index].outline.segments[segment_index]
            .geometry
            .to();
        muslin_core::edit::set_outline_point(
            &mut pattern,
            &relation.b.piece,
            Some(&segment_id),
            muslin_core::edit::PointField::To,
            muslin_core::math::Vec2::new(end.x + 60.0, end.y + 60.0),
        )
        .unwrap();

        let run = |ease: SeamEase| -> Value {
            let mut candidate = pattern.clone();
            candidate.sewing[0].ease = Some(ease);
            send(&serde_json::to_string(&candidate).unwrap());
            assert_eq!(
                tm_load_pattern(),
                0,
                "{}",
                with_state(|s| Ok(s.message.clone())).unwrap()
            );
            send(
                r#"{"template":"tshirt","steps":4,"substeps":1,"iterations":4,"spacingMm":20,"fabric":"cotton_poplin","avatar":false}"#,
            );
            assert_eq!(
                tm_simulate(),
                0,
                "{}",
                with_state(|s| Ok(s.message.clone())).unwrap()
            );
            out_json()
        };
        let eased = run(SeamEase::AEase);
        let gathered = run(SeamEase::AGather);
        let e = &eased["sewing"][0];
        let g = &gathered["sewing"][0];
        assert_eq!(e["ease"], "a_ease");
        assert_eq!(g["ease"], "a_gather");
        assert!(
            e["stitch_constraints"].as_u64().unwrap() > 0,
            "ease stitches"
        );
        assert!(
            g["spacing_a_max_mm"].as_f64().unwrap() - g["spacing_a_min_mm"].as_f64().unwrap()
                > e["spacing_a_max_mm"].as_f64().unwrap() - e["spacing_a_min_mm"].as_f64().unwrap(),
            "web gather must bunch the absorbing seam more than ease: ease {:?}, gather {:?}",
            e,
            g
        );
        assert_ne!(eased["positions"], gathered["positions"]);
    }

    #[test]
    fn collision_overlay_and_fabric_preview_and_avatar_import_work() {
        let _guard = TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        send(
            r#"{"template":"drape","steps":4,"substeps":1,"iterations":4,"spacingMm":80,"fabric":"cotton_poplin","avatar":false}"#,
        );
        assert_eq!(tm_simulate(), 0);
        send(r#"{"frame":0}"#);
        assert_eq!(tm_collision_overlay(), 0);
        let out = out_json();
        assert!(out["overlay"]["contact_pairs"].is_u64());
        assert_eq!(out["frameCount"], 1);

        send("");
        assert_eq!(tm_fabrics(), 0);
        let fabrics = out_json();
        assert_eq!(fabrics.as_array().unwrap().len(), 20);
        assert_eq!(fabrics[0]["id"], "cotton_poplin");

        send(r#"{"fabric":"denim","pattern":"denim_twill","size":128}"#);
        assert_eq!(tm_fabric_preview(), 0);
        let png = with_state(|s| Ok(s.output.clone())).unwrap();
        assert_eq!(&png[..8], &[0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A]);

        send("");
        assert_eq!(tm_avatar_options(), 0);
        let options = out_json();
        assert_eq!(options["sizes"].as_array().unwrap().len(), 3);
        assert_eq!(options["poses"].as_array().unwrap().len(), 4);

        let obj = std::fs::read("../../examples/avatar-body.obj").unwrap();
        with_state(|s| {
            s.input = obj;
            Ok(())
        });
        assert_eq!(
            tm_avatar_import(),
            0,
            "{}",
            with_state(|s| Ok(s.message.clone())).unwrap()
        );
        let imported = out_json();
        assert!(imported["summary"]["vertices"].as_u64().unwrap() > 0);

        // The browser view draws the core mannequin/imported mesh, so the wasm output must
        // carry exactly the desktop vertices and triangles.
        send(
            r#"{"template":"tshirt","steps":2,"substeps":1,"iterations":2,"spacingMm":40,"avatar":true}"#,
        );
        assert_eq!(tm_simulate(), 0);
        let imported_mesh = out_json();
        assert_eq!(imported_mesh["avatarMesh"]["source"], "imported");
        assert_eq!(
            imported_mesh["avatarMesh"]["vertices"].as_u64().unwrap(),
            imported["summary"]["vertices"].as_u64().unwrap()
        );
        assert_eq!(tm_avatar_clear(), 0);

        send(
            r#"{"template":"tshirt","steps":2,"substeps":1,"iterations":2,"spacingMm":40,"avatar":true,"bodySize":"l","bodyPose":"t_pose"}"#,
        );
        assert_eq!(tm_simulate(), 0);
        let simulated = out_json();
        let mesh = &simulated["avatarMesh"];
        let expected = muslin_core::mannequin_mesh_custom(
            muslin_core::BodySize::Large,
            muslin_core::BodyPose::TPose,
            None,
            None,
        );
        assert_eq!(mesh["source"], "mannequin");
        assert_eq!(
            mesh["vertices"].as_u64().unwrap() as usize,
            expected.positions_m.len()
        );
        assert_eq!(
            mesh["triangles"].as_u64().unwrap() as usize,
            expected.triangles.len()
        );
        let first = &mesh["positions"].as_array().unwrap()[0..3];
        let expected_first = expected.positions_m[0];
        assert_eq!(first[0].as_f64().unwrap() as f32, expected_first.x as f32);
        assert_eq!(first[1].as_f64().unwrap() as f32, expected_first.y as f32);
        assert_eq!(first[2].as_f64().unwrap() as f32, expected_first.z as f32);
        let indices = mesh["indices"].as_array().unwrap();
        assert_eq!(
            indices[0].as_u64().unwrap(),
            expected.triangles[0][0] as u64
        );
        assert_eq!(
            indices[1].as_u64().unwrap(),
            expected.triangles[0][1] as u64
        );
        assert_eq!(
            indices[2].as_u64().unwrap(),
            expected.triangles[0][2] as u64
        );

        // Timeline frames: same core `simulate_with_frames`, frame step and positions, and
        // the final frame equals the result positions.
        send(
            r#"{"template":"drape","steps":20,"substeps":1,"iterations":4,"spacingMm":40,"fabric":"cotton_poplin","avatar":false,"frames":true,"frameStride":5}"#,
        );
        assert_eq!(tm_simulate(), 0);
        let timeline = out_json();
        let frames = timeline["frames"].as_array().unwrap();
        assert!(
            frames.len() >= 4,
            "expected at least 4 frames, got {}",
            frames.len()
        );
        assert_eq!(timeline["frameStride"].as_u64().unwrap(), 5);
        let particles = timeline["particles"].as_u64().unwrap() as usize;
        let mut last_step = 0;
        for frame in frames {
            let step = frame["step"].as_u64().unwrap() as usize;
            assert!(step >= last_step);
            last_step = step;
            assert_eq!(frame["positions"].as_array().unwrap().len(), particles * 3);
            assert!(frame["simulatedTimeS"].as_f64().unwrap() >= 0.0);
        }
        assert_eq!(frames.first().unwrap()["step"].as_u64().unwrap(), 0);
        assert_ne!(
            frames[0]["positions"],
            frames[frames.len() - 1]["positions"]
        );
        let final_positions = timeline["positions"].as_array().unwrap();
        let last_frame_positions = frames[frames.len() - 1]["positions"].as_array().unwrap();
        assert_eq!(final_positions.len(), last_frame_positions.len());
        for (a, b) in final_positions.iter().zip(last_frame_positions.iter()) {
            assert_eq!(a.as_f64().unwrap() as f32, b.as_f64().unwrap() as f32);
        }
        // Without the option no frames are captured, so old outputs stay small.
        send(
            r#"{"template":"drape","steps":4,"substeps":1,"iterations":2,"spacingMm":40,"fabric":"cotton_poplin","avatar":false}"#,
        );
        assert_eq!(tm_simulate(), 0);
        assert_eq!(out_json()["frames"].as_array().unwrap().len(), 0);
        assert_eq!(out_json()["frameStride"].as_u64().unwrap(), 0);
    }

    #[test]
    fn avatar_wrap_matches_core_map_and_reports_core_errors() {
        let _guard = TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        send(r#"{"template":"tshirt"}"#);
        assert_eq!(tm_new(), 0);
        send(r#"{"bodySize":"l","bodyPose":"t_pose"}"#);
        assert_eq!(tm_avatar_wrap(), 0);
        let mapped = out_json();
        let config = muslin_core::SimConfig {
            body_size: muslin_core::BodySize::Large,
            body_pose: muslin_core::BodyPose::TPose,
            ..muslin_core::SimConfig::default()
        };
        let current: muslin_core::Pattern = {
            send("");
            assert_eq!(tm_pattern_json(), 0);
            serde_json::from_slice(&with_state(|s| Ok(s.output.clone())).unwrap()).unwrap()
        };
        let expected = muslin_core::avatar_wrap_map(&current, &config).unwrap();
        assert_eq!(
            mapped["particles"].as_u64().unwrap() as usize,
            expected.positions_m.len()
        );
        assert_eq!(
            mapped["positions"].as_array().unwrap()[0].as_f64().unwrap() as f32,
            expected.positions_m[0].x as f32
        );
        assert_eq!(
            mapped["layerSpacingM"].as_f64().unwrap(),
            expected.layer_spacing_m
        );
        assert_eq!(mapped["avatarMesh"]["source"], "mannequin");
        assert_eq!(
            mapped["avatarMesh"]["vertices"].as_u64().unwrap() as usize,
            muslin_core::mannequin_mesh_custom(
                muslin_core::BodySize::Large,
                muslin_core::BodyPose::TPose,
                None,
                None
            )
            .positions_m
            .len()
        );

        // A sleeve-only pattern has no body piece: the exact core error comes back.
        let mut sleeves_only = current.clone();
        sleeves_only.pieces.retain(|p| p.id.starts_with("sleeve"));
        sleeves_only.sewing.clear();
        sleeves_only.pins.clear();
        sleeves_only.tacks.clear();
        sleeves_only.trims.clear();
        sleeves_only.buttonholes.clear();
        send(&serde_json::to_string(&sleeves_only).unwrap());
        assert_eq!(tm_load_pattern(), 0);
        send(r#"{"bodySize":"m","bodyPose":"a_pose"}"#);
        assert_eq!(tm_avatar_wrap(), 1);
        let message = with_state(|s| Ok(s.message.clone())).unwrap();
        assert!(
            message.contains("avatar layout needs at least one body piece"),
            "{message}"
        );
        send(r#"{"template":"tshirt"}"#);
        assert_eq!(tm_new(), 0);
    }

    #[test]
    fn avatar_wrap_accepts_link_carried_imported_avatar() {
        let _guard = TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        send(r#"{"template":"tshirt"}"#);
        assert_eq!(tm_new(), 0);
        let text = std::fs::read_to_string("../../examples/avatar-body.obj").unwrap();
        let imported = muslin_core::import_avatar_obj_str(&text, "avatar-body", 1.78).unwrap();
        let input = json!({
            "bodySize": "l",
            "bodyPose": "t_pose",
            "importedAvatar": imported,
        });
        send(&input.to_string());
        assert_eq!(tm_avatar_wrap(), 0);
        let mapped = out_json();
        assert_eq!(mapped["avatarMesh"]["source"], "imported");
        assert_eq!(mapped["avatarMesh"]["vertices"].as_u64().unwrap(), 242);
        assert_eq!(mapped["avatarMesh"]["triangles"].as_u64().unwrap(), 480);
        assert_eq!(
            mapped["particles"].as_u64().unwrap() as usize,
            muslin_core::avatar_wrap_map(
                &{
                    send("");
                    assert_eq!(tm_pattern_json(), 0);
                    serde_json::from_slice(&with_state(|s| Ok(s.output.clone())).unwrap()).unwrap()
                },
                &muslin_core::SimConfig {
                    body_size: muslin_core::BodySize::Large,
                    body_pose: muslin_core::BodyPose::TPose,
                    ..muslin_core::SimConfig::default()
                },
            )
            .unwrap()
            .positions_m
            .len()
        );
    }

    #[test]
    fn desktop_ik_target_drag_and_wasm_browser_path_solve_to_the_same_numbers() {
        let _guard = TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        // Default T-shirt pattern with avatar and rig animation, 20 steps: the check-web.mjs
        // v2.9.0 item 1 fixture.
        send(r#"{"template":"tshirt"}"#);
        assert_eq!(tm_new(), 0);
        send(
            r#"{"template":"tshirt","steps":20,"avatar":true,"rigAnimation":true,"resetPattern":true}"#,
        );
        assert_eq!(tm_simulate(), 0);
        let rig = with_state(|s| Ok(s.result.as_ref().and_then(|result| result.rig.clone())))
            .unwrap()
            .expect("rig animation run creates a rig");
        assert_eq!(rig.joints.len(), 13);
        let forearm = rig
            .joints
            .iter()
            .position(|joint| joint.name == "left_forearm")
            .expect("left_forearm joint");
        let rest = rig.joints[forearm].rest_position_m;
        let start_target = [rest[0] + 0.05, rest[1] + 0.06, rest[2] + 0.02];

        // Desktop path: the exact core calls the 3D IK drag makes (add handle, drag 30 px
        // right and 20 px up from the start target with the default 16 iterations, live solve).
        let mut desktop_rig = rig.clone();
        muslin_core::add_ik_handle(
            &mut desktop_rig,
            "ik_arm",
            "left_forearm",
            start_target,
            None,
        )
        .unwrap();
        let (desktop_report, dragged_target) =
            muslin_core::drag_ik_target_step(&mut desktop_rig, "ik_arm", start_target, 30.0, -20.0)
                .unwrap();
        let (desktop_clip_name, desktop_apply_report) =
            muslin_core::apply_ik_handle_report(&mut desktop_rig, "ik_arm", Some("ik_arm_clip"))
                .unwrap();
        assert_eq!(desktop_apply_report, desktop_report);
        let desktop_clip = desktop_rig
            .clips
            .iter()
            .find(|clip| clip.name == desktop_clip_name)
            .expect("desktop apply writes the clip")
            .clone();

        // Browser path: the wasm entry points the page calls (add_ik, update_ik, apply_ik).
        send(
            &json!({
                "action": "add_ik",
                "id": "ik_arm",
                "joint": "left_forearm",
                "target": start_target,
            })
            .to_string(),
        );
        assert_eq!(tm_rig_apply(), 0);
        send(
            &json!({
                "action": "update_ik",
                "id": "ik_arm",
                "target": dragged_target,
                "iterations": 16,
            })
            .to_string(),
        );
        assert_eq!(tm_rig_apply(), 0);
        let updated = out_json();
        let handles = updated["rig"]["ikHandles"].as_array().unwrap();
        assert_eq!(handles.len(), 1);
        assert_eq!(handles[0]["targetPositionM"], json!(dragged_target));
        assert_eq!(handles[0]["iterations"], json!(16));
        send(&json!({"action": "apply_ik", "id": "ik_arm", "clip": "ik_arm_clip"}).to_string());
        assert_eq!(tm_rig_apply(), 0);
        let solved = out_json();
        let report = &solved["ikReport"];
        assert_eq!(report["handleId"], json!("ik_arm"));
        assert_eq!(report["joint"], json!("left_forearm"));
        assert_eq!(report["chainRoot"], json!("chest"));
        assert_eq!(report["chainJoints"], json!(3));
        assert_eq!(report["iterations"], json!(16));
        assert_eq!(
            report["beforeErrorM"].as_f64().unwrap(),
            desktop_report.before_error_m,
            "before error identical on the desktop drag path and the browser apply_ik path"
        );
        assert_eq!(
            report["afterErrorM"].as_f64().unwrap(),
            desktop_report.after_error_m,
            "after error identical on the desktop drag path and the browser apply_ik path"
        );
        assert!(desktop_report.after_error_m < 0.01, "{desktop_report:?}");

        // The solved rotations written into the clip are identical too.
        let browser_clip = solved["rig"]["clips"]
            .as_array()
            .unwrap()
            .iter()
            .find(|clip| clip["name"] == json!(desktop_clip.name))
            .expect("browser apply_ik writes the clip");
        let browser_tracks = browser_clip["tracks"].as_array().unwrap();
        assert_eq!(browser_tracks.len(), desktop_clip.tracks.len());
        for (track, browser_track) in desktop_clip.tracks.iter().zip(browser_tracks.iter()) {
            assert_eq!(browser_track["joint"], json!(track.joint));
            let rotations = browser_track["rotations"].as_array().unwrap();
            assert_eq!(rotations.len(), track.rotations.len());
            for (rotation, browser_rotation) in track.rotations.iter().zip(rotations.iter()) {
                let values = browser_rotation.as_array().unwrap();
                for (value, browser_value) in rotation.iter().zip(values.iter()) {
                    assert_eq!(
                        browser_value.as_f64().unwrap(),
                        *value,
                        "joint {} rotation differs between the desktop drag step and the browser path",
                        track.joint
                    );
                }
            }
        }
    }

    #[test]
    fn import_pattern_matches_the_core_dxf_report_on_every_fixture() {
        // The browser imports through `tm_import_pattern` -> `muslin_core::import_pattern_str`;
        // the desktop dialog and CLI call `muslin_core::import_pattern_file`. Same parser, so the
        // piece, annotation, approximation, refusal and ignored-metadata lists must be identical.
        let _guard = TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        for fixture in [
            "cad_v30_arrays.dxf",
            "cad_v30_annotations.dxf",
            "cad_attrib_array.dxf",
        ] {
            let text = std::fs::read_to_string(format!("../../examples/patterns/{fixture}"))
                .unwrap_or_else(|e| panic!("{fixture}: {e}"));
            send(&text);
            assert_eq!(tm_import_pattern(), 0, "{fixture}");
            let out = out_json();
            let report = &out["report"];
            let (core_pattern, core_report) = import_pattern_str(
                &text,
                "imported_pattern",
                PatternFormat::Dxf,
                &PatternImportOptions::default(),
            )
            .unwrap_or_else(|e| panic!("{fixture}: {e}"));
            let core_value = serde_json::to_value(&core_report).unwrap();
            for field in [
                "source_units",
                "mm_per_unit",
                "piece_count",
                "hole_count",
                "grainline_count",
                "notch_count",
                "seam_allowance_count",
                "seam_count",
                "sewing_relation_count",
                "annotation_count",
                "annotations",
                "approximations",
                "refusals",
                "ignored_metadata",
            ] {
                assert_eq!(
                    report[field], core_value[field],
                    "{fixture} report field {field} differs between browser and core"
                );
            }
            let browser_pattern: muslin_core::Pattern =
                serde_json::from_value(out["pattern"].clone()).unwrap();
            assert_eq!(
                browser_pattern.annotations, core_pattern.annotations,
                "{fixture} annotations differ between browser and core"
            );
            assert_eq!(browser_pattern.pieces.len(), core_pattern.pieces.len());
        }
    }

    #[test]
    fn fbx_binary_export_and_import_share_the_core_path() {
        let _guard = TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        send(
            r#"{"template":"tshirt","steps":4,"substeps":1,"iterations":2,"spacingMm":80,"avatar":true,"rigAnimation":true,"resetPattern":true}"#,
        );
        assert_eq!(
            tm_simulate(),
            0,
            "{}",
            with_state(|s| Ok(s.message.clone())).unwrap()
        );
        // The desktop path: the core exporter called directly on the same result.
        let core_bytes = with_state(|s| {
            let result = s.result.as_ref().ok_or("no result")?;
            muslin_core::export_fbx_binary_with_options(result, &muslin_core::ObjOptions::default())
                .map_err(|e| e.to_string())
        })
        .unwrap();
        assert!(muslin_core::fbx_binary::is_fbx_binary(&core_bytes));
        // The browser path: tm_export with the fbx-binary export request.
        send(r#"{"format":"fbx-binary","meshState":"draped","baseName":"muslin-tshirt"}"#);
        assert_eq!(
            tm_export(),
            0,
            "{}",
            with_state(|s| Ok(s.message.clone())).unwrap()
        );
        let response = out_json();
        assert_eq!(response["label"], "Binary FBX 7.4 (mesh, rig, skin, clips)");
        let file = &response["files"][0];
        assert_eq!(file["name"], "muslin-tshirt.fbx");
        assert_eq!(file["mime"], "application/octet-stream");
        let wasm_bytes = base64_decode(file["base64"].as_str().unwrap()).unwrap();
        assert_eq!(
            wasm_bytes, core_bytes,
            "browser fbx-binary export bytes must equal the core (desktop) bytes"
        );
        // Round trip through the browser import entry (base64 bytes of the committed fixture).
        let fixture = std::fs::read(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../examples/fbx/rigmesh_v31.fbx"
        ))
        .unwrap();
        send(&format!(
            "{{\"format\":\"fbx\",\"base64\":\"{}\"}}",
            base64_encode(&fixture)
        ));
        assert_eq!(
            tm_import_mesh(),
            0,
            "{}",
            with_state(|s| Ok(s.message.clone())).unwrap()
        );
        let summary = out_json();
        assert_eq!(summary["ok"], true);
        assert_eq!(summary["importedFormat"], "fbx_binary");
        assert_eq!(summary["rig"]["joints"], 14);
        assert_eq!(summary["rig"]["clips"], serde_json::json!(["walk", "turn"]));
        assert_eq!(summary["rig"]["skinnedVertices"], 7);
        assert_eq!(summary["vertices"], 7);
        // Unreadable bytes get a named refusal through the browser path too.
        send(&format!(
            "{{\"format\":\"fbx\",\"base64\":\"{}\"}}",
            base64_encode(b"Kaydara FBX Binary  \x00\x1a\x00")
        ));
        assert_ne!(tm_import_mesh(), 0);
        let msg = with_state(|s| Ok(s.message.clone())).unwrap();
        assert!(
            msg.contains("truncated"),
            "named refusal expected, got: {msg}"
        );
    }
}
