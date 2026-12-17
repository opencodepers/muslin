//! Shared operations used by the CLI and the batch runner.

use anyhow::{bail, Context, Result};
use muslin_core::export::{write_obj, write_preview_svg, PreviewOptions};
use muslin_core::templates::create_pattern;
use muslin_core::{
    simulate, Pattern, PatternSummary, SewingMeshReport, SimConfig, SimulationResult,
    SimulationSummary, TemplateKind, VERSION,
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
    /// Path for the software SVG preview.
    pub preview: Option<PathBuf>,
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
    let result = simulate(pattern, config)?;
    let simulation_ms = elapsed_ms(sim_started.elapsed());

    if let Some(path) = &outputs.obj {
        write_obj(&result, path).with_context(|| format!("writing OBJ to {}", path.display()))?;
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
    /// Number of vertices written.
    pub vertices: usize,
    /// Number of triangles written.
    pub triangles: usize,
    /// Number of bytes written.
    pub bytes: usize,
}

/// Load a saved result and export it as OBJ.
pub fn export_result_file(input: &Path, obj: &Path) -> Result<ExportOutcome> {
    let result = SimulationResult::load(input)
        .with_context(|| format!("loading simulation result {}", input.display()))?;
    let bytes =
        write_obj(&result, obj).with_context(|| format!("writing OBJ to {}", obj.display()))?;
    Ok(ExportOutcome {
        vertices: result.positions_m.len(),
        triangles: result.triangles.len(),
        bytes,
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
            "Pieces: {} | seam lines: {} | internal lines: {} | sewing: {} | pin groups: {}",
            summary.piece_count,
            summary.seam_line_count,
            summary.internal_line_count,
            summary.sewing_count,
            summary.pin_count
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
            "Constraints: {} stretch, {} bend, {} stitch | pinned particles: {}",
            s.stretch_constraint_count,
            s.bend_constraint_count,
            s.stitch_constraint_count,
            s.pinned_particle_count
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
