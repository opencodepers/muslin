//! Shared operations used by the CLI and the batch runner.

use anyhow::{bail, Context, Result};
use muslin_core::export::{
    write_animation_cache, write_obj, write_obj_frames, write_preview_svg, PreviewOptions,
};
use muslin_core::templates::create_pattern;
use muslin_core::{
    simulate, simulate_with_frames, write_glb, write_gltf, write_retopo_obj, GltfOptions, Pattern,
    PatternSummary, SewingMeshReport, SimConfig, SimulationResult, SimulationSummary, TemplateKind,
    VERSION,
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
    /// Path for the glTF 2.0 export.
    pub gltf: Option<PathBuf>,
    /// Path for the binary glTF export.
    pub glb: Option<PathBuf>,
    /// Directory for per-frame OBJ files.
    pub obj_frames: Option<PathBuf>,
    /// Path for the JSON animation cache.
    pub animation_cache: Option<PathBuf>,
    /// Path for the software SVG preview.
    pub preview: Option<PathBuf>,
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
    /// Per-frame OBJ directory.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub obj_frames: Option<String>,
    /// Animation cache path.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub animation_cache: Option<String>,
    /// SVG preview path.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub preview: Option<String>,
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
            obj_frames: outputs.obj_frames.as_ref().map(|p| p.display().to_string()),
            animation_cache: outputs
                .animation_cache
                .as_ref()
                .map(|p| p.display().to_string()),
            preview: outputs.preview.as_ref().map(|p| p.display().to_string()),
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
    let started = Instant::now();

    let sim_started = Instant::now();
    let result = if outputs.frame_stride > 0 {
        simulate_with_frames(pattern, config, outputs.frame_stride, |_| {})?
    } else {
        simulate(pattern, config)?
    };
    let simulation_ms = elapsed_ms(sim_started.elapsed());

    if let Some(path) = &outputs.obj {
        write_obj(&result, path).with_context(|| format!("writing OBJ to {}", path.display()))?;
    }
    if let Some(path) = &outputs.obj_retopo {
        write_retopo_obj(&result, path)
            .with_context(|| format!("writing retopologised OBJ to {}", path.display()))?;
    }
    if let Some(path) = &outputs.gltf {
        write_gltf(&result, path, &GltfOptions::default())
            .with_context(|| format!("writing glTF to {}", path.display()))?;
    }
    if let Some(path) = &outputs.glb {
        write_glb(&result, path, &GltfOptions::default())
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
    /// glTF path.
    pub gltf: Option<PathBuf>,
    /// GLB path.
    pub glb: Option<PathBuf>,
    /// Per-frame OBJ output directory.
    pub obj_frames_dir: Option<PathBuf>,
    /// Prefix for per-frame OBJ files.
    pub frame_prefix: String,
    /// Animation cache path.
    pub animation_cache: Option<PathBuf>,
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
        let count = write_obj(&result, path)
            .with_context(|| format!("writing OBJ to {}", path.display()))?;
        bytes += count;
        written.push(("OBJ".to_owned(), path.display().to_string(), count));
    }
    if let Some(path) = &request.obj_retopo {
        let count = write_retopo_obj(&result, path)
            .with_context(|| format!("writing retopologised OBJ to {}", path.display()))?;
        bytes += count;
        written.push((
            "retopologised OBJ".to_owned(),
            path.display().to_string(),
            count,
        ));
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
    if written.is_empty() {
        bail!("export needs at least one output: --obj, --obj-retopo, --gltf, --glb, --obj-frames-dir or --animation-cache");
    }
    Ok(ExportOutcome {
        vertices: result.positions_m.len(),
        triangles: result.triangles.len(),
        bytes,
        written,
    })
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

/// Human-readable lines for a pattern summary.
pub fn pattern_lines(summary: &PatternSummary) -> Vec<String> {
    vec![
        format!("Pattern: {} ({})", summary.name, summary.units),
        format!(
            "Pieces: {} | seam lines: {} | internal lines: {} | sewing: {} | pin groups: {} | tacks: {} | pleats: {}",
            summary.piece_count,
            summary.seam_line_count,
            summary.internal_line_count,
            summary.sewing_count,
            summary.pin_count,
            summary.tack_count,
            summary.pleat_count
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
        format!(
            "Measured local time: simulation {:.2} ms, total {:.2} ms (not a cross-machine benchmark)",
            report.timings_ms.simulation, report.timings_ms.total
        ),
    ];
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
