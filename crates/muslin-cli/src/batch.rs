//! Batch script runner.
//!
//! One command per line, whitespace separated, with quoted values and `#` comments.
//! Commands: `new`, `open`, `save`, `simulate`, `export`, `import`, `render`, `render3d`,
//! `status`.

use crate::ops::{self, ExportRequest, SimOutputs};
use anyhow::{anyhow, bail, Context, Result};
use muslin_core::templates::create_pattern;
use muslin_core::{
    BodyPose, BodySize, FabricKind, GltfOptions, MeshProcessOptions, ObjOptions, Pattern,
    RemeshMode, SimConfig, SimulationResult, TemplateKind, UvMethod,
};
use std::collections::BTreeMap;
use std::fmt::Display;
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::str::FromStr;

#[derive(Default)]
struct BatchState {
    pattern: Option<Pattern>,
    source: Option<PathBuf>,
    last_result: Option<SimulationResult>,
}

/// Tokenise one batch line. Returns an empty vector for blank or comment-only lines.
pub fn tokenize(line: &str) -> std::result::Result<Vec<String>, String> {
    let mut tokens = Vec::new();
    let mut current = String::new();
    let mut chars = line.chars().peekable();
    let mut quote: Option<char> = None;
    let mut in_token = false;

    while let Some(c) = chars.next() {
        if let Some(q) = quote {
            if c == q {
                quote = None;
            } else if c == '\\' && q == '"' {
                if let Some(next) = chars.next() {
                    current.push(next);
                } else {
                    return Err("backslash at end of line".to_owned());
                }
            } else {
                current.push(c);
            }
            continue;
        }
        match c {
            '#' => break,
            '"' | '\'' => {
                quote = Some(c);
                in_token = true;
            }
            '\\' => {
                if let Some(next) = chars.next() {
                    current.push(next);
                    in_token = true;
                } else {
                    return Err("backslash at end of line".to_owned());
                }
            }
            c if c.is_whitespace() => {
                if in_token {
                    tokens.push(std::mem::take(&mut current));
                    in_token = false;
                }
            }
            _ => {
                current.push(c);
                in_token = true;
            }
        }
    }
    if quote.is_some() {
        return Err("unterminated quote".to_owned());
    }
    if in_token {
        tokens.push(current);
    }
    Ok(tokens)
}

/// Run a batch script file and write progress lines to `out`.
pub fn run_script(script_path: &Path, out: &mut dyn Write) -> Result<()> {
    let text = fs::read_to_string(script_path)
        .with_context(|| format!("reading batch script {}", script_path.display()))?;
    run_script_text(&text, out).with_context(|| format!("batch script {}", script_path.display()))
}

/// Run batch script text and write progress lines to `out`.
pub fn run_script_text(text: &str, out: &mut dyn Write) -> Result<()> {
    let mut state = BatchState::default();
    for (index, raw_line) in text.lines().enumerate() {
        let line_number = index + 1;
        let tokens = tokenize(raw_line).map_err(|msg| anyhow!("line {line_number}: {msg}"))?;
        let Some((command, args)) = tokens.split_first() else {
            continue;
        };
        let lines = state
            .execute(command, args)
            .with_context(|| format!("line {line_number}: {command}"))?;
        for (line_index, line) in lines.iter().enumerate() {
            if line_index == 0 {
                writeln!(out, "[{line_number}] {line}")?;
            } else {
                writeln!(out, "        {line}")?;
            }
        }
    }
    Ok(())
}

fn split_args(args: &[String]) -> (Vec<&str>, BTreeMap<String, String>) {
    let mut positional = Vec::new();
    let mut options = BTreeMap::new();
    for arg in args {
        if let Some((key, value)) = arg.split_once('=') {
            options.insert(key.to_ascii_lowercase(), value.to_owned());
        } else {
            positional.push(arg.as_str());
        }
    }
    (positional, options)
}

fn parse_value<T: FromStr>(key: &str, value: &str) -> Result<T>
where
    T::Err: Display,
{
    value
        .parse::<T>()
        .map_err(|err| anyhow!("invalid value '{value}' for '{key}': {err}"))
}

fn parse_bool(key: &str, value: &str) -> Result<bool> {
    match value.to_ascii_lowercase().as_str() {
        "true" | "1" | "yes" => Ok(true),
        "false" | "0" | "no" => Ok(false),
        _ => bail!("invalid value '{value}' for '{key}' (expected true or false)"),
    }
}

fn ensure_allowed(options: &BTreeMap<String, String>, allowed: &[&str]) -> Result<()> {
    for key in options.keys() {
        if !allowed.contains(&key.as_str()) {
            bail!("unknown option '{key}' (allowed: {})", allowed.join(", "));
        }
    }
    Ok(())
}

fn take_path(options: &BTreeMap<String, String>, key: &str) -> Result<Option<PathBuf>> {
    match options.get(key) {
        Some(value) if value.trim().is_empty() => bail!("option '{key}' must not be empty"),
        Some(value) => Ok(Some(PathBuf::from(value))),
        None => Ok(None),
    }
}

fn parse_uv_method(options: &BTreeMap<String, String>) -> Result<UvMethod> {
    match options.get("uv_mode") {
        Some(value) => UvMethod::parse(value).map_err(|err| anyhow!(err.to_string())),
        None => Ok(UvMethod::SeamAware),
    }
}

fn parse_process_options(options: &BTreeMap<String, String>) -> Result<MeshProcessOptions> {
    let decimate_triangles = match options.get("decimate") {
        Some(value) => Some(parse_value("decimate", value)?),
        None => None,
    };
    let remesh = match options.get("remesh") {
        Some(value) => RemeshMode::parse(value).map_err(|err| anyhow!(err.to_string()))?,
        None => RemeshMode::None,
    };
    let target_edge_mm = match options.get("remesh_edge_mm") {
        Some(value) => Some(parse_value("remesh_edge_mm", value)?),
        None => None,
    };
    let process = MeshProcessOptions {
        decimate_triangles,
        remesh,
        target_edge_mm,
    };
    process.validate().map_err(|err| anyhow!(err.to_string()))?;
    Ok(process)
}

impl BatchState {
    fn execute(&mut self, command: &str, args: &[String]) -> Result<Vec<String>> {
        let (positional, options) = split_args(args);
        match command {
            "new" => self.new_pattern(&positional, &options),
            "open" => self.open_pattern(&positional, &options),
            "save" => self.save_pattern(&positional, &options),
            "simulate" => self.simulate(&positional, &options),
            "export" => self.export(&positional, &options),
            "import" | "import_mesh" => self.import_mesh(&positional, &options),
            "render" => self.render(&positional, &options),
            "render3d" => self.render3d(&positional, &options),
            "status" => self.status(&positional, &options),
            other => bail!("unknown command '{other}'"),
        }
    }

    fn new_pattern(
        &mut self,
        positional: &[&str],
        options: &BTreeMap<String, String>,
    ) -> Result<Vec<String>> {
        ensure_allowed(options, &["template", "name", "force"])?;
        if positional.len() != 1 {
            bail!("usage: new <output.muslin> [template=drape|panel|tshirt|layered] [name=\"...\"] [force=true]");
        }
        let output = PathBuf::from(positional[0]);
        let template = match options.get("template") {
            Some(value) => value
                .parse::<TemplateKind>()
                .map_err(|err| anyhow!(err.to_string()))?,
            None => TemplateKind::Drape,
        };
        let force = match options.get("force") {
            Some(value) => parse_bool("force", value)?,
            None => false,
        };
        if output.exists() && !force {
            bail!(
                "refusing to overwrite existing file {} (add force=true to overwrite)",
                output.display()
            );
        }
        let pattern = create_pattern(template, options.get("name").map(String::as_str));
        pattern
            .save(&output)
            .with_context(|| format!("writing pattern to {}", output.display()))?;
        let summary = pattern.summary()?;
        let mut lines = vec![format!(
            "Created {} from template '{}'",
            output.display(),
            template
        )];
        lines.extend(ops::pattern_lines(&summary));
        self.pattern = Some(pattern);
        self.source = Some(output);
        self.last_result = None;
        Ok(lines)
    }

    fn open_pattern(
        &mut self,
        positional: &[&str],
        options: &BTreeMap<String, String>,
    ) -> Result<Vec<String>> {
        ensure_allowed(options, &[])?;
        if positional.len() != 1 {
            bail!("usage: open <input.muslin>");
        }
        let path = PathBuf::from(positional[0]);
        let pattern =
            Pattern::load(&path).with_context(|| format!("loading pattern {}", path.display()))?;
        let summary = pattern.summary()?;
        let mut lines = vec![format!("Opened {}", path.display())];
        lines.extend(ops::pattern_lines(&summary));
        self.pattern = Some(pattern);
        self.source = Some(path);
        Ok(lines)
    }

    fn save_pattern(
        &mut self,
        positional: &[&str],
        options: &BTreeMap<String, String>,
    ) -> Result<Vec<String>> {
        ensure_allowed(options, &[])?;
        if positional.len() != 1 {
            bail!("usage: save <output.muslin>");
        }
        let path = PathBuf::from(positional[0]);
        let pattern = self
            .pattern
            .as_ref()
            .ok_or_else(|| anyhow!("no pattern is loaded; run new or open first"))?;
        pattern
            .save(&path)
            .with_context(|| format!("saving pattern to {}", path.display()))?;
        let summary = pattern.summary()?;
        self.source = Some(path.clone());
        Ok(vec![format!(
            "Saved {} ({} pieces, {} sewing relations)",
            path.display(),
            summary.piece_count,
            summary.sewing_count
        )])
    }

    fn simulate(
        &mut self,
        positional: &[&str],
        options: &BTreeMap<String, String>,
    ) -> Result<Vec<String>> {
        if !positional.is_empty() {
            bail!("simulate takes key=value options only");
        }
        ensure_allowed(
            options,
            &[
                "steps",
                "spacing",
                "substeps",
                "iterations",
                "friction",
                "bend_stiffness",
                "drop_height",
                "avatar",
                "fabric",
                "thickness",
                "shear_stiffness",
                "self_collision",
                "self_collision_margin",
                "layer_gap",
                "wind_speed",
                "wind_direction",
                "wind_gust",
                "wind_gust_hz",
                "pressure",
                "pressure_pieces",
                "body_size",
                "body_pose",
                "frames",
                "save_result",
                "summary",
                "obj",
                "obj_retopo",
                "gltf",
                "glb",
                "fbx",
                "uv_mode",
                "decimate",
                "remesh",
                "remesh_edge_mm",
                "obj_frames",
                "animation_cache",
                "preview",
                "mesh_report",
            ],
        )?;
        let pattern = self
            .pattern
            .as_ref()
            .ok_or_else(|| anyhow!("no pattern is loaded; run new or open first"))?;
        let mut config = SimConfig::default();
        if let Some(value) = options.get("steps") {
            config.steps = parse_value("steps", value)?;
        }
        if let Some(value) = options.get("spacing") {
            config.spacing_mm = parse_value("spacing", value)?;
        }
        if let Some(value) = options.get("substeps") {
            config.substeps = parse_value("substeps", value)?;
        }
        if let Some(value) = options.get("iterations") {
            config.iterations = parse_value("iterations", value)?;
        }
        if let Some(value) = options.get("friction") {
            config.friction = parse_value("friction", value)?;
        }
        if let Some(value) = options.get("bend_stiffness") {
            config.bend_stiffness = parse_value("bend_stiffness", value)?;
        }
        if let Some(value) = options.get("drop_height") {
            config.drop_height_m = parse_value("drop_height", value)?;
        }
        if let Some(value) = options.get("avatar") {
            config.avatar = parse_bool("avatar", value)?;
        }
        if let Some(value) = options.get("fabric") {
            config.apply_fabric(
                value
                    .parse::<FabricKind>()
                    .map_err(|err| anyhow!(err.to_string()))?,
            );
        }
        if let Some(value) = options.get("thickness") {
            config.thickness_mm = parse_value("thickness", value)?;
        }
        if let Some(value) = options.get("shear_stiffness") {
            config.shear_stiffness = parse_value("shear_stiffness", value)?;
        }
        if let Some(value) = options.get("self_collision") {
            config.self_collision = parse_bool("self_collision", value)?;
        }
        if let Some(value) = options.get("self_collision_margin") {
            config.self_collision_margin_mm = parse_value("self_collision_margin", value)?;
        }
        if let Some(value) = options.get("layer_gap") {
            config.layer_gap_mm = parse_value("layer_gap", value)?;
        }
        if let Some(value) = options.get("wind_speed") {
            config.wind_speed_m_s = parse_value("wind_speed", value)?;
        }
        if let Some(value) = options.get("wind_direction") {
            let parts: Vec<&str> = value.split(',').collect();
            if parts.len() != 3 {
                bail!("invalid value '{value}' for 'wind_direction' (expected x,y,z)");
            }
            config.wind_direction = muslin_core::Vec3::new(
                parse_value("wind_direction.x", parts[0])?,
                parse_value("wind_direction.y", parts[1])?,
                parse_value("wind_direction.z", parts[2])?,
            );
        }
        if let Some(value) = options.get("wind_gust") {
            config.wind_gust_m_s = parse_value("wind_gust", value)?;
        }
        if let Some(value) = options.get("wind_gust_hz") {
            config.wind_gust_hz = parse_value("wind_gust_hz", value)?;
        }
        if let Some(value) = options.get("pressure") {
            config.pressure_pa = parse_value("pressure", value)?;
        }
        if let Some(value) = options.get("pressure_pieces") {
            config.pressure_pieces = value
                .split(',')
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(str::to_owned)
                .collect();
        }
        if let Some(value) = options.get("body_size") {
            config.body_size = value
                .parse::<BodySize>()
                .map_err(|err| anyhow!(err.to_string()))?;
        }
        if let Some(value) = options.get("body_pose") {
            config.body_pose = value
                .parse::<BodyPose>()
                .map_err(|err| anyhow!(err.to_string()))?;
        }
        let frame_stride = match options.get("frames") {
            Some(value) => parse_value("frames", value)?,
            None => 0,
        };
        config.validate()?;
        let process = parse_process_options(options)?;
        let uv_method = parse_uv_method(options)?;
        let outputs = SimOutputs {
            save_result: take_path(options, "save_result")?,
            summary: take_path(options, "summary")?,
            obj: take_path(options, "obj")?,
            obj_retopo: take_path(options, "obj_retopo")?,
            gltf: take_path(options, "gltf")?,
            glb: take_path(options, "glb")?,
            fbx: take_path(options, "fbx")?,
            obj_options: ObjOptions {
                uv_method,
                process: process.clone(),
            },
            gltf_options: GltfOptions {
                include_uvs: true,
                include_animation: true,
                include_colors: true,
                include_materials: true,
                uv_method,
                process,
            },
            obj_frames: take_path(options, "obj_frames")?,
            animation_cache: take_path(options, "animation_cache")?,
            preview: take_path(options, "preview")?,
            mesh_report: take_path(options, "mesh_report")?,
            frame_stride,
        };
        let (result, report) = ops::simulate_pattern(pattern, &config, &outputs)?;
        let lines = ops::simulation_lines(&report);
        self.last_result = Some(result);
        Ok(lines)
    }

    fn export(
        &mut self,
        positional: &[&str],
        options: &BTreeMap<String, String>,
    ) -> Result<Vec<String>> {
        ensure_allowed(
            options,
            &[
                "format",
                "animation",
                "uvs",
                "colors",
                "materials",
                "uv_mode",
                "decimate",
                "remesh",
                "remesh_edge_mm",
                "mesh_report",
            ],
        )?;
        if positional.len() != 2 {
            bail!("usage: export <result.sim.json> <output> [format=obj|retopo|fbx|gltf|glb] [animation=true] [uvs=true] [colors=true] [materials=true] [uv_mode=seam-aware|shelf] [decimate=N] [remesh=none|uniform] [remesh_edge_mm=X] [mesh_report=path]");
        }
        let input = PathBuf::from(positional[0]);
        let output = PathBuf::from(positional[1]);
        let format = options
            .get("format")
            .map(String::as_str)
            .unwrap_or("obj")
            .to_ascii_lowercase();
        let animation = match options.get("animation") {
            Some(value) => parse_bool("animation", value)?,
            None => true,
        };
        let uvs = match options.get("uvs") {
            Some(value) => parse_bool("uvs", value)?,
            None => true,
        };
        let colors = match options.get("colors") {
            Some(value) => parse_bool("colors", value)?,
            None => true,
        };
        let materials = match options.get("materials") {
            Some(value) => parse_bool("materials", value)?,
            None => true,
        };
        let process = parse_process_options(options)?;
        let uv_method = parse_uv_method(options)?;
        let gltf_options = GltfOptions {
            include_uvs: uvs,
            include_animation: animation,
            include_colors: colors,
            include_materials: materials,
            uv_method,
            process: process.clone(),
        };
        let mut request = ExportRequest {
            obj: None,
            obj_retopo: None,
            gltf: None,
            glb: None,
            fbx: None,
            obj_frames_dir: None,
            frame_prefix: "cloth".to_owned(),
            animation_cache: None,
            mesh_report: take_path(options, "mesh_report")?,
            obj_options: ObjOptions { uv_method, process },
            gltf_options,
        };
        match format.as_str() {
            "obj" => request.obj = Some(output.clone()),
            "retopo" => request.obj_retopo = Some(output.clone()),
            "fbx" => request.fbx = Some(output.clone()),
            "gltf" => request.gltf = Some(output.clone()),
            "glb" => request.glb = Some(output.clone()),
            other => {
                bail!("unknown export format '{other}' (expected obj, retopo, fbx, gltf, or glb)")
            }
        }
        let outcome = ops::export_result_file_with(&input, &request)?;
        Ok(vec![format!(
            "Exported {} ({} vertices, {} triangles, {} bytes)",
            output.display(),
            outcome.vertices,
            outcome.triangles,
            outcome.bytes
        )])
    }

    fn import_mesh(
        &mut self,
        positional: &[&str],
        options: &BTreeMap<String, String>,
    ) -> Result<Vec<String>> {
        ensure_allowed(options, &["format"])?;
        if positional.len() != 2 {
            bail!("usage: import <input.obj|.fbx> <output.json|.obj|.fbx> [format=json|obj|fbx]");
        }
        let input = PathBuf::from(positional[0]);
        let output = PathBuf::from(positional[1]);
        let outcome = ops::import_mesh_user_file(
            &input,
            Some(&output),
            options.get("format").map(String::as_str),
        )?;
        let stats = &outcome.document.stats;
        Ok(vec![format!(
            "Imported {} ({} vertices, {} triangles, {} groups, {} materials) -> {} ({})",
            input.display(),
            stats.vertices,
            stats.triangles,
            stats.groups,
            stats.materials,
            output.display(),
            outcome.bytes.unwrap_or(0)
        )])
    }

    fn render3d(
        &mut self,
        positional: &[&str],
        options: &BTreeMap<String, String>,
    ) -> Result<Vec<String>> {
        ensure_allowed(
            options,
            &[
                "width",
                "height",
                "yaw",
                "pitch",
                "distance",
                "target_y",
                "fov",
                "avatar",
                "floor",
                "camera_preset",
                "ortho",
                "fit",
                "lighting",
                "background",
                "floor_style",
                "fabric",
                "overlay",
                "selected_piece",
                "turntable",
                "turntable_dir",
                "turntable_prefix",
            ],
        )?;
        if positional.len() != 2 {
            bail!("usage: render3d <result.sim.json> <output.png> [width=1400] [height=1400] [yaw=24] [pitch=7] [distance=3.55] [target_y=0.96] [fov=30] [avatar=true] [floor=true] [camera_preset=front|back|side|three-quarter] [ortho=false] [fit=false] [lighting=studio|dusk|neutral] [background=studio|neutral|clean] [floor_style=grid|plain|none] [fabric=denim] [overlay=all|none|seams,pins] [selected_piece=0] [turntable=0] [turntable_dir=DIR] [turntable_prefix=frame]");
        }
        let input = PathBuf::from(positional[0]);
        let png = PathBuf::from(positional[1]);
        let width = match options.get("width") {
            Some(value) => parse_value("width", value)?,
            None => 1400,
        };
        let height = match options.get("height") {
            Some(value) => parse_value("height", value)?,
            None => 1400,
        };
        let yaw = match options.get("yaw") {
            Some(value) => parse_value("yaw", value)?,
            None => 24.0,
        };
        let pitch = match options.get("pitch") {
            Some(value) => parse_value("pitch", value)?,
            None => 7.0,
        };
        let distance = match options.get("distance") {
            Some(value) => parse_value("distance", value)?,
            None => 3.55,
        };
        let target_y = match options.get("target_y") {
            Some(value) => parse_value("target_y", value)?,
            None => 0.96,
        };
        let fov = match options.get("fov") {
            Some(value) => parse_value("fov", value)?,
            None => 30.0,
        };
        let show_avatar = match options.get("avatar") {
            Some(value) => parse_bool("avatar", value)?,
            None => true,
        };
        let show_floor = match options.get("floor") {
            Some(value) => parse_bool("floor", value)?,
            None => true,
        };
        let mut camera = muslin_render::Camera {
            yaw_deg: yaw,
            pitch_deg: pitch,
            distance_m: distance,
            target_m: [0.0, target_y, 0.0],
            fov_deg: fov,
            orthographic: match options.get("ortho") {
                Some(value) => parse_bool("ortho", value)?,
                None => false,
            },
        };
        if let Some(value) = options.get("camera_preset") {
            let preset: muslin_render::CameraPreset =
                value.parse().map_err(|err: String| anyhow!(err))?;
            camera.apply_preset(preset);
        }
        let mut settings = muslin_render::RenderSettings {
            width,
            height,
            camera,
            show_avatar,
            show_floor,
            lighting: match options.get("lighting") {
                Some(value) => value.parse().map_err(|err: String| anyhow!(err))?,
                None => muslin_render::LightingPreset::StudioSoftbox,
            },
            background: match options.get("background") {
                Some(value) => value.parse().map_err(|err: String| anyhow!(err))?,
                None => muslin_render::BackgroundStyle::Studio,
            },
            floor_style: if !show_floor {
                muslin_render::FloorStyle::None
            } else {
                match options.get("floor_style") {
                    Some(value) => value.parse().map_err(|err: String| anyhow!(err))?,
                    None => muslin_render::FloorStyle::Grid,
                }
            },
            fabric: match options.get("fabric") {
                Some(value) => Some(value.parse::<FabricKind>().map_err(|err| anyhow!(err))?),
                None => None,
            },
            fit_to_garment: match options.get("fit") {
                Some(value) => parse_bool("fit", value)?,
                None => false,
            },
            selected_piece: match options.get("selected_piece") {
                Some(value) => Some(parse_value("selected_piece", value)?),
                None => None,
            },
            ..muslin_render::RenderSettings::default()
        };
        if let Some(list) = options.get("overlay") {
            for name in list.split(',').map(str::trim).filter(|s| !s.is_empty()) {
                match name.to_ascii_lowercase().as_str() {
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
                    other => bail!("unknown overlay '{other}'"),
                }
            }
        }
        let turntable: u32 = match options.get("turntable") {
            Some(value) => parse_value("turntable", value)?,
            None => 0,
        };
        if turntable > 0 {
            let dir = options
                .get("turntable_dir")
                .map(PathBuf::from)
                .unwrap_or_else(|| {
                    png.parent()
                        .filter(|p| !p.as_os_str().is_empty())
                        .map(|p| p.join("turntable"))
                        .unwrap_or_else(|| PathBuf::from("turntable"))
                });
            let prefix = options
                .get("turntable_prefix")
                .map(String::as_str)
                .unwrap_or("frame");
            let outcome = ops::render_3d_turntable_file(
                &input,
                Some(&png),
                &dir,
                prefix,
                turntable,
                &settings,
            )?;
            return Ok(vec![format!(
                "Rendered {} turntable frames to {} ({} bytes total, adapter: {})",
                outcome.frames,
                outcome.dir.display(),
                outcome.bytes,
                outcome.adapter
            )]);
        }
        let outcome = ops::render_3d_result_file(&input, &png, &settings)?;
        Ok(vec![format!(
            "Rendered {} ({} x {}, {} bytes, adapter: {})",
            png.display(),
            outcome.width,
            outcome.height,
            outcome.bytes,
            outcome.adapter
        )])
    }

    fn render(
        &mut self,
        positional: &[&str],
        options: &BTreeMap<String, String>,
    ) -> Result<Vec<String>> {
        ensure_allowed(options, &["width", "height"])?;
        if positional.len() != 2 {
            bail!("usage: render <result.sim.json> <output.svg> [width=1200] [height=800]");
        }
        let width = match options.get("width") {
            Some(value) => parse_value("width", value)?,
            None => 1200,
        };
        let height = match options.get("height") {
            Some(value) => parse_value("height", value)?,
            None => 800,
        };
        let input = PathBuf::from(positional[0]);
        let svg = PathBuf::from(positional[1]);
        let outcome = ops::render_result_file(&input, &svg, width, height)?;
        Ok(vec![format!(
            "Rendered {} ({} x {}, {} bytes)",
            svg.display(),
            outcome.width,
            outcome.height,
            outcome.bytes
        )])
    }

    fn status(
        &mut self,
        positional: &[&str],
        options: &BTreeMap<String, String>,
    ) -> Result<Vec<String>> {
        ensure_allowed(options, &[])?;
        if !positional.is_empty() {
            bail!("usage: status");
        }
        let pattern_line = match &self.pattern {
            Some(pattern) => {
                let summary = pattern.summary()?;
                format!(
                    "pattern '{}' with {} pieces and {} sewing relations{}",
                    summary.name,
                    summary.piece_count,
                    summary.sewing_count,
                    self.source
                        .as_ref()
                        .map(|p| format!(" from {}", p.display()))
                        .unwrap_or_default()
                )
            }
            None => "no pattern loaded".to_owned(),
        };
        let sim_line = match &self.last_result {
            Some(result) => format!(
                "last simulation in this batch: {} steps, {} particles, {} ground contacts",
                result.summary.step_count,
                result.summary.particle_count,
                result.summary.ground_contact_particle_count
            ),
            None => "no simulation in this batch".to_owned(),
        };
        Ok(vec![format!("{pattern_line}; {sim_line}")])
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tokenizer_handles_quotes_comments_and_escapes() {
        assert_eq!(
            tokenize(r#"new out.muslin template=drape name="Two panel drape" # comment"#).unwrap(),
            vec![
                "new",
                "out.muslin",
                "template=drape",
                "name=Two panel drape"
            ]
        );
        assert_eq!(
            tokenize(r#"simulate summary="a b.json" name='x y'"#).unwrap(),
            vec!["simulate", "summary=a b.json", "name=x y"]
        );
        assert_eq!(
            tokenize("   # only a comment").unwrap(),
            Vec::<String>::new()
        );
        assert_eq!(tokenize("").unwrap(), Vec::<String>::new());
        assert!(tokenize("open \"unterminated").is_err());
        assert_eq!(
            tokenize(r#"open a\ b.muslin"#).unwrap(),
            vec!["open", "a b.muslin"]
        );
    }

    #[test]
    fn unknown_command_and_unknown_option_fail() {
        let mut out = Vec::new();
        let err = run_script_text("teleport\n", &mut out).unwrap_err();
        let err = format!("{err:#}");
        assert!(err.contains("unknown command 'teleport'"), "{err}");
        let err = run_script_text("status nope=1\n", &mut out).unwrap_err();
        let err = format!("{err:#}");
        assert!(err.contains("unknown option 'nope'"), "{err}");
        let err = run_script_text("status nope\n", &mut out).unwrap_err();
        let err = format!("{err:#}");
        assert!(err.contains("usage: status"), "{err}");
        let err = run_script_text("status\nsimulate\n", &mut out).unwrap_err();
        let err = format!("{err:#}");
        assert!(err.contains("no pattern is loaded"), "{err}");
    }
}
