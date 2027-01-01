//! Batch script runner.
//!
//! One command per line, whitespace separated, with quoted values and `#` comments.
//! Commands: `new`, `open`, `save`, `simulate`, `export`, `import`, `render`, `render3d`,
//! `status`.

use crate::ops::{self, ExportRequest, SimOutputs};
use anyhow::{anyhow, bail, Context, Result};
use muslin_core::templates::create_pattern;
use muslin_core::{
    add_internal_line, add_pleat, add_point, add_seam, add_sewing, add_tack, duplicate_piece,
    grade_set, mirror_piece, remove_internal_line, remove_piece, remove_pleat, remove_point,
    remove_seam, remove_sewing, remove_tack, rename_piece, set_outline_point, set_piece_layer,
    set_segment_kind, set_sewing_stage, AvatarMeasurements, BodyPose, BodySize, FabricKind,
    GltfOptions, GradeSize, InternalLineKind, MeshProcessOptions, MeshState, ObjOptions, Pattern,
    Pleat, PointField, PoseBlend, PressureMode, RemeshMode, SeamRef, SegmentKind, SewingRelation,
    SimConfig, SimulationResult, SolverKind, Tack, TackTarget, TemplateKind, UvMethod, Vec2,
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
                match chars.peek().copied() {
                    Some(next) if next == '"' || next == '\\' => {
                        chars.next();
                        current.push(next);
                    }
                    Some(_) => current.push('\\'),
                    None => return Err("backslash at end of line".to_owned()),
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
                match chars.peek().copied() {
                    Some(next)
                        if next.is_whitespace() || matches!(next, '"' | '\'' | '#' | '\\') =>
                    {
                        chars.next();
                        current.push(next);
                    }
                    Some(_) => current.push('\\'),
                    None => return Err("backslash at end of line".to_owned()),
                }
                in_token = true;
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

fn need<'a>(options: &'a BTreeMap<String, String>, key: &str) -> Result<&'a str> {
    options
        .get(key)
        .map(String::as_str)
        .filter(|value| !value.trim().is_empty())
        .ok_or_else(|| anyhow!("missing required option '{key}'"))
}

fn parse_point(key: &str, value: &str) -> Result<Vec2> {
    let parts: Vec<&str> = value.split(',').collect();
    if parts.len() != 2 {
        bail!("invalid value '{value}' for '{key}' (expected x,y)");
    }
    Ok(Vec2::new(
        parse_value(&format!("{key}.x"), parts[0])?,
        parse_value(&format!("{key}.y"), parts[1])?,
    ))
}

fn parse_pose_blend(value: &str) -> Result<PoseBlend> {
    let parts: Vec<&str> = value.split(':').collect();
    if parts.len() != 3 {
        bail!("invalid value '{value}' for 'pose_blend' (expected FROM:TO:T)");
    }
    let blend = PoseBlend {
        from: parts[0]
            .parse::<BodyPose>()
            .map_err(|err| anyhow!(err.to_string()))?,
        to: parts[1]
            .parse::<BodyPose>()
            .map_err(|err| anyhow!(err.to_string()))?,
        t: parse_value("pose_blend.t", parts[2])?,
    };
    blend.validate()?;
    Ok(blend)
}

fn parse_piece_fabrics(value: &str) -> Result<BTreeMap<String, FabricKind>> {
    let mut map = BTreeMap::new();
    for item in value.split(',').map(str::trim).filter(|s| !s.is_empty()) {
        let (piece, fabric) = item.split_once('=').ok_or_else(|| {
            anyhow!("invalid piece_fabrics entry '{item}' (expected piece=fabric)")
        })?;
        let kind = fabric
            .trim()
            .parse::<FabricKind>()
            .map_err(|err| anyhow!(err.to_string()))?;
        map.insert(piece.trim().to_owned(), kind);
    }
    Ok(map)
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
            "validate" => self.validate(&positional, &options),
            "library" => self.library(&positional, &options),
            "add_piece" | "add-piece" => self.add_piece(&positional, &options),
            "rename_piece" | "rename-piece" => self.rename_piece(&positional, &options),
            "duplicate_piece" | "duplicate-piece" => self.duplicate_piece(&positional, &options),
            "mirror_piece" | "mirror-piece" => self.mirror_piece(&positional, &options),
            "grade_set" | "grade-set" => self.grade_set(&positional, &options),
            "remove_piece" | "remove-piece" => self.remove_piece(&positional, &options),
            "set_point" | "set-point" => self.set_point(&positional, &options),
            "add_point" | "add-point" => self.add_point(&positional, &options),
            "remove_point" | "remove-point" => self.remove_point(&positional, &options),
            "set_segment" | "set-segment" => self.set_segment(&positional, &options),
            "add_seam" | "add-seam" => self.add_seam(&positional, &options),
            "remove_seam" | "remove-seam" => self.remove_seam(&positional, &options),
            "add_internal_line" | "add-internal-line" => {
                self.add_internal_line(&positional, &options)
            }
            "remove_internal_line" | "remove-internal-line" => {
                self.remove_internal_line(&positional, &options)
            }
            "add_sewing" | "add-sewing" => self.add_sewing(&positional, &options),
            "remove_sewing" | "remove-sewing" => self.remove_sewing(&positional, &options),
            "set_sewing_stage" | "set-sewing-stage" => self.set_sewing_stage(&positional, &options),
            "set_layer" | "set-layer" => self.set_layer(&positional, &options),
            "add_tack" | "add-tack" => self.add_tack(&positional, &options),
            "remove_tack" | "remove-tack" => self.remove_tack(&positional, &options),
            "add_pleat" | "add-pleat" => self.add_pleat(&positional, &options),
            "remove_pleat" | "remove-pleat" => self.remove_pleat(&positional, &options),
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
                "avatar_obj",
                "avatar_gltf",
                "avatar_animation",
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
                "height_cm",
                "chest_cm",
                "waist_cm",
                "hip_cm",
                "pose_blend",
                "piece_fabrics",
                "pressure_mode",
                "solver",
                "sewing_ramp_steps",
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
        if let Some(value) = options
            .get("avatar_obj")
            .or_else(|| options.get("avatar_gltf"))
        {
            let path = std::path::Path::new(value);
            let avatar = muslin_core::load_avatar_file_with_clip(
                path,
                1.78,
                options.get("avatar_animation").map(String::as_str),
            )
            .map_err(|err| anyhow!("loading avatar {}: {err}", path.display()))?;
            config.imported_avatar = Some(avatar);
            config.avatar = true;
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
        if ["height_cm", "chest_cm", "waist_cm", "hip_cm"]
            .iter()
            .any(|key| options.contains_key(*key))
        {
            let base = AvatarMeasurements::for_size(config.body_size);
            let custom = AvatarMeasurements {
                height_cm: match options.get("height_cm") {
                    Some(value) => parse_value("height_cm", value)?,
                    None => base.height_cm,
                },
                chest_cm: match options.get("chest_cm") {
                    Some(value) => parse_value("chest_cm", value)?,
                    None => base.chest_cm,
                },
                waist_cm: match options.get("waist_cm") {
                    Some(value) => parse_value("waist_cm", value)?,
                    None => base.waist_cm,
                },
                hip_cm: match options.get("hip_cm") {
                    Some(value) => parse_value("hip_cm", value)?,
                    None => base.hip_cm,
                },
            };
            custom.validate()?;
            config.avatar_measurements = Some(custom);
        }
        if let Some(value) = options.get("pose_blend") {
            config.pose_blend = Some(parse_pose_blend(value)?);
        }
        if let Some(value) = options.get("piece_fabrics") {
            config.piece_fabrics = parse_piece_fabrics(value)?;
        }
        if let Some(value) = options.get("pressure_mode") {
            config.pressure_mode = match value.to_ascii_lowercase().as_str() {
                "direct" | "explicit" => PressureMode::Direct,
                "implicit" | "cfl" => PressureMode::Implicit,
                other => bail!(
                    "invalid value '{other}' for 'pressure_mode' (expected direct or implicit)"
                ),
            };
        }
        if let Some(value) = options.get("solver") {
            config.solver = match value.to_ascii_lowercase().as_str() {
                "pbd" => SolverKind::Pbd,
                "xpbd" => SolverKind::Xpbd,
                other => bail!("invalid value '{other}' for 'solver' (expected pbd or xpbd)"),
            };
        }
        if let Some(value) = options.get("sewing_ramp_steps") {
            config.sewing_ramp_steps = Some(parse_value("sewing_ramp_steps", value)?);
        }
        let frame_stride = match options.get("frames") {
            Some(value) => parse_value("frames", value)?,
            None => 0,
        };
        config.validate()?;
        let process = parse_process_options(options)?;
        let uv_method = parse_uv_method(options)?;
        let outputs = SimOutputs {
            retopo_quads: None,
            save_result: take_path(options, "save_result")?,
            summary: take_path(options, "summary")?,
            obj: take_path(options, "obj")?,
            obj_retopo: take_path(options, "obj_retopo")?,
            gltf: take_path(options, "gltf")?,
            glb: take_path(options, "glb")?,
            fbx: take_path(options, "fbx")?,
            fbx_binary: take_path(options, "fbx-binary")?,
            obj_options: ObjOptions {
                uv_method,
                process: process.clone(),
                uv_edit: None,
                mesh_state: MeshState::Draped,
            },
            gltf_options: GltfOptions {
                include_uvs: true,
                include_animation: true,
                include_colors: true,
                include_materials: true,
                uv_method,
                process,
                uv_edit: None,
                mesh_state: MeshState::Draped,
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
                "mesh_state",
            ],
        )?;
        if positional.len() != 2 {
            bail!("usage: export <result.sim.json> <output> [format=obj|retopo|fbx|gltf|glb] [animation=true] [uvs=true] [colors=true] [materials=true] [uv_mode=seam-aware|shelf] [mesh_state=draped|flat] [decimate=N] [remesh=none|uniform] [remesh_edge_mm=X] [mesh_report=path]");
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
        let mesh_state = match options.get("mesh_state") {
            Some(value) => match value.trim().to_ascii_lowercase().as_str() {
                "draped" | "3d" => MeshState::Draped,
                "flat" | "pattern" => MeshState::Flat,
                other => {
                    bail!("invalid value '{other}' for 'mesh_state' (expected draped or flat)")
                }
            },
            None => MeshState::Draped,
        };
        let gltf_options = GltfOptions {
            include_uvs: uvs,
            include_animation: animation,
            include_colors: colors,
            include_materials: materials,
            uv_method,
            process: process.clone(),
            uv_edit: None,
            mesh_state,
        };
        let mut request = ExportRequest {
            retopo_quads: None,
            obj: None,
            obj_retopo: None,
            gltf: None,
            glb: None,
            fbx: None,
            fbx_binary: None,
            obj_frames_dir: None,
            frame_prefix: "cloth".to_owned(),
            animation_cache: None,
            mesh_report: take_path(options, "mesh_report")?,
            obj_options: ObjOptions {
                uv_method,
                process,
                uv_edit: None,
                mesh_state,
            },
            gltf_options,
        };
        match format.as_str() {
            "obj" => request.obj = Some(output.clone()),
            "retopo" => request.obj_retopo = Some(output.clone()),
            "fbx" => request.fbx = Some(output.clone()),
            "fbx-binary" | "fbx_binary" => request.fbx_binary = Some(output.clone()),
            "gltf" => request.gltf = Some(output.clone()),
            "glb" => request.glb = Some(output.clone()),
            other => {
                bail!("unknown export format '{other}' (expected obj, retopo, fbx, fbx-binary, gltf, or glb)")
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
            bail!("usage: import <input.obj|.fbx> <output.json|.obj|.fbx> [format=json|obj|fbx|fbx-binary]");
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
                "no_avatar",
                "no_floor",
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
        let mut show_avatar = match options.get("avatar") {
            Some(value) => parse_bool("avatar", value)?,
            None => true,
        };
        if let Some(value) = options.get("no_avatar") {
            if parse_bool("no_avatar", value)? {
                show_avatar = false;
            }
        }
        let mut show_floor = match options.get("floor") {
            Some(value) => parse_bool("floor", value)?,
            None => true,
        };
        if let Some(value) = options.get("no_floor") {
            if parse_bool("no_floor", value)? {
                show_floor = false;
            }
        }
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

    fn edit_current<F>(&mut self, edit: F) -> Result<()>
    where
        F: FnOnce(&mut Pattern) -> muslin_core::Result<()>,
    {
        let pattern = self
            .pattern
            .as_mut()
            .ok_or_else(|| anyhow!("no pattern is loaded; run new or open first"))?;
        edit(pattern).map_err(|err| anyhow!(err.to_string()))?;
        self.last_result = None;
        Ok(())
    }

    fn validate(
        &mut self,
        positional: &[&str],
        options: &BTreeMap<String, String>,
    ) -> Result<Vec<String>> {
        ensure_allowed(options, &[])?;
        if !positional.is_empty() {
            bail!("usage: validate");
        }
        let pattern = self
            .pattern
            .as_ref()
            .ok_or_else(|| anyhow!("no pattern is loaded; run new or open first"))?;
        let issues = muslin_core::validation_issues(pattern);
        if issues.is_empty() {
            return Ok(vec!["Pattern is valid".to_owned()]);
        }
        let lines: Vec<String> = issues
            .iter()
            .map(|issue| {
                format!(
                    "piece={} segment={}: {}",
                    issue.piece_id.as_deref().unwrap_or("-"),
                    issue.segment_id.as_deref().unwrap_or("-"),
                    issue.message
                )
            })
            .collect();
        bail!("{} validation issue(s): {}", issues.len(), lines.join("; "))
    }

    fn library(
        &mut self,
        positional: &[&str],
        options: &BTreeMap<String, String>,
    ) -> Result<Vec<String>> {
        ensure_allowed(options, &["action", "name", "path", "dir", "force"])?;
        if !positional.is_empty() {
            bail!("library takes key=value options only");
        }
        let default_dir = muslin_core::default_library_dir();
        let dir = options.get("dir").map(PathBuf::from).unwrap_or(default_dir);
        let action = options
            .get("action")
            .map(String::as_str)
            .unwrap_or("list")
            .to_ascii_lowercase();
        match action.as_str() {
            "list" => {
                let entries = muslin_core::list_library(&dir)?;
                if entries.is_empty() {
                    return Ok(vec![format!("Library is empty: {}", dir.display())]);
                }
                let mut lines = vec![format!(
                    "{} pattern(s) in {}:",
                    entries.len(),
                    dir.display()
                )];
                for entry in entries {
                    lines.push(format!(
                        "{}  \"{}\"  {} pieces  {} sewing  {} bytes",
                        entry.file, entry.name, entry.piece_count, entry.sewing_count, entry.bytes
                    ));
                }
                Ok(lines)
            }
            "save" => {
                let path = options
                    .get("path")
                    .map(PathBuf::from)
                    .unwrap_or_else(|| self.source.clone().unwrap_or_default());
                let pattern = if path.as_os_str().is_empty() {
                    self.pattern
                        .clone()
                        .ok_or_else(|| anyhow!("no pattern is loaded; run new or open first"))?
                } else {
                    Pattern::load(&path)
                        .with_context(|| format!("loading pattern {}", path.display()))?
                };
                let force = match options.get("force") {
                    Some(value) => parse_bool("force", value)?,
                    None => false,
                };
                let entry = muslin_core::save_to_library(
                    &pattern,
                    &dir,
                    options.get("name").map(String::as_str),
                    force,
                )?;
                Ok(vec![format!(
                    "Saved library pattern '{}' to {} ({} bytes)",
                    entry.name, entry.path, entry.bytes
                )])
            }
            "open" => {
                let name = need(options, "name")?;
                let pattern = muslin_core::load_from_library(&dir, name)?;
                let summary = pattern.summary()?;
                let mut lines = vec![format!("Opened library pattern '{}'", pattern.name)];
                lines.extend(ops::pattern_lines(&summary));
                self.pattern = Some(pattern);
                self.source = None;
                self.last_result = None;
                Ok(lines)
            }
            "remove" => {
                let name = need(options, "name")?;
                let path = muslin_core::remove_from_library(&dir, name)?;
                Ok(vec![format!("Removed library pattern {}", path.display())])
            }
            other => {
                bail!("unknown library action '{other}' (expected list, save, open, or remove)")
            }
        }
    }

    fn add_piece(
        &mut self,
        positional: &[&str],
        options: &BTreeMap<String, String>,
    ) -> Result<Vec<String>> {
        ensure_allowed(options, &["id", "width", "height", "name", "x", "y"])?;
        if !positional.is_empty() {
            bail!("add_piece takes key=value options only");
        }
        let id = need(options, "id")?.to_owned();
        let width = parse_value("width", need(options, "width")?)?;
        let height = parse_value("height", need(options, "height")?)?;
        let name = options.get("name").map(String::as_str);
        let x = match options.get("x") {
            Some(value) => parse_value("x", value)?,
            None => 0.0,
        };
        let y = match options.get("y") {
            Some(value) => parse_value("y", value)?,
            None => 0.0,
        };
        self.edit_current(|pattern| {
            muslin_core::templates::add_rectangular_panel(pattern, &id, name, width, height, x, y)
        })?;
        Ok(vec![format!("Added piece '{id}'")])
    }

    fn rename_piece(
        &mut self,
        positional: &[&str],
        options: &BTreeMap<String, String>,
    ) -> Result<Vec<String>> {
        ensure_allowed(options, &["piece", "name"])?;
        if !positional.is_empty() {
            bail!("rename_piece takes key=value options only");
        }
        let piece = need(options, "piece")?.to_owned();
        let name = need(options, "name")?.to_owned();
        self.edit_current(|pattern| rename_piece(pattern, &piece, &name))?;
        Ok(vec![format!("Renamed piece '{piece}' to '{name}'")])
    }

    fn duplicate_piece(
        &mut self,
        positional: &[&str],
        options: &BTreeMap<String, String>,
    ) -> Result<Vec<String>> {
        ensure_allowed(options, &["piece", "id", "name"])?;
        if !positional.is_empty() {
            bail!("duplicate_piece takes key=value options only");
        }
        let piece = need(options, "piece")?.to_owned();
        let id = need(options, "id")?.to_owned();
        let name = need(options, "name")?.to_owned();
        self.edit_current(|pattern| duplicate_piece(pattern, &piece, &id, &name))?;
        Ok(vec![format!(
            "Duplicated piece '{piece}' as '{id}' named '{name}'"
        )])
    }

    fn mirror_piece(
        &mut self,
        positional: &[&str],
        options: &BTreeMap<String, String>,
    ) -> Result<Vec<String>> {
        ensure_allowed(options, &["piece"])?;
        if !positional.is_empty() {
            bail!("mirror_piece takes key=value options only");
        }
        let piece = need(options, "piece")?.to_owned();
        self.edit_current(|pattern| mirror_piece(pattern, &piece))?;
        Ok(vec![format!("Mirrored piece '{piece}'")])
    }

    fn grade_set(
        &mut self,
        positional: &[&str],
        options: &BTreeMap<String, String>,
    ) -> Result<Vec<String>> {
        ensure_allowed(options, &["base", "sizes", "spacing"])?;
        if !positional.is_empty() {
            bail!("grade_set takes key=value options only");
        }
        let base = match options.get("base") {
            Some(value) => GradeSize::from_str(value)
                .map_err(|err| anyhow!("invalid value '{value}' for 'base': {err}"))?,
            None => GradeSize::M,
        };
        let sizes: Vec<GradeSize> = match options.get("sizes") {
            Some(text) => text
                .split(',')
                .map(str::trim)
                .filter(|part| !part.is_empty())
                .map(|part| {
                    GradeSize::from_str(part)
                        .map_err(|err| anyhow!("invalid value '{part}' for 'sizes': {err}"))
                })
                .collect::<Result<Vec<_>>>()?,
            None => GradeSize::ALL.to_vec(),
        };
        if sizes.is_empty() {
            bail!("grade_set needs at least one size");
        }
        let spacing = match options.get("spacing") {
            Some(value) => parse_value("spacing", value)?,
            None => 40.0,
        };
        self.edit_current(|pattern| grade_set(pattern, base, &sizes, spacing))?;
        Ok(vec![format!(
            "Graded set from {} for {} sizes in one edit",
            base.label(),
            sizes.len()
        )])
    }

    fn remove_piece(
        &mut self,
        positional: &[&str],
        options: &BTreeMap<String, String>,
    ) -> Result<Vec<String>> {
        ensure_allowed(options, &["piece"])?;
        if !positional.is_empty() {
            bail!("remove_piece takes key=value options only");
        }
        let piece = need(options, "piece")?.to_owned();
        self.edit_current(|pattern| remove_piece(pattern, &piece))?;
        Ok(vec![format!("Removed piece '{piece}'")])
    }

    fn set_point(
        &mut self,
        positional: &[&str],
        options: &BTreeMap<String, String>,
    ) -> Result<Vec<String>> {
        ensure_allowed(options, &["piece", "segment", "field", "x", "y"])?;
        if !positional.is_empty() {
            bail!("set_point takes key=value options only");
        }
        let piece = need(options, "piece")?.to_owned();
        let segment = options.get("segment").cloned();
        let field = match need(options, "field")? {
            "start" => PointField::Start,
            "to" => PointField::To,
            "c1" => PointField::C1,
            "c2" => PointField::C2,
            other => bail!("invalid value '{other}' for 'field' (expected start, to, c1, or c2)"),
        };
        let x = parse_value("x", need(options, "x")?)?;
        let y = parse_value("y", need(options, "y")?)?;
        self.edit_current(|pattern| {
            set_outline_point(pattern, &piece, segment.as_deref(), field, Vec2::new(x, y))
        })?;
        Ok(vec![format!(
            "Moved point on piece '{piece}' to ({x}, {y})"
        )])
    }

    fn add_point(
        &mut self,
        positional: &[&str],
        options: &BTreeMap<String, String>,
    ) -> Result<Vec<String>> {
        ensure_allowed(options, &["piece", "segment", "t"])?;
        if !positional.is_empty() {
            bail!("add_point takes key=value options only");
        }
        let piece = need(options, "piece")?.to_owned();
        let segment = need(options, "segment")?.to_owned();
        let t = match options.get("t") {
            Some(value) => parse_value("t", value)?,
            None => 0.5,
        };
        let mut new_id = String::new();
        self.edit_current(|pattern| {
            new_id = add_point(pattern, &piece, &segment, t)?;
            Ok(())
        })?;
        Ok(vec![format!(
            "Added point on piece '{piece}' segment '{segment}' as '{new_id}'"
        )])
    }

    fn remove_point(
        &mut self,
        positional: &[&str],
        options: &BTreeMap<String, String>,
    ) -> Result<Vec<String>> {
        ensure_allowed(options, &["piece", "segment"])?;
        if !positional.is_empty() {
            bail!("remove_point takes key=value options only");
        }
        let piece = need(options, "piece")?.to_owned();
        let segment = need(options, "segment")?.to_owned();
        self.edit_current(|pattern| remove_point(pattern, &piece, &segment))?;
        Ok(vec![format!(
            "Removed point at end of segment '{segment}' on piece '{piece}'"
        )])
    }

    fn set_segment(
        &mut self,
        positional: &[&str],
        options: &BTreeMap<String, String>,
    ) -> Result<Vec<String>> {
        ensure_allowed(options, &["piece", "segment", "kind"])?;
        if !positional.is_empty() {
            bail!("set_segment takes key=value options only");
        }
        let piece = need(options, "piece")?.to_owned();
        let segment = need(options, "segment")?.to_owned();
        let kind = match need(options, "kind")? {
            "line" => SegmentKind::Line,
            "cubic" => SegmentKind::Cubic,
            other => bail!("invalid value '{other}' for 'kind' (expected line or cubic)"),
        };
        self.edit_current(|pattern| set_segment_kind(pattern, &piece, &segment, kind))?;
        Ok(vec![format!(
            "Set segment '{segment}' on piece '{piece}' to {kind:?}"
        )])
    }

    fn add_seam(
        &mut self,
        positional: &[&str],
        options: &BTreeMap<String, String>,
    ) -> Result<Vec<String>> {
        ensure_allowed(options, &["piece", "id", "segments", "name"])?;
        if !positional.is_empty() {
            bail!("add_seam takes key=value options only");
        }
        let piece = need(options, "piece")?.to_owned();
        let id = need(options, "id")?.to_owned();
        let segments: Vec<String> = need(options, "segments")?
            .split(',')
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_owned)
            .collect();
        let name = options.get("name").cloned().unwrap_or_else(|| id.clone());
        self.edit_current(|pattern| add_seam(pattern, &piece, &id, &name, segments))?;
        Ok(vec![format!("Added seam '{id}' on piece '{piece}'")])
    }

    fn remove_seam(
        &mut self,
        positional: &[&str],
        options: &BTreeMap<String, String>,
    ) -> Result<Vec<String>> {
        ensure_allowed(options, &["piece", "seam"])?;
        if !positional.is_empty() {
            bail!("remove_seam takes key=value options only");
        }
        let piece = need(options, "piece")?.to_owned();
        let seam = need(options, "seam")?.to_owned();
        self.edit_current(|pattern| remove_seam(pattern, &piece, &seam))?;
        Ok(vec![format!("Removed seam '{seam}' from piece '{piece}'")])
    }

    fn add_internal_line(
        &mut self,
        positional: &[&str],
        options: &BTreeMap<String, String>,
    ) -> Result<Vec<String>> {
        ensure_allowed(
            options,
            &["piece", "id", "x1", "y1", "x2", "y2", "name", "kind"],
        )?;
        if !positional.is_empty() {
            bail!("add_internal_line takes key=value options only");
        }
        let piece = need(options, "piece")?.to_owned();
        let id = need(options, "id")?.to_owned();
        let name = options.get("name").cloned().unwrap_or_else(|| id.clone());
        let kind = match options.get("kind").map(String::as_str).unwrap_or("guide") {
            "guide" => InternalLineKind::Guide,
            "dart" => InternalLineKind::Dart,
            "grainline" => InternalLineKind::Grainline,
            other => {
                bail!("invalid value '{other}' for 'kind' (expected guide, dart, or grainline)")
            }
        };
        let x1 = parse_value("x1", need(options, "x1")?)?;
        let y1 = parse_value("y1", need(options, "y1")?)?;
        let x2 = parse_value("x2", need(options, "x2")?)?;
        let y2 = parse_value("y2", need(options, "y2")?)?;
        self.edit_current(|pattern| {
            add_internal_line(
                pattern,
                &piece,
                &id,
                &name,
                kind,
                Vec2::new(x1, y1),
                Vec2::new(x2, y2),
            )
        })?;
        Ok(vec![format!(
            "Added internal line '{id}' on piece '{piece}'"
        )])
    }

    fn remove_internal_line(
        &mut self,
        positional: &[&str],
        options: &BTreeMap<String, String>,
    ) -> Result<Vec<String>> {
        ensure_allowed(options, &["piece", "line"])?;
        if !positional.is_empty() {
            bail!("remove_internal_line takes key=value options only");
        }
        let piece = need(options, "piece")?.to_owned();
        let line = need(options, "line")?.to_owned();
        self.edit_current(|pattern| remove_internal_line(pattern, &piece, &line))?;
        Ok(vec![format!(
            "Removed internal line '{line}' from piece '{piece}'"
        )])
    }

    fn add_sewing(
        &mut self,
        positional: &[&str],
        options: &BTreeMap<String, String>,
    ) -> Result<Vec<String>> {
        ensure_allowed(
            options,
            &[
                "id",
                "name",
                "piece_a",
                "seam_a",
                "piece_b",
                "seam_b",
                "reverse_b",
                "stage",
                "start_step",
                "release_step",
            ],
        )?;
        if !positional.is_empty() {
            bail!("add_sewing takes key=value options only");
        }
        let id = need(options, "id")?.to_owned();
        let relation = SewingRelation {
            name: options.get("name").cloned().unwrap_or_else(|| id.clone()),
            id: id.clone(),
            a: SeamRef {
                piece: need(options, "piece_a")?.to_owned(),
                seam: need(options, "seam_a")?.to_owned(),
            },
            b: SeamRef {
                piece: need(options, "piece_b")?.to_owned(),
                seam: need(options, "seam_b")?.to_owned(),
            },
            reverse_b: match options.get("reverse_b") {
                Some(value) => parse_bool("reverse_b", value)?,
                None => false,
            },
            ease: None,
            stage: match options.get("stage") {
                Some(value) => parse_value("stage", value)?,
                None => 0,
            },
            start_step: match options.get("start_step") {
                Some(value) => Some(parse_value("start_step", value)?),
                None => None,
            },
            release_step: match options.get("release_step") {
                Some(value) => Some(parse_value("release_step", value)?),
                None => None,
            },
        };
        self.edit_current(|pattern| add_sewing(pattern, relation.clone()).map(|_| ()))?;
        Ok(vec![format!("Added sewing '{id}'")])
    }

    fn remove_sewing(
        &mut self,
        positional: &[&str],
        options: &BTreeMap<String, String>,
    ) -> Result<Vec<String>> {
        ensure_allowed(options, &["id"])?;
        if !positional.is_empty() {
            bail!("remove_sewing takes key=value options only");
        }
        let id = need(options, "id")?.to_owned();
        self.edit_current(|pattern| remove_sewing(pattern, &id))?;
        Ok(vec![format!("Removed sewing '{id}'")])
    }

    fn set_sewing_stage(
        &mut self,
        positional: &[&str],
        options: &BTreeMap<String, String>,
    ) -> Result<Vec<String>> {
        ensure_allowed(options, &["id", "stage"])?;
        if !positional.is_empty() {
            bail!("set_sewing_stage takes key=value options only");
        }
        let id = need(options, "id")?.to_owned();
        let stage: u32 = parse_value("stage", need(options, "stage")?)?;
        self.edit_current(|pattern| set_sewing_stage(pattern, &id, stage))?;
        Ok(vec![format!("Set sewing '{id}' to stage {stage}")])
    }

    fn set_layer(
        &mut self,
        positional: &[&str],
        options: &BTreeMap<String, String>,
    ) -> Result<Vec<String>> {
        ensure_allowed(options, &["piece", "layer"])?;
        if !positional.is_empty() {
            bail!("set_layer takes key=value options only");
        }
        let piece = need(options, "piece")?.to_owned();
        let layer = parse_value("layer", need(options, "layer")?)?;
        self.edit_current(|pattern| set_piece_layer(pattern, &piece, layer))?;
        Ok(vec![format!("Set piece '{piece}' to layer {layer}")])
    }

    fn add_tack(
        &mut self,
        positional: &[&str],
        options: &BTreeMap<String, String>,
    ) -> Result<Vec<String>> {
        ensure_allowed(
            options,
            &[
                "id",
                "name",
                "piece",
                "at",
                "target_piece",
                "target_point",
                "line_start",
                "line_end",
                "target_segment",
                "target_seam",
            ],
        )?;
        if !positional.is_empty() {
            bail!("add_tack takes key=value options only");
        }
        let id = need(options, "id")?.to_owned();
        let piece_a = need(options, "piece")?.to_owned();
        let at_a = parse_point("at", need(options, "at")?)?;
        let target_piece = need(options, "target_piece")?.to_owned();
        let target = if let Some(point) = options.get("target_point") {
            TackTarget::Point {
                piece: target_piece,
                at: parse_point("target_point", point)?,
            }
        } else if options.get("target_segment").is_some() || options.get("target_seam").is_some() {
            let segment = options.get("target_segment").cloned();
            let seam = options.get("target_seam").cloned();
            if segment.is_some() == seam.is_some() {
                bail!("add_tack needs exactly one of target_segment or target_seam for an edge target");
            }
            TackTarget::Edge {
                piece: target_piece,
                segment,
                seam,
            }
        } else {
            TackTarget::Line {
                piece: target_piece,
                start: parse_point("line_start", need(options, "line_start")?)?,
                end: parse_point("line_end", need(options, "line_end")?)?,
            }
        };
        let tack = Tack {
            name: options.get("name").cloned().unwrap_or_else(|| id.clone()),
            id: id.clone(),
            piece_a,
            at_a,
            target,
            release_step: None,
        };
        self.edit_current(|pattern| add_tack(pattern, tack.clone()).map(|_| ()))?;
        Ok(vec![format!("Added tack '{id}'")])
    }

    fn remove_tack(
        &mut self,
        positional: &[&str],
        options: &BTreeMap<String, String>,
    ) -> Result<Vec<String>> {
        ensure_allowed(options, &["id"])?;
        if !positional.is_empty() {
            bail!("remove_tack takes key=value options only");
        }
        let id = need(options, "id")?.to_owned();
        self.edit_current(|pattern| remove_tack(pattern, &id))?;
        Ok(vec![format!("Removed tack '{id}'")])
    }

    fn add_pleat(
        &mut self,
        positional: &[&str],
        options: &BTreeMap<String, String>,
    ) -> Result<Vec<String>> {
        ensure_allowed(
            options,
            &[
                "id",
                "name",
                "piece",
                "start",
                "end",
                "width",
                "depth",
                "kind",
                "count",
                "spacing",
                "fold_direction",
            ],
        )?;
        if !positional.is_empty() {
            bail!("add_pleat takes key=value options only");
        }
        let id = need(options, "id")?.to_owned();
        let pleat = Pleat {
            name: options.get("name").cloned().unwrap_or_else(|| id.clone()),
            id: id.clone(),
            piece: need(options, "piece")?.to_owned(),
            start: parse_point("start", need(options, "start")?)?,
            end: parse_point("end", need(options, "end")?)?,
            width_mm: parse_value("width", need(options, "width")?)?,
            depth_mm: parse_value("depth", need(options, "depth")?)?,
            kind: match options.get("kind").map(String::as_str).unwrap_or("knife") {
                "knife" => muslin_core::PleatKind::Knife,
                "box" => muslin_core::PleatKind::Box,
                other => bail!("unknown pleat kind '{other}' (expected knife or box)"),
            },
            count: match options.get("count") {
                Some(value) => parse_value("count", value)?,
                None => 1,
            },
            spacing_mm: match options.get("spacing") {
                Some(value) => parse_value("spacing", value)?,
                None => 0.0,
            },
            fold_direction: match options.get("fold_direction") {
                Some(value) => parse_value("fold_direction", value)?,
                None => 1,
            },
        };
        self.edit_current(|pattern| add_pleat(pattern, pleat.clone()).map(|_| ()))?;
        Ok(vec![format!("Added pleat '{id}'")])
    }

    fn remove_pleat(
        &mut self,
        positional: &[&str],
        options: &BTreeMap<String, String>,
    ) -> Result<Vec<String>> {
        ensure_allowed(options, &["id"])?;
        if !positional.is_empty() {
            bail!("remove_pleat takes key=value options only");
        }
        let id = need(options, "id")?.to_owned();
        self.edit_current(|pattern| remove_pleat(pattern, &id))?;
        Ok(vec![format!("Removed pleat '{id}'")])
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
        assert_eq!(
            tokenize(r"library action=save dir=C:\Users\me\patterns").unwrap(),
            vec!["library", "action=save", r"dir=C:\Users\me\patterns"]
        );
        assert_eq!(
            tokenize(r#"library action=save dir="C:\Users\me\my patterns""#).unwrap(),
            vec!["library", "action=save", r"dir=C:\Users\me\my patterns"]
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
