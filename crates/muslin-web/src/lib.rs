//! Muslin Web: a small C ABI around `muslin-core` for the browser build.
//!
//! The desktop editor is a wgpu application. This crate runs the repository's
//! own pattern templates (`templates::create_pattern`), particle cloth solver
//! (`sim::simulate`) and exporters (OBJ, glTF, GLB, SVG preview, simulation
//! JSON) as plain Rust compiled to `wasm32-unknown-unknown`, with no imports
//! and no wasm-bindgen. The browser build runs the real solver and reports the
//! real step count and summary the core returns.

use muslin_core::export::{export_obj_string, render_preview_svg, PreviewOptions};
use muslin_core::fabric::FabricKind;
use muslin_core::gltf::{export_glb_bytes, export_gltf_string, GltfOptions};
use muslin_core::sim::{simulate, SimConfig, SimulationResult};
use muslin_core::templates::{create_pattern, TemplateKind};
use muslin_core::uv::UvMethod;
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

struct State {
    pattern: Option<Pattern>,
    result: Option<SimulationResult>,
    input: Vec<u8>,
    output: Vec<u8>,
    message: String,
}

impl State {
    fn new() -> Self {
        State {
            pattern: None,
            result: None,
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
#[no_mangle]
pub extern "C" fn tm_simulate() -> u32 {
    let r = with_state(|s| {
        let input = parse_input(s)?;
        let kind = template_of(&input, "template")?;
        let name = input.get("name").and_then(Value::as_str);
        let pattern = create_pattern(kind, name);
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
        config
            .validate()
            .map_err(|e| format!("simulation config error: {e}"))?;
        let result = simulate(&pattern, &config).map_err(|e| format!("simulation failed: {e}"))?;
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
            "positions": positions,
            "triangleIndices": triangles,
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
            },
        });
        s.pattern = Some(pattern);
        s.result = Some(result);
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

/// Export the current simulation result: input is a plain format name:
/// `obj`, `gltf`, `glb` or `svg`.
#[no_mangle]
pub extern "C" fn tm_export() -> u32 {
    let r = with_state(|s| {
        let format = String::from_utf8_lossy(&s.input)
            .trim()
            .to_ascii_lowercase();
        let result = s
            .result
            .as_ref()
            .ok_or_else(|| "no simulation result yet: run the simulation first".to_string())?;
        let options = GltfOptions {
            include_uvs: true,
            include_animation: false,
            include_colors: true,
            include_materials: true,
            uv_method: UvMethod::SeamAware,
            process: Default::default(),
        };
        let (bytes, label): (Vec<u8>, &str) = match format.as_str() {
            "obj" => (
                export_obj_string(result)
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
        s.message = format!("{label} exported ({} bytes)", bytes.len());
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

#[cfg(test)]
mod tests {
    use super::*;

    fn send(text: &str) {
        with_state(|s| {
            s.input = text.as_bytes().to_vec();
            Ok(())
        });
    }

    #[test]
    fn simulate_tshirt_runs_real_solver_and_exports() {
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
}
