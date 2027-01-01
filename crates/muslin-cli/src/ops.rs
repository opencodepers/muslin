//! Shared operations used by the CLI and the batch runner.

use crate::cli::GeneratePipelineArgs;
use anyhow::{bail, Context, Result};
use muslin_core::export::{
    write_animation_cache, write_obj_frames, write_preview_svg, PreviewOptions,
};
use muslin_core::templates::create_pattern;
use muslin_core::{
    export_fbx_string, export_fbx_with_texture, export_obj_document, generate_from_prompt,
    generate_from_sketch, generate_from_spec, import_mesh_file, mesh_document_summary,
    run_pipeline, simulate, simulate_with_frames, sketch_to_draft, write_fbx_binary_with_options,
    write_fbx_with_options, write_glb, write_glb_with_texture, write_gltf, write_gltf_with_texture,
    write_mesh_document_json, write_obj, write_obj_with_options, write_obj_with_texture,
    write_retopo_obj, write_retopo_obj_with_options, write_texture_png, write_textured_retopo_obj,
    DesignDraft, DesignFlowOptions, DesignFlowResult, DesignSource, DesignUnderstanding,
    FabricPaint, FabricPattern, FitReport, GarmentSpec, GenerateOptions, GeneratedDesign,
    GltfOptions, MeshDocument, ObjOptions, Pattern, PatternSummary, RetopoOptions,
    SewingMeshReport, SewingPlan, SimConfig, SimulationResult, SimulationSummary, SketchOptions,
    SketchTrace, TemplateKind, UvMethod, VERSION,
};
use serde::Serialize;
use std::fs;
use std::path::{Path, PathBuf};
use std::time::Instant;

/// Output files requested from a simulation run.
#[derive(Clone, Debug, Default)]
pub struct SimOutputs {
    /// Path for the full [`SimulationResult`] JSON.
    pub save_result: Option<PathBuf>,
    /// Path for the metrics summary JSON.
    pub summary: Option<PathBuf>,
    /// Path for the OBJ export.
    pub obj: Option<PathBuf>,
    /// Path for the retopologised quad OBJ export.
    pub obj_retopo: Option<PathBuf>,
    /// Quad budget for retopology, when set.
    pub retopo_quads: Option<usize>,
    /// Path for the glTF 2.0 export.
    pub gltf: Option<PathBuf>,
    /// Path for the binary glTF export.
    pub glb: Option<PathBuf>,
    /// Path for the ASCII FBX export.
    pub fbx: Option<PathBuf>,
    /// Path for the binary FBX 7.4 export (mesh, rig, skin, clips).
    pub fbx_binary: Option<PathBuf>,
    /// UV and mesh-processing options for OBJ/FBX outputs.
    pub obj_options: ObjOptions,
    /// Options for glTF/GLB outputs.
    pub gltf_options: GltfOptions,
    /// Directory for per-frame OBJ files.
    pub obj_frames: Option<PathBuf>,
    /// Path for the JSON animation cache.
    pub animation_cache: Option<PathBuf>,
    /// Path for the software SVG preview.
    pub preview: Option<PathBuf>,
    /// Path for the JSON export diagnostics report.
    pub mesh_report: Option<PathBuf>,
    /// Frame capture stride; 0 disables frame capture.
    pub frame_stride: usize,
}

/// Output paths recorded in a summary report.
#[derive(Clone, Debug, Serialize)]
pub struct Outputs {
    /// Saved result JSON path.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub result: Option<String>,
    /// Summary JSON path.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub summary: Option<String>,
    /// OBJ path.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub obj: Option<String>,
    /// Retopologised quad OBJ path.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub obj_retopo: Option<String>,
    /// glTF path.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub gltf: Option<String>,
    /// GLB path.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub glb: Option<String>,
    /// FBX path.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub fbx: Option<String>,
    /// Binary FBX 7.4 output path, if written.
    pub fbx_binary: Option<String>,
    /// Per-frame OBJ directory.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub obj_frames: Option<String>,
    /// Animation cache path.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub animation_cache: Option<String>,
    /// SVG preview path.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub preview: Option<String>,
    /// Export diagnostics report path.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub mesh_report: Option<String>,
}

impl Outputs {
    fn from_requested(outputs: &SimOutputs) -> Self {
        Self {
            result: outputs
                .save_result
                .as_ref()
                .map(|p| p.display().to_string()),
            summary: outputs.summary.as_ref().map(|p| p.display().to_string()),
            obj: outputs.obj.as_ref().map(|p| p.display().to_string()),
            obj_retopo: outputs.obj_retopo.as_ref().map(|p| p.display().to_string()),
            gltf: outputs.gltf.as_ref().map(|p| p.display().to_string()),
            glb: outputs.glb.as_ref().map(|p| p.display().to_string()),
            fbx: outputs.fbx.as_ref().map(|p| p.display().to_string()),
            fbx_binary: outputs.fbx_binary.as_ref().map(|p| p.display().to_string()),
            obj_frames: outputs.obj_frames.as_ref().map(|p| p.display().to_string()),
            animation_cache: outputs
                .animation_cache
                .as_ref()
                .map(|p| p.display().to_string()),
            preview: outputs.preview.as_ref().map(|p| p.display().to_string()),
            mesh_report: outputs
                .mesh_report
                .as_ref()
                .map(|p| p.display().to_string()),
        }
    }
}

/// Wall-clock measurements for one CLI run, in milliseconds.
#[derive(Clone, Debug, Serialize)]
pub struct TimingsMs {
    /// Time spent inside the solver.
    pub simulation: f64,
    /// Time spent on the solver and file outputs except the summary file itself.
    pub total: f64,
}

/// JSON report written by `--summary`.
#[derive(Clone, Debug, Serialize)]
pub struct SummaryReport {
    /// Muslin version.
    pub muslin_version: String,
    /// Deterministic end-state simulation metrics.
    pub simulation: SimulationSummary,
    /// Per-sewing-relation mesh statistics.
    pub sewing: Vec<SewingMeshReport>,
    /// Files written by this run.
    pub outputs: Outputs,
    /// Measured wall-clock timings for this run.
    pub timings_ms: TimingsMs,
}

/// Create a pattern from a built-in template and save it.
pub fn create_template_file(
    template: TemplateKind,
    name: Option<&str>,
    output: &Path,
    force: bool,
) -> Result<PatternSummary> {
    if output.exists() && !force {
        bail!(
            "refusing to overwrite existing file {} (use --force to overwrite)",
            output.display()
        );
    }
    let pattern = create_pattern(template, name);
    pattern
        .save(output)
        .with_context(|| format!("writing pattern to {}", output.display()))?;
    pattern
        .summary()
        .with_context(|| format!("summarising pattern {}", output.display()))
}

/// Run a simulation on an in-memory pattern and write requested outputs.
///
/// The summary file is written last so it can list every other output.
pub fn simulate_pattern(
    pattern: &Pattern,
    config: &SimConfig,
    outputs: &SimOutputs,
) -> Result<(SimulationResult, SummaryReport)> {
    config.validate()?;
    outputs.obj_options.process.validate()?;
    outputs.gltf_options.process.validate()?;
    let started = Instant::now();

    let sim_started = Instant::now();
    let result = if outputs.frame_stride > 0 {
        simulate_with_frames(pattern, config, outputs.frame_stride, |_| {})?
    } else {
        simulate(pattern, config)?
    };
    let simulation_ms = elapsed_ms(sim_started.elapsed());

    if let Some(path) = &outputs.obj {
        write_obj_with_options(&result, path, &outputs.obj_options)
            .with_context(|| format!("writing OBJ to {}", path.display()))?;
    }
    if let Some(path) = &outputs.obj_retopo {
        let options = RetopoOptions {
            uv_method: outputs.obj_options.uv_method,
            target_quads: outputs.retopo_quads,
        };
        write_retopo_obj_with_options(&result, path, &options)
            .with_context(|| format!("writing retopologised OBJ to {}", path.display()))?;
    }
    if let Some(path) = &outputs.fbx {
        write_fbx_with_options(&result, path, &outputs.obj_options)
            .with_context(|| format!("writing FBX to {}", path.display()))?;
    }
    if let Some(path) = &outputs.fbx_binary {
        write_fbx_binary_with_options(&result, path, &outputs.obj_options)
            .with_context(|| format!("writing binary FBX to {}", path.display()))?;
    }
    if let Some(path) = &outputs.gltf {
        write_gltf(&result, path, &outputs.gltf_options)
            .with_context(|| format!("writing glTF to {}", path.display()))?;
    }
    if let Some(path) = &outputs.glb {
        write_glb(&result, path, &outputs.gltf_options)
            .with_context(|| format!("writing GLB to {}", path.display()))?;
    }
    if let Some(directory) = &outputs.obj_frames {
        write_obj_frames(&result, directory, "cloth")
            .with_context(|| format!("writing OBJ frames to {}", directory.display()))?;
    }
    if let Some(path) = &outputs.animation_cache {
        write_animation_cache(&result, path)
            .with_context(|| format!("writing animation cache to {}", path.display()))?;
    }
    if let Some(path) = &outputs.preview {
        write_preview_svg(&result, path, &PreviewOptions::default())
            .with_context(|| format!("writing preview to {}", path.display()))?;
    }
    if let Some(path) = &outputs.mesh_report {
        write_export_diagnostics(&result, &outputs.obj_options, path)
            .with_context(|| format!("writing mesh report to {}", path.display()))?;
    }
    if let Some(path) = &outputs.save_result {
        result
            .save(path)
            .with_context(|| format!("writing result to {}", path.display()))?;
    }

    let report = SummaryReport {
        muslin_version: VERSION.to_owned(),
        simulation: result.summary.clone(),
        sewing: result.sewing.clone(),
        outputs: Outputs::from_requested(outputs),
        timings_ms: TimingsMs {
            simulation: simulation_ms,
            total: elapsed_ms(started.elapsed()),
        },
    };
    if let Some(path) = &outputs.summary {
        write_pretty_json(path, &report)
            .with_context(|| format!("writing summary to {}", path.display()))?;
    }
    Ok((result, report))
}

/// Metrics from exporting a saved result.
#[derive(Clone, Debug)]
pub struct ExportOutcome {
    /// Number of vertices in the result.
    pub vertices: usize,
    /// Number of triangles in the result.
    pub triangles: usize,
    /// Total bytes written across all requested outputs.
    pub bytes: usize,
    /// Label and path for each written output.
    pub written: Vec<(String, String, usize)>,
}

/// Outputs requested from `muslin export`.
#[derive(Clone, Debug)]
pub struct ExportRequest {
    /// Triangle OBJ path.
    pub obj: Option<PathBuf>,
    /// Retopologised quad OBJ path.
    pub obj_retopo: Option<PathBuf>,
    /// Quad budget for retopology, when set.
    pub retopo_quads: Option<usize>,
    /// glTF path.
    pub gltf: Option<PathBuf>,
    /// GLB path.
    pub glb: Option<PathBuf>,
    /// FBX path.
    pub fbx: Option<PathBuf>,
    /// Binary FBX 7.4 path (mesh, rig, skin, clips).
    pub fbx_binary: Option<PathBuf>,
    /// Per-frame OBJ output directory.
    pub obj_frames_dir: Option<PathBuf>,
    /// Prefix for per-frame OBJ files.
    pub frame_prefix: String,
    /// Animation cache path.
    pub animation_cache: Option<PathBuf>,
    /// JSON export diagnostics report path.
    pub mesh_report: Option<PathBuf>,
    /// UV and mesh-processing options for OBJ/retopo/FBX outputs.
    pub obj_options: ObjOptions,
    /// glTF/GLB options.
    pub gltf_options: GltfOptions,
}

/// Load a saved result and write every requested export format.
pub fn export_result_file_with(input: &Path, request: &ExportRequest) -> Result<ExportOutcome> {
    let result = SimulationResult::load(input)
        .with_context(|| format!("loading simulation result {}", input.display()))?;
    let mut bytes = 0usize;
    let mut written = Vec::new();
    if let Some(path) = &request.obj {
        let count = write_obj_with_options(&result, path, &request.obj_options)
            .with_context(|| format!("writing OBJ to {}", path.display()))?;
        bytes += count;
        written.push(("OBJ".to_owned(), path.display().to_string(), count));
    }
    if let Some(path) = &request.obj_retopo {
        let options = RetopoOptions {
            uv_method: request.obj_options.uv_method,
            target_quads: request.retopo_quads,
        };
        let count = write_retopo_obj_with_options(&result, path, &options)
            .with_context(|| format!("writing retopologised OBJ to {}", path.display()))?;
        bytes += count;
        written.push((
            "retopologised OBJ".to_owned(),
            path.display().to_string(),
            count,
        ));
    }
    if let Some(path) = &request.fbx {
        let count = write_fbx_with_options(&result, path, &request.obj_options)
            .with_context(|| format!("writing FBX to {}", path.display()))?;
        bytes += count;
        written.push(("FBX".to_owned(), path.display().to_string(), count));
    }
    if let Some(path) = &request.fbx_binary {
        let count = write_fbx_binary_with_options(&result, path, &request.obj_options)
            .with_context(|| format!("writing binary FBX to {}", path.display()))?;
        bytes += count;
        written.push(("binary FBX".to_owned(), path.display().to_string(), count));
    }
    if let Some(path) = &request.gltf {
        let count = write_gltf(&result, path, &request.gltf_options)
            .with_context(|| format!("writing glTF to {}", path.display()))?;
        bytes += count;
        written.push(("glTF".to_owned(), path.display().to_string(), count));
    }
    if let Some(path) = &request.glb {
        let count = write_glb(&result, path, &request.gltf_options)
            .with_context(|| format!("writing GLB to {}", path.display()))?;
        bytes += count;
        written.push(("GLB".to_owned(), path.display().to_string(), count));
    }
    if let Some(directory) = &request.obj_frames_dir {
        let files = write_obj_frames(&result, directory, &request.frame_prefix)
            .with_context(|| format!("writing OBJ frames to {}", directory.display()))?;
        let frame_bytes: usize = files.iter().map(|(_, bytes)| *bytes).sum();
        bytes += frame_bytes;
        written.push((
            format!("OBJ frames ({})", files.len()),
            directory.display().to_string(),
            frame_bytes,
        ));
    }
    if let Some(path) = &request.animation_cache {
        let count = write_animation_cache(&result, path)
            .with_context(|| format!("writing animation cache to {}", path.display()))?;
        bytes += count;
        written.push((
            "animation cache".to_owned(),
            path.display().to_string(),
            count,
        ));
    }
    if let Some(path) = &request.mesh_report {
        let count = write_export_diagnostics(&result, &request.obj_options, path)
            .with_context(|| format!("writing mesh report to {}", path.display()))?;
        bytes += count;
        written.push(("mesh report".to_owned(), path.display().to_string(), count));
    }
    if written.is_empty() {
        bail!("export needs at least one output: --obj, --obj-retopo, --fbx, --fbx-binary, --gltf, --glb, --obj-frames-dir or --animation-cache");
    }
    Ok(ExportOutcome {
        vertices: result.positions_m.len(),
        triangles: result.triangles.len(),
        bytes,
        written,
    })
}

/// Write the JSON export diagnostics report and return bytes written.
fn write_export_diagnostics(
    result: &SimulationResult,
    options: &ObjOptions,
    path: &Path,
) -> Result<usize> {
    let diagnostics = muslin_core::export_diagnostics(result, options)?;
    let mut text =
        serde_json::to_string_pretty(&diagnostics).context("encoding export diagnostics")?;
    text.push('\n');
    if let Some(parent) = path.parent() {
        if !parent.as_os_str().is_empty() {
            fs::create_dir_all(parent)
                .with_context(|| format!("creating directory {}", parent.display()))?;
        }
    }
    fs::write(path, &text).with_context(|| format!("writing {}", path.display()))?;
    Ok(text.len())
}

/// Summary and optional rewritten output from importing a mesh file.
#[derive(Clone, Debug)]
pub struct ImportMeshOutcome {
    /// Imported mesh document.
    pub document: MeshDocument,
    /// Written output path, if any.
    pub output: Option<String>,
    /// Written output format (`json`, `obj`, or `fbx`), if any.
    pub format: Option<String>,
    /// Bytes written, if any.
    pub bytes: Option<usize>,
}

/// Import an OBJ or ASCII FBX mesh and optionally rewrite it as mesh JSON, OBJ, or FBX.
pub fn import_mesh_user_file(
    input: &Path,
    output: Option<&Path>,
    format: Option<&str>,
) -> Result<ImportMeshOutcome> {
    let document =
        import_mesh_file(input).with_context(|| format!("importing mesh {}", input.display()))?;
    let mut outcome = ImportMeshOutcome {
        document,
        output: None,
        format: None,
        bytes: None,
    };
    if let Some(out_path) = output {
        let chosen = match format {
            Some(value) => value.to_ascii_lowercase(),
            None => out_path
                .extension()
                .and_then(|ext| ext.to_str())
                .unwrap_or("json")
                .to_ascii_lowercase(),
        };
        let normalised = match chosen.as_str() {
            "json" | "mesh-json" | "mesh_json" => "json",
            "obj" => "obj",
            "fbx" | "fbx_ascii" => "fbx",
            "fbx-binary" | "fbx_binary" => "fbx-binary",
            other => bail!(
                "unknown mesh output format '{other}' (expected json, obj, fbx or fbx-binary)"
            ),
        };
        if normalised == "fbx-binary" {
            let data = muslin_core::export_fbx_binary_rig(&outcome.document, None, VERSION)
                .with_context(|| format!("writing binary FBX to {}", out_path.display()))?;
            if let Some(parent) = out_path.parent() {
                if !parent.as_os_str().is_empty() {
                    fs::create_dir_all(parent)
                        .with_context(|| format!("creating {}", parent.display()))?;
                }
            }
            fs::write(out_path, &data)
                .with_context(|| format!("writing mesh to {}", out_path.display()))?;
            outcome.output = Some(out_path.display().to_string());
            outcome.format = Some(normalised.to_owned());
            outcome.bytes = Some(data.len());
            return Ok(outcome);
        }
        let (text, bytes) = match normalised {
            "json" => {
                let bytes = write_mesh_document_json(&outcome.document, out_path)
                    .with_context(|| format!("writing mesh JSON to {}", out_path.display()))?;
                return Ok({
                    outcome.output = Some(out_path.display().to_string());
                    outcome.format = Some(normalised.to_owned());
                    outcome.bytes = Some(bytes);
                    outcome
                });
            }
            "obj" => (
                export_obj_document(&outcome.document)
                    .with_context(|| format!("writing OBJ to {}", out_path.display()))?,
                0usize,
            ),
            "fbx" => (
                export_fbx_string(&outcome.document, VERSION)
                    .with_context(|| format!("writing FBX to {}", out_path.display()))?,
                0usize,
            ),
            _ => unreachable!(),
        };
        let _ = bytes;
        if let Some(parent) = out_path.parent() {
            if !parent.as_os_str().is_empty() {
                fs::create_dir_all(parent)
                    .with_context(|| format!("creating {}", parent.display()))?;
            }
        }
        fs::write(out_path, &text)
            .with_context(|| format!("writing mesh to {}", out_path.display()))?;
        outcome.output = Some(out_path.display().to_string());
        outcome.format = Some(normalised.to_owned());
        outcome.bytes = Some(text.len());
    }
    Ok(outcome)
}

/// JSON summary of an imported mesh document.
pub fn import_mesh_summary(document: &MeshDocument) -> serde_json::Value {
    mesh_document_summary(document)
}

/// Metrics from rendering a saved result.
#[derive(Clone, Debug)]
pub struct RenderOutcome {
    /// Preview width in pixels.
    pub width: u32,
    /// Preview height in pixels.
    pub height: u32,
    /// Number of bytes written.
    pub bytes: usize,
}

/// Load a saved result and render an SVG preview.
pub fn render_result_file(
    input: &Path,
    svg: &Path,
    width: u32,
    height: u32,
) -> Result<RenderOutcome> {
    let result = SimulationResult::load(input)
        .with_context(|| format!("loading simulation result {}", input.display()))?;
    let options = PreviewOptions { width, height };
    options.validate()?;
    let bytes = write_preview_svg(&result, svg, &options)
        .with_context(|| format!("writing preview to {}", svg.display()))?;
    Ok(RenderOutcome {
        width,
        height,
        bytes,
    })
}

/// Load a pattern file, apply an edit, validate, and save it (in place unless `output` is set).
pub fn edit_pattern_file<F>(input: &Path, output: Option<&Path>, edit: F) -> Result<PatternSummary>
where
    F: FnOnce(&mut Pattern) -> muslin_core::Result<()>,
{
    let mut pattern =
        Pattern::load(input).with_context(|| format!("loading pattern {}", input.display()))?;
    edit(&mut pattern).with_context(|| format!("editing pattern {}", input.display()))?;
    let summary = pattern.summary()?;
    let destination = output.unwrap_or(input);
    pattern
        .save(destination)
        .with_context(|| format!("writing pattern to {}", destination.display()))?;
    Ok(summary)
}

/// Metrics from rendering a saved result with the wgpu 3D viewport.
#[derive(Clone, Debug)]
pub struct Render3dOutcome {
    /// Output width in pixels.
    pub width: u32,
    /// Output height in pixels.
    pub height: u32,
    /// Number of bytes written.
    pub bytes: u64,
    /// Graphics adapter used for the render.
    pub adapter: String,
}

/// Load a saved result and render the 3D viewport to a PNG headlessly.
pub fn render_3d_result_file(
    input: &Path,
    png: &Path,
    settings: &muslin_render::RenderSettings,
) -> Result<Render3dOutcome> {
    let result = SimulationResult::load(input)
        .with_context(|| format!("loading simulation result {}", input.display()))?;
    let renderer = muslin_render::ViewportRenderer::new()
        .map_err(|err| anyhow::anyhow!("creating wgpu renderer: {err}"))?;
    let adapter = renderer.adapter_description();
    let bytes = renderer
        .render_result_to_png(&result, None, settings, png)
        .map_err(|err| anyhow::anyhow!("rendering 3D viewport: {err}"))?;
    Ok(Render3dOutcome {
        width: settings.width,
        height: settings.height,
        bytes,
        adapter,
    })
}

/// Metrics from rendering a turntable sequence.
#[derive(Clone, Debug)]
pub struct TurntableOutcome {
    /// Number of frames written.
    pub frames: usize,
    /// Output directory.
    pub dir: PathBuf,
    /// Total bytes written across all frames.
    pub bytes: u64,
    /// Graphics adapter used for the render.
    pub adapter: String,
}

/// Load a saved result and render a turntable sequence to numbered PNG frames.
/// Also writes frame 0 to `png` when provided.
pub fn render_3d_turntable_file(
    input: &Path,
    png: Option<&Path>,
    dir: &Path,
    prefix: &str,
    frames: u32,
    settings: &muslin_render::RenderSettings,
) -> Result<TurntableOutcome> {
    let result = SimulationResult::load(input)
        .with_context(|| format!("loading simulation result {}", input.display()))?;
    let renderer = muslin_render::ViewportRenderer::new()
        .map_err(|err| anyhow::anyhow!("creating wgpu renderer: {err}"))?;
    let adapter = renderer.adapter_description();
    let written = renderer
        .render_turntable_to_dir(&result, None, settings, dir, frames, prefix)
        .map_err(|err| anyhow::anyhow!("rendering turntable: {err}"))?;
    if let Some(png) = png {
        if let Some((first, _)) = written.first() {
            if let Some(parent) = png.parent() {
                if !parent.as_os_str().is_empty() {
                    fs::create_dir_all(parent)
                        .with_context(|| format!("creating directory {}", parent.display()))?;
                }
            }
            fs::copy(first, png)
                .with_context(|| format!("copying {} to {}", first.display(), png.display()))?;
        }
    }
    let bytes = written.iter().map(|(_, bytes)| *bytes).sum();
    Ok(TurntableOutcome {
        frames: written.len(),
        dir: dir.to_path_buf(),
        bytes,
        adapter,
    })
}

/// Load a design draft from exactly one of prompt, spec JSON, or sketch file.
pub fn load_design_draft(
    prompt: Option<&str>,
    sketch: Option<&Path>,
    spec: Option<&Path>,
    target_mm: Option<f64>,
    no_back: bool,
) -> Result<DesignDraft> {
    let sources = prompt.is_some() as u8 + sketch.is_some() as u8 + spec.is_some() as u8;
    if sources != 1 {
        bail!("provide exactly one design input: a prompt, --spec <file>, or --sketch <file>");
    }
    let draft = if let Some(prompt) = prompt {
        DesignDraft::from_prompt(prompt).context("generating pattern from prompt")?
    } else if let Some(spec_path) = spec {
        let text = fs::read_to_string(spec_path)
            .with_context(|| format!("reading garment spec {}", spec_path.display()))?;
        let garment_spec: GarmentSpec = serde_json::from_str(&text)
            .with_context(|| format!("parsing garment spec {}", spec_path.display()))?;
        DesignDraft::from_spec(garment_spec).context("generating pattern from structured spec")?
    } else {
        let sketch_path = sketch.unwrap();
        let options = SketchOptions {
            target_mm: target_mm.unwrap_or(muslin_core::sketch::DEFAULT_TARGET_MM),
            propose_back: !no_back,
            ..SketchOptions::default()
        };
        let (draft, _trace) = sketch_to_draft(sketch_path, &options)
            .with_context(|| format!("tracing sketch {}", sketch_path.display()))?;
        draft
    };
    draft
        .pattern
        .validate()
        .context("validating design draft")?;
    Ok(draft)
}

/// Save a validated draft pattern, respecting the overwrite guard.
pub fn save_pattern_file(pattern: &Pattern, output: &Path, force: bool) -> Result<usize> {
    if output.exists() && !force {
        bail!(
            "refusing to overwrite existing file {} (use --force to overwrite)",
            output.display()
        );
    }
    pattern
        .save(output)
        .with_context(|| format!("writing pattern to {}", output.display()))?;
    let bytes = fs::metadata(output).map(|m| m.len() as usize).unwrap_or(0);
    Ok(bytes)
}

/// Format a sewing plan for terminal output.
pub fn sewing_plan_lines(plan: &SewingPlan) -> Vec<String> {
    let mut lines = vec![format!(
        "Sewing plan: {} proposed pair(s), {} length mismatch(es), {} unpaired seam(s), {} open edge(s), tolerance {:.0}%",
        plan.pairs.len(),
        plan.mismatches.len(),
        plan.unpaired.len(),
        plan.open_edges.len(),
        plan.tolerance_percent
    )];
    for pair in &plan.pairs {
        lines.push(format!(
            "  sew {}.{} <-> {}.{} ({} mm vs {} mm, diff {:+.1} mm / {:+.1}%, reverse_b={})",
            pair.a.piece,
            pair.a.seam,
            pair.b.piece,
            pair.b.seam,
            pair.length_a_mm.round() as i64,
            pair.length_b_mm.round() as i64,
            pair.length_diff_mm,
            pair.length_diff_percent,
            pair.reverse_b
        ));
    }
    for mismatch in &plan.mismatches {
        lines.push(format!(
            "  MISMATCH {}.{} <-> {}.{}: {} mm vs {} mm ({:+.1}%) - {}",
            mismatch.a.piece,
            mismatch.a.seam,
            mismatch.b.piece,
            mismatch.b.seam,
            mismatch.length_a_mm.round() as i64,
            mismatch.length_b_mm.round() as i64,
            mismatch.length_diff_percent,
            mismatch.note
        ));
    }
    for seam in &plan.unpaired {
        lines.push(format!(
            "  unpaired {}.{} ({} mm, {})",
            seam.piece,
            seam.seam,
            seam.length_mm.round() as i64,
            seam.category
        ));
    }
    for seam in &plan.open_edges {
        lines.push(format!(
            "  open edge {}.{} ({} mm)",
            seam.piece,
            seam.seam,
            seam.length_mm.round() as i64
        ));
    }
    lines
}

/// One file written by `design-to-mesh`.
#[derive(Clone, Debug, Serialize)]
pub struct DesignOutputFile {
    /// Output role label.
    pub label: String,
    /// File path.
    pub path: String,
    /// File size in bytes.
    pub bytes: usize,
}

/// Wall-clock timings for `design-to-mesh`, in milliseconds.
#[derive(Clone, Debug, Serialize)]
pub struct DesignRunTimings {
    /// Fit loop time (baseline plus automatic retries).
    pub fitting: f64,
    /// Total solver time summed over every evaluated iteration.
    pub simulation: f64,
    /// Time spent writing all exports.
    pub export: f64,
    /// Total command time up to the report.
    pub total: f64,
}

/// JSON report written to `report.json` by `design-to-mesh`.
#[derive(Clone, Debug, Serialize)]
pub struct DesignRunReport {
    /// Muslin version.
    pub muslin_version: String,
    /// Design source.
    pub source: DesignSource,
    /// Prompt understanding or sketch summary.
    pub understanding: DesignUnderstanding,
    /// Structured garment spec when the design came from a prompt or spec.
    pub spec: Option<GarmentSpec>,
    /// Pattern summary of the selected iteration.
    pub pattern: PatternSummary,
    /// Sewing plan of the selected pattern.
    pub sewing_plan: SewingPlan,
    /// Fit iteration report.
    pub fit_report: FitReport,
    /// Deterministic end-state simulation metrics of the selected iteration.
    pub simulation: SimulationSummary,
    /// Export files written.
    pub outputs: Vec<DesignOutputFile>,
    /// Timings.
    pub timings_ms: DesignRunTimings,
}

/// Run the accepted design loop and write every output into `out_dir`.
pub fn run_design_to_mesh(
    draft: DesignDraft,
    options: &DesignFlowOptions,
    out_dir: &Path,
    force: bool,
) -> Result<(DesignFlowResult, DesignRunReport, PathBuf)> {
    let started = Instant::now();
    let files = [
        "pattern.muslin",
        "result.json",
        "report.json",
        "preview.svg",
        "mesh.obj",
        "mesh-retopo.obj",
        "mesh.gltf",
        "mesh.glb",
        "animation.json",
    ];
    if !force {
        for name in files {
            let path = out_dir.join(name);
            if path.exists() {
                bail!(
                    "refusing to overwrite existing file {} (use --force to overwrite)",
                    path.display()
                );
            }
        }
    }
    fs::create_dir_all(out_dir)
        .with_context(|| format!("creating output directory {}", out_dir.display()))?;

    let flow = run_pipeline(draft, options).context("running design try-on loop")?;
    let fitting_ms = flow.fitting_time_ms;
    let simulation_ms = flow.fit_report.simulation_time_ms;
    let export_start = Instant::now();
    let mut outputs: Vec<DesignOutputFile> = Vec::new();
    let pattern_path = out_dir.join("pattern.muslin");
    flow.pattern
        .save(&pattern_path)
        .with_context(|| format!("writing pattern to {}", pattern_path.display()))?;
    let bytes = fs::metadata(&pattern_path)
        .map(|m| m.len() as usize)
        .unwrap_or(0);
    outputs.push(DesignOutputFile {
        label: "pattern".to_owned(),
        path: pattern_path.display().to_string(),
        bytes,
    });

    let result_path = out_dir.join("result.json");
    flow.result
        .save(&result_path)
        .with_context(|| format!("writing result to {}", result_path.display()))?;
    let bytes = fs::metadata(&result_path)
        .map(|m| m.len() as usize)
        .unwrap_or(0);
    outputs.push(DesignOutputFile {
        label: "simulation result".to_owned(),
        path: result_path.display().to_string(),
        bytes,
    });

    let preview_path = out_dir.join("preview.svg");
    let bytes = write_preview_svg(&flow.result, &preview_path, &PreviewOptions::default())
        .with_context(|| format!("writing preview to {}", preview_path.display()))?;
    outputs.push(DesignOutputFile {
        label: "software preview".to_owned(),
        path: preview_path.display().to_string(),
        bytes,
    });

    let obj_path = out_dir.join("mesh.obj");
    let bytes = write_obj(&flow.result, &obj_path)
        .with_context(|| format!("writing OBJ to {}", obj_path.display()))?;
    outputs.push(DesignOutputFile {
        label: "OBJ".to_owned(),
        path: obj_path.display().to_string(),
        bytes,
    });

    let retopo_path = out_dir.join("mesh-retopo.obj");
    let bytes = write_retopo_obj(&flow.result, &retopo_path)
        .with_context(|| format!("writing retopo OBJ to {}", retopo_path.display()))?;
    outputs.push(DesignOutputFile {
        label: "retopo OBJ with UVs".to_owned(),
        path: retopo_path.display().to_string(),
        bytes,
    });

    let gltf_options = GltfOptions::default();
    let gltf_path = out_dir.join("mesh.gltf");
    let bytes = write_gltf(&flow.result, &gltf_path, &gltf_options)
        .with_context(|| format!("writing glTF to {}", gltf_path.display()))?;
    outputs.push(DesignOutputFile {
        label: "glTF".to_owned(),
        path: gltf_path.display().to_string(),
        bytes,
    });

    let glb_path = out_dir.join("mesh.glb");
    let bytes = write_glb(&flow.result, &glb_path, &gltf_options)
        .with_context(|| format!("writing GLB to {}", glb_path.display()))?;
    outputs.push(DesignOutputFile {
        label: "GLB".to_owned(),
        path: glb_path.display().to_string(),
        bytes,
    });

    if options.frame_stride > 0 {
        let animation_path = out_dir.join("animation.json");
        let bytes = write_animation_cache(&flow.result, &animation_path)
            .with_context(|| format!("writing animation cache to {}", animation_path.display()))?;
        outputs.push(DesignOutputFile {
            label: "animation cache".to_owned(),
            path: animation_path.display().to_string(),
            bytes,
        });
    }
    let export_ms = elapsed_ms(export_start.elapsed());
    let total_ms = elapsed_ms(started.elapsed());
    let pattern_summary = flow.pattern.summary()?;
    let report = DesignRunReport {
        muslin_version: VERSION.to_owned(),
        source: flow.draft.source.clone(),
        understanding: flow.draft.understanding.clone(),
        spec: flow.draft.spec.clone(),
        pattern: pattern_summary,
        sewing_plan: flow.sewing_plan.clone(),
        fit_report: flow.fit_report.clone(),
        simulation: flow.result.summary.clone(),
        outputs,
        timings_ms: DesignRunTimings {
            fitting: fitting_ms,
            simulation: simulation_ms,
            export: export_ms,
            total: total_ms,
        },
    };
    let report_path = out_dir.join("report.json");
    write_pretty_json(&report_path, &report)
        .with_context(|| format!("writing report to {}", report_path.display()))?;
    Ok((flow, report, report_path))
}

/// Input for the full `generate` / `generate-sketch` pipeline.
#[derive(Clone, Debug)]
pub enum GenerateInput {
    /// Text prompt parsed by the offline procedural garment generator.
    Prompt(String),
    /// Structured garment spec JSON file.
    Spec(PathBuf),
    /// Clean SVG/PNG sketch file with sketch trace options.
    Sketch {
        /// Sketch path.
        path: PathBuf,
        /// Trace options (target size, mirrored back, etc.).
        options: SketchOptions,
    },
}

/// One label/value metric in a generation report step.
#[derive(Clone, Debug, Serialize)]
pub struct GenerateMetric {
    /// Metric label.
    pub label: String,
    /// Formatted measured or derived value.
    pub value: String,
}

/// One pipeline step in the generation report.
#[derive(Clone, Debug, Serialize)]
pub struct GenerateStep {
    /// Step id: input, pattern, sew, simulate, retopo, uv, texture, or export.
    pub id: String,
    /// Human-readable step name.
    pub label: String,
    /// `done` for completed steps, `ready` for export.
    pub status: String,
    /// One-line summary.
    pub summary: String,
    /// Measured metrics.
    pub metrics: Vec<GenerateMetric>,
}

/// Retopology metrics in the generation report.
#[derive(Clone, Debug, Serialize)]
pub struct GenerateRetopoReport {
    /// Target quad edge length in millimetres.
    pub target_edge_mm: Option<f64>,
    /// Measured mean quad edge length in millimetres.
    pub mean_edge_mm: f64,
    /// Number of quad faces.
    pub quads: usize,
    /// Number of leftover triangle faces.
    pub triangles: usize,
    /// Fraction of faces that are quads.
    pub quad_coverage: f64,
    /// True when the retopo mesh contains only quads.
    pub quad_only: bool,
    /// Source triangle count before retopology.
    pub source_triangles: usize,
    /// Output vertex count.
    pub vertices: usize,
    /// Approximate UV atlas side in millimetres.
    pub uv_atlas_size_mm: f64,
}

/// UV metrics in the generation report.
#[derive(Clone, Debug, Serialize)]
pub struct GenerateUvReport {
    /// UV unwrap method (`seam_aware` or `shelf`).
    pub method: String,
    /// Number of UV islands.
    pub island_count: usize,
    /// Seam edges cut.
    pub seam_cut_edges: usize,
    /// Boundary edges cut.
    pub boundary_cut_edges: usize,
    /// Atlas padding in UV units.
    pub atlas_padding: f64,
    /// Fraction of atlas covered by island rectangles.
    pub atlas_coverage: f64,
    /// Islands that used the fallback projection.
    pub fallback_count: usize,
    /// Mean UV stretch error.
    pub stretch_error_mean: f64,
    /// True when the overlap check found no overlapping islands.
    pub overlap_free: bool,
    /// Number of overlapping island pairs.
    pub overlapping_pairs: usize,
    /// Number of islands checked.
    pub checked_islands: usize,
}

/// Texture metrics in the generation report.
#[derive(Clone, Debug, Serialize)]
pub struct GenerateTextureReport {
    /// Pattern name (`plain`, `stripes`, `checks`, `denim_twill`).
    pub pattern: String,
    /// Square texture size in pixels.
    pub width: u32,
    /// Square texture height in pixels.
    pub height: u32,
    /// Base colour as lowercase RRGGBB.
    pub base_color: String,
    /// Accent colour as lowercase RRGGBB.
    pub accent_color: String,
    /// Encoded PNG size in bytes.
    pub png_bytes: usize,
    /// Fraction of texels covered by UV islands.
    pub covered_fraction: f64,
}

/// JSON report written to `report.json` and printed by `--json`.
#[derive(Clone, Debug, Serialize)]
pub struct GenerateReport {
    /// Muslin version.
    pub muslin_version: String,
    /// Input mode: `prompt`, `spec`, or `sketch`.
    pub mode: String,
    /// Human-readable input label.
    pub input: String,
    /// Design source details.
    pub source: DesignSource,
    /// Prompt/design understanding.
    pub understanding: DesignUnderstanding,
    /// Structured garment spec when input was prompt or spec.
    pub spec: Option<GarmentSpec>,
    /// Sketch trace statistics when input was a sketch.
    pub trace: Option<SketchTrace>,
    /// Piece ids in pattern order.
    pub pieces: Vec<String>,
    /// Pattern summary of the selected iteration.
    pub pattern: PatternSummary,
    /// Sewing plan of the selected pattern.
    pub sewing_plan: SewingPlan,
    /// Fit iteration report.
    pub fit_report: FitReport,
    /// Final simulation summary of the selected iteration.
    pub simulation: SimulationSummary,
    /// Pipeline steps with measured metrics.
    pub steps: Vec<GenerateStep>,
    /// Retopology metrics.
    pub retopo: GenerateRetopoReport,
    /// UV layout and overlap metrics.
    pub uv: GenerateUvReport,
    /// Baked fabric-paint texture metrics.
    pub texture: GenerateTextureReport,
    /// Files written into the output directory.
    pub outputs: Vec<DesignOutputFile>,
    /// Generation wall time in milliseconds.
    pub generation_ms: f64,
    /// Export and file-writing time in milliseconds.
    pub export_ms: f64,
    /// Total command wall time in milliseconds.
    pub total_ms: f64,
}

/// Output file names checked and written by the full generate pipeline.
pub const GENERATE_OUTPUT_FILES: &[&str] = &[
    "pattern.muslin",
    "preview.svg",
    "model.obj",
    "model.mtl",
    "model_texture.png",
    "model.glb",
    "model.gltf",
    "model.fbx",
    "muslin_fabric_texture.png",
    "retopo.obj",
    "retopo.mtl",
    "retopo_texture.png",
    "texture.png",
    "report.json",
];

fn parse_hex_color(value: &str, flag: &str) -> Result<[u8; 3]> {
    let trimmed = value.trim().trim_start_matches('#');
    if trimmed.len() != 6 || !trimmed.chars().all(|c| c.is_ascii_hexdigit()) {
        bail!("invalid {flag} '{value}' (expected six hex digits, for example 566e94)");
    }
    let parse = |range: std::ops::Range<usize>| -> Result<u8> {
        u8::from_str_radix(&trimmed[range], 16).with_context(|| format!("invalid {flag} '{value}'"))
    };
    Ok([parse(0..2)?, parse(2..4)?, parse(4..6)?])
}

fn hex_color(color: [u8; 3]) -> String {
    format!("{:02x}{:02x}{:02x}", color[0], color[1], color[2])
}

fn push_generate_output(
    outputs: &mut Vec<DesignOutputFile>,
    label: &str,
    path: &Path,
) -> Result<()> {
    if !path.exists() {
        bail!("expected output file was not written: {}", path.display());
    }
    let bytes = fs::metadata(path)
        .map(|m| m.len() as usize)
        .with_context(|| format!("reading metadata for {}", path.display()))?;
    outputs.push(DesignOutputFile {
        label: label.to_owned(),
        path: path.display().to_string(),
        bytes,
    });
    Ok(())
}

/// Run the full offline v2.0.0 generate workflow and write pattern, simulation preview,
/// textured OBJ/FBX/glTF/GLB, retopo OBJ+UV+texture, baked texture PNGs, and report.
pub fn run_generate(
    input: GenerateInput,
    options: &GenerateOptions,
    out_dir: &Path,
    force: bool,
) -> Result<(GenerateReport, PathBuf)> {
    let started = Instant::now();
    if !force {
        for name in GENERATE_OUTPUT_FILES {
            let path = out_dir.join(name);
            if path.exists() {
                bail!(
                    "refusing to overwrite existing file {} (use --force to overwrite)",
                    path.display()
                );
            }
        }
    }
    fs::create_dir_all(out_dir)
        .with_context(|| format!("creating output directory {}", out_dir.display()))?;

    let (mode, input_label, generated): (String, String, GeneratedDesign) = match &input {
        GenerateInput::Prompt(prompt) => (
            "prompt".to_owned(),
            prompt.clone(),
            generate_from_prompt(prompt, options).context("generating garment from prompt")?,
        ),
        GenerateInput::Spec(path) => {
            let text = fs::read_to_string(path)
                .with_context(|| format!("reading garment spec {}", path.display()))?;
            let spec: GarmentSpec = serde_json::from_str(&text)
                .with_context(|| format!("parsing garment spec {}", path.display()))?;
            let label = path.display().to_string();
            (
                "spec".to_owned(),
                label,
                generate_from_spec(&spec, options).context("generating garment from spec")?,
            )
        }
        GenerateInput::Sketch {
            path,
            options: sketch_options,
        } => {
            let label = path.display().to_string();
            (
                "sketch".to_owned(),
                label,
                generate_from_sketch(path, sketch_options, options).with_context(|| {
                    format!("generating garment from sketch {}", path.display())
                })?,
            )
        }
    };
    let generation_ms = generated.total_ms;
    let export_start = Instant::now();
    let result = &generated.flow.result;
    let paint = &options.texture;
    let obj_options = ObjOptions {
        uv_method: options.uv_method,
        ..ObjOptions::default()
    };
    let gltf_options = GltfOptions {
        include_uvs: true,
        include_materials: true,
        uv_method: options.uv_method,
        ..GltfOptions::default()
    };
    let mut outputs: Vec<DesignOutputFile> = Vec::new();

    let pattern_path = out_dir.join("pattern.muslin");
    generated
        .flow
        .pattern
        .save(&pattern_path)
        .with_context(|| format!("writing pattern to {}", pattern_path.display()))?;
    push_generate_output(&mut outputs, "pattern", &pattern_path)?;

    let preview_path = out_dir.join("preview.svg");
    write_preview_svg(result, &preview_path, &PreviewOptions::default())
        .with_context(|| format!("writing preview to {}", preview_path.display()))?;
    push_generate_output(&mut outputs, "software preview", &preview_path)?;

    let texture_path = out_dir.join("texture.png");
    write_texture_png(&generated.texture, &texture_path)
        .with_context(|| format!("writing texture to {}", texture_path.display()))?;
    push_generate_output(&mut outputs, "baked texture PNG", &texture_path)?;

    let obj_path = out_dir.join("model.obj");
    write_obj_with_texture(result, &obj_path, &obj_options, paint)
        .with_context(|| format!("writing textured OBJ to {}", obj_path.display()))?;
    push_generate_output(&mut outputs, "textured OBJ", &obj_path)?;
    push_generate_output(
        &mut outputs,
        "textured OBJ material",
        &out_dir.join("model.mtl"),
    )?;
    push_generate_output(
        &mut outputs,
        "textured OBJ texture",
        &out_dir.join("model_texture.png"),
    )?;

    let retopo_path = out_dir.join("retopo.obj");
    write_textured_retopo_obj(&generated.retopo, &generated.texture, &retopo_path)
        .with_context(|| format!("writing retopo OBJ to {}", retopo_path.display()))?;
    push_generate_output(
        &mut outputs,
        "textured retopo quad OBJ with UVs",
        &retopo_path,
    )?;
    push_generate_output(&mut outputs, "retopo material", &out_dir.join("retopo.mtl"))?;
    push_generate_output(
        &mut outputs,
        "retopo texture",
        &out_dir.join("retopo_texture.png"),
    )?;

    let gltf_path = out_dir.join("model.gltf");
    write_gltf_with_texture(result, &gltf_path, &gltf_options, paint)
        .with_context(|| format!("writing textured glTF to {}", gltf_path.display()))?;
    push_generate_output(&mut outputs, "textured glTF", &gltf_path)?;

    let glb_path = out_dir.join("model.glb");
    write_glb_with_texture(result, &glb_path, &gltf_options, paint)
        .with_context(|| format!("writing textured GLB to {}", glb_path.display()))?;
    push_generate_output(&mut outputs, "textured GLB", &glb_path)?;

    let fbx_text =
        export_fbx_with_texture(result, &obj_options, paint).context("building textured FBX")?;
    let fbx_path = out_dir.join("model.fbx");
    fs::write(&fbx_path, fbx_text.as_bytes())
        .with_context(|| format!("writing FBX to {}", fbx_path.display()))?;
    let fbx_texture_path = out_dir.join("muslin_fabric_texture.png");
    fs::write(&fbx_texture_path, &generated.texture.png_rgb)
        .with_context(|| format!("writing FBX texture to {}", fbx_texture_path.display()))?;
    push_generate_output(&mut outputs, "textured FBX", &fbx_path)?;
    push_generate_output(&mut outputs, "FBX texture", &fbx_texture_path)?;

    let export_ms = elapsed_ms(export_start.elapsed());
    let flow = &generated.flow;
    let pattern_summary = flow.pattern.summary()?;
    let steps: Vec<GenerateStep> = generated
        .steps
        .iter()
        .map(|step| GenerateStep {
            id: step.id.clone(),
            label: step.label.clone(),
            status: step.status.clone(),
            summary: step.summary.clone(),
            metrics: step
                .metrics
                .iter()
                .map(|metric| GenerateMetric {
                    label: metric.label.clone(),
                    value: metric.value.clone(),
                })
                .collect(),
        })
        .collect();
    let layout = &generated.retopo.uv_layout;
    let uv_method = match options.uv_method {
        UvMethod::SeamAware => "seam_aware",
        UvMethod::Shelf => "shelf",
    };
    let report = GenerateReport {
        muslin_version: VERSION.to_owned(),
        mode,
        input: input_label,
        source: flow.draft.source.clone(),
        understanding: flow.draft.understanding.clone(),
        spec: generated.spec.clone(),
        trace: generated.trace.clone(),
        pieces: flow
            .pattern
            .pieces
            .iter()
            .map(|piece| piece.id.clone())
            .collect(),
        pattern: pattern_summary,
        sewing_plan: flow.sewing_plan.clone(),
        fit_report: flow.fit_report.clone(),
        simulation: flow.result.summary.clone(),
        steps,
        retopo: GenerateRetopoReport {
            target_edge_mm: generated.retopo.target_edge_mm,
            mean_edge_mm: generated.retopo.mean_edge_mm,
            quads: generated.retopo.quads.len(),
            triangles: generated.retopo.triangles.len(),
            quad_coverage: generated.retopo.quad_coverage(),
            quad_only: generated.retopo.quad_only,
            source_triangles: generated.retopo.source_triangle_count,
            vertices: generated.retopo.positions_m.len(),
            uv_atlas_size_mm: generated.retopo.uv_atlas_size_mm,
        },
        uv: GenerateUvReport {
            method: uv_method.to_owned(),
            island_count: layout.island_count,
            seam_cut_edges: layout.seam_cut_edges,
            boundary_cut_edges: layout.boundary_cut_edges,
            atlas_padding: layout.atlas_padding,
            atlas_coverage: layout.atlas_coverage,
            fallback_count: layout.fallback_count,
            stretch_error_mean: layout.stats.stretch_error_mean,
            overlap_free: generated.uv_overlap.overlap_free,
            overlapping_pairs: generated.uv_overlap.overlapping_pairs,
            checked_islands: generated.uv_overlap.checked_islands,
        },
        texture: GenerateTextureReport {
            pattern: generated.texture.pattern.to_string(),
            width: generated.texture.width,
            height: generated.texture.height,
            base_color: hex_color(generated.texture.base_color),
            accent_color: hex_color(generated.texture.accent_color),
            png_bytes: generated.texture.png_rgb.len(),
            covered_fraction: generated.texture.covered_fraction,
        },
        outputs,
        generation_ms,
        export_ms,
        total_ms: elapsed_ms(started.elapsed()),
    };
    let report_path = out_dir.join("report.json");
    write_pretty_json(&report_path, &report)
        .with_context(|| format!("writing report to {}", report_path.display()))?;
    Ok((report, report_path))
}

/// Human-readable lines describing a generate run.
pub fn generate_report_lines(report: &GenerateReport) -> Vec<String> {
    let mut lines = vec![format!(
        "Muslin {} offline generation ({}) | input: {}",
        report.muslin_version, report.mode, report.input
    )];
    for piece in &report.pieces {
        lines.push(format!("  piece: {piece}"));
    }
    for step in &report.steps {
        lines.push(format!(
            "[{}] {}: {}",
            step.status, step.label, step.summary
        ));
        if !step.metrics.is_empty() {
            let metrics: Vec<String> = step
                .metrics
                .iter()
                .map(|metric| format!("{} {}", metric.label, metric.value))
                .collect();
            lines.push(format!("    {}", metrics.join(" | ")));
        }
    }
    lines.push(format!(
        "Fit: {} iteration(s), selected {}, score {:.1}/100 | simulation {} particles, {} triangles",
        report.fit_report.iterations.len(),
        report.fit_report.best_iteration,
        report.fit_report.best_fit_score,
        report.simulation.particle_count,
        report.simulation.triangle_count
    ));
    lines.push(format!(
        "Retopo: {} quads, {} leftover triangles, quad coverage {:.1}%, target edge {} mm, mean edge {:.2} mm",
        report.retopo.quads,
        report.retopo.triangles,
        report.retopo.quad_coverage * 100.0,
        report
            .retopo
            .target_edge_mm
            .map(|edge| format!("{edge:.1}"))
            .unwrap_or_else(|| "natural".to_owned()),
        report.retopo.mean_edge_mm
    ));
    lines.push(format!(
        "UV: {} islands, seam cuts {}, overlap_free {} | Texture: {} {}x{} ({} bytes, {:.1}% atlas-covered)",
        report.uv.island_count,
        report.uv.seam_cut_edges,
        report.uv.overlap_free,
        report.texture.pattern,
        report.texture.width,
        report.texture.height,
        report.texture.png_bytes,
        report.texture.covered_fraction * 100.0
    ));
    for output in &report.outputs {
        lines.push(format!(
            "  {}: {} ({} bytes)",
            output.label, output.path, output.bytes
        ));
    }
    lines.push(format!(
        "Timings: generation {:.1} ms, export {:.1} ms, total {:.1} ms (local VM, not a benchmark)",
        report.generation_ms, report.export_ms, report.total_ms
    ));
    lines
}

/// Human-readable lines for a pattern summary.
pub fn pattern_lines(summary: &PatternSummary) -> Vec<String> {
    vec![
        format!("Pattern: {} ({})", summary.name, summary.units),
        format!(
            "Pieces: {} | seam lines: {} | internal lines: {} | sewing: {} | pin groups: {} | tacks: {} | pleats: {} | trims: {}",
            summary.piece_count,
            summary.seam_line_count,
            summary.internal_line_count,
            summary.sewing_count,
            summary.pin_count,
            summary.tack_count,
            summary.pleat_count,
            summary.trim_count
        ),
        format!("Flattened area: {:.4} m^2", summary.total_area_m2),
    ]
}

/// Human-readable lines for a simulation report.
pub fn simulation_lines(report: &SummaryReport) -> Vec<String> {
    let s = &report.simulation;
    let mut lines = vec![
        format!(
            "Simulated '{}': {} particles, {} triangles, {:.1} g fabric",
            s.pattern_name,
            s.particle_count,
            s.triangle_count,
            s.fabric_mass_kg * 1000.0
        ),
        format!(
            "Time: {} steps x {} substeps x {} iterations = {:.2} s simulated",
            s.step_count, s.substep_count, s.solver_iteration_count, s.simulated_time_s
        ),
        format!(
            "Constraints: {} stretch, {} shear, {} bend, {} fold, {} stitch, {} tack | pinned particles: {}",
            s.stretch_constraint_count,
            s.shear_constraint_count,
            s.bend_constraint_count,
            s.fold_constraint_count,
            s.stitch_constraint_count,
            s.tack_constraint_count,
            s.pinned_particle_count
        ),
        format!(
            "Physics: fabric {:?} | self-collision {} | body {:?} {:?} | wind {:.1} m/s | pressure {:.1} Pa",
            s.fabric, s.self_collision, s.body_size, s.body_pose, s.wind_speed_m_s, s.pressure_pa
        ),
        format!(
            "Ground contact: {} particles | mean drop: {:.1} cm | Y range: {:.3}..{:.3} m",
            s.ground_contact_particle_count,
            s.mean_drop_m * 100.0,
            s.bounds_min_m.y,
            s.bounds_max_m.y
        ),
        format!(
            "Stretch error: max {:.3}% / mean {:.3}% | stitch gap: max {:.3} mm / mean {:.3} mm",
            s.stretch_error_max_ratio * 100.0,
            s.stretch_error_mean_ratio * 100.0,
            s.stitch_gap_max_mm,
            s.stitch_gap_mean_mm
        ),
        format!(
            "Final max speed: {:.3} m/s | kinetic energy: {:.4} J",
            s.max_speed_m_s, s.kinetic_energy_j
        ),
    ];
    if s.body_motion != muslin_core::BodyMotion::None {
        lines.push(format!(
            "Body motion: {} x{} cycle(s), frames {}..{} | peak cloth displacement {:.3} m",
            s.body_motion.as_str(),
            s.body_motion_cycles,
            s.body_motion_start_step,
            s.body_motion_end_step,
            s.body_motion_peak_displacement_m
        ));
    }
    if !s.layer_settings.is_empty() {
        let parts: Vec<String> = s
            .layer_settings
            .iter()
            .map(|setting| {
                format!(
                    "L{} {} {:.2}x",
                    setting.layer,
                    setting
                        .fabric
                        .map(|fabric| format!("{fabric:?}"))
                        .unwrap_or_else(|| "default".to_owned()),
                    setting.pressure_scale
                )
            })
            .collect();
        lines.push(format!("Layers: {}", parts.join(", ")));
    }
    lines.push(format!(
        "Measured local time: simulation {:.2} ms, total {:.2} ms (not a cross-machine benchmark)",
        report.timings_ms.simulation, report.timings_ms.total
    ));
    if let Some(path) = &report.outputs.result {
        lines.push(format!("Result: {path}"));
    }
    if let Some(path) = &report.outputs.obj {
        lines.push(format!("OBJ: {path}"));
    }
    if let Some(path) = &report.outputs.obj_retopo {
        lines.push(format!("Retopologised OBJ: {path}"));
    }
    if let Some(path) = &report.outputs.gltf {
        lines.push(format!("glTF: {path}"));
    }
    if let Some(path) = &report.outputs.glb {
        lines.push(format!("GLB: {path}"));
    }
    if let Some(path) = &report.outputs.obj_frames {
        lines.push(format!("OBJ frames: {path}"));
    }
    if let Some(path) = &report.outputs.animation_cache {
        lines.push(format!("Animation cache: {path}"));
    }
    if let Some(path) = &report.outputs.preview {
        lines.push(format!("Preview: {path}"));
    }
    if let Some(path) = &report.outputs.summary {
        lines.push(format!("Summary: {path}"));
    }
    lines
}

/// Write pretty JSON to `path`, creating parent directories as needed.
pub fn write_pretty_json<T: Serialize>(path: &Path, value: &T) -> Result<()> {
    let mut text = serde_json::to_string_pretty(value).context("encoding JSON")?;
    text.push('\n');
    if let Some(parent) = path.parent() {
        if !parent.as_os_str().is_empty() {
            fs::create_dir_all(parent)
                .with_context(|| format!("creating directory {}", parent.display()))?;
        }
    }
    fs::write(path, text).with_context(|| format!("writing {}", path.display()))?;
    Ok(())
}

fn elapsed_ms(duration: std::time::Duration) -> f64 {
    (duration.as_secs_f64() * 1000.0 * 1000.0).round() / 1000.0
}

/// Build validated full-pipeline options from shared `generate` CLI flags.
pub fn build_generate_options(args: &GeneratePipelineArgs) -> Result<GenerateOptions> {
    let pattern = FabricPattern::parse(&args.texture_pattern)
        .map_err(|err| anyhow::anyhow!(err.to_string()))
        .context("parsing --texture-pattern")?;
    let texture = FabricPaint {
        pattern,
        base_color: parse_hex_color(&args.texture_color, "--texture-color")?,
        accent_color: parse_hex_color(&args.texture_accent, "--texture-accent")?,
        size: args.texture_size,
        ..FabricPaint::default()
    };
    texture
        .validate()
        .map_err(|err| anyhow::anyhow!(err.to_string()))?;
    if !args.retopo_edge.is_finite() || args.retopo_edge <= 0.0 {
        bail!("--retopo-edge must be a positive number of millimetres");
    }
    let mut flow = DesignFlowOptions {
        max_iterations: args.fit_iterations,
        ..DesignFlowOptions::default()
    };
    if let Some(value) = args.steps {
        flow.sim.steps = value;
    }
    if let Some(value) = args.spacing {
        flow.sim.spacing_mm = value;
    }
    if let Some(value) = args.substeps {
        flow.sim.substeps = value;
    }
    if let Some(value) = args.solver_iterations {
        flow.sim.iterations = value;
    }
    flow.frame_stride = args.frames;
    Ok(GenerateOptions {
        flow,
        target_edge_mm: Some(args.retopo_edge),
        uv_method: args.uv_mode.into(),
        retopo_mode: args.retopo_mode.into(),
        field_relax_iterations: 2,
        texture,
    })
}
