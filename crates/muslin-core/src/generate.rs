//! Offline, deterministic end-to-end garment generation.
//!
//! One call turns a text prompt, a structured garment spec, or an SVG/PNG line sketch into
//! reviewable pattern pieces, a sewn garment simulated on the avatar, a target-edge quad
//! retopology, a seam-aware UV unwrap, and a baked fabric-paint texture atlas.
//!
//! Everything here is local and deterministic: the procedural generator parses simple garment
//! intents (garment type, sleeve length, neckline, fit, length, fabric) with the same grammar
//! as the design assistant, and the sketch tracer reads up to two closed contours (front and
//! back) from a clean line drawing. No network, API key, or runtime model is used. The
//! generator is not an image-to-pattern neural model; see `docs/AI.md` for the limits.

use crate::design::{DesignDraft, DesignSource, GarmentSpec};
use crate::edge_loops::{field_aligned_retopology, FieldRetopoOptions};
use crate::error::{MuslinError, Result};
use crate::pipeline::{run_pipeline, DesignFlowOptions, DesignFlowResult};
use crate::retopo::{
    retopologize_with_edge_length, retopologize_with_options, RetopoMesh, RetopoMode, RetopoOptions,
};
use crate::sim::SimulationResult;
use crate::sketch::{sketch_to_draft, SketchOptions, SketchTrace};
use crate::texture::{bake_fabric_texture, BakedTexture, FabricPaint};
use crate::uv::{uv_overlap_report, UvLayout, UvMethod, UvOverlapReport};
use std::path::Path;
use std::time::Instant;

/// Options for the full offline generation workflow.
#[derive(Clone, Debug, PartialEq)]
pub struct GenerateOptions {
    /// Fit/try-on loop options (simulation config, automatic retries, frame capture).
    pub flow: DesignFlowOptions,
    /// Target quad edge length in millimetres. `None` uses the natural Catmull-Clark mesh.
    pub target_edge_mm: Option<f64>,
    /// UV unwrap method; defaults to seam-aware LSCM.
    pub uv_method: UvMethod,
    /// Retopology mode; defaults to the target-edge remesh, field-aligned loops are optional.
    pub retopo_mode: RetopoMode,
    /// Relaxation passes for field-aligned loop retopology (0 keeps the base quad mesh).
    pub field_relax_iterations: usize,
    /// Fabric-paint texture to bake from the UV layout.
    pub texture: FabricPaint,
}

impl Default for GenerateOptions {
    fn default() -> Self {
        Self {
            flow: DesignFlowOptions::default(),
            target_edge_mm: Some(25.0),
            uv_method: UvMethod::SeamAware,
            retopo_mode: RetopoMode::TargetEdge,
            field_relax_iterations: 2,
            texture: FabricPaint::default(),
        }
    }
}

/// One label/value pair shown in a workflow step card.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WorkflowMetric {
    /// Short metric label.
    pub label: String,
    /// Measured or derived value, already formatted for display.
    pub value: String,
}

/// One step of the generation pipeline, with real counts and measured values.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WorkflowStep {
    /// Step id: `input`, `pattern`, `sew`, `simulate`, `retopo`, `uv`, `texture`, or `export`.
    pub id: String,
    /// Human-readable step name.
    pub label: String,
    /// `done` for completed steps, `ready` for export formats that callers can write.
    pub status: String,
    /// One-line summary of what happened.
    pub summary: String,
    /// Measured metrics for this step.
    pub metrics: Vec<WorkflowMetric>,
}

/// Complete result of the offline generation workflow.
#[derive(Clone, Debug)]
pub struct GeneratedDesign {
    /// The source draft after fitting (pattern, sewing plan, understanding, repairs).
    pub draft: DesignDraft,
    /// Structured garment spec when the input was a prompt or spec (None for sketches).
    pub spec: Option<GarmentSpec>,
    /// Sketch trace statistics when the input was a sketch.
    pub trace: Option<SketchTrace>,
    /// Fit/try-on loop result with the selected pattern and simulated cloth.
    pub flow: DesignFlowResult,
    /// Quad-dominant retopology with per-vertex UVs.
    pub retopo: RetopoMesh,
    /// Fabric-paint texture atlas baked from the UV layout.
    pub texture: BakedTexture,
    /// UV island overlap check for the layout used by the retopo mesh.
    pub uv_overlap: UvOverlapReport,
    /// Pipeline steps in order, with real previews available from the fields above.
    pub steps: Vec<WorkflowStep>,
    /// Total wall-clock time for this call, in milliseconds.
    pub total_ms: f64,
}

/// Parse a text prompt, then generate the whole garment offline.
pub fn generate_from_prompt(prompt: &str, options: &GenerateOptions) -> Result<GeneratedDesign> {
    let started = Instant::now();
    let draft = DesignDraft::from_prompt(prompt)?;
    generate_inner(draft, None, options, started)
}

/// Build from a structured spec, then generate the whole garment offline.
pub fn generate_from_spec(
    spec: &GarmentSpec,
    options: &GenerateOptions,
) -> Result<GeneratedDesign> {
    let started = Instant::now();
    let draft = DesignDraft::from_spec(spec.clone())?;
    generate_inner(draft, None, options, started)
}

/// Trace an SVG or PNG sketch, then generate the whole garment offline.
///
/// A clean line drawing with two closed contours is read left-to-right as front and back;
/// one contour is traced as the front and mirrored to a back piece when `propose_back` is set.
pub fn generate_from_sketch(
    path: &Path,
    sketch_options: &SketchOptions,
    options: &GenerateOptions,
) -> Result<GeneratedDesign> {
    let started = Instant::now();
    let (draft, trace) = sketch_to_draft(path, sketch_options)?;
    generate_inner(draft, Some(trace), options, started)
}

/// Generate the whole garment from an already reviewed draft.
pub fn generate_from_draft(
    draft: DesignDraft,
    trace: Option<SketchTrace>,
    options: &GenerateOptions,
) -> Result<GeneratedDesign> {
    generate_inner(draft, trace, options, Instant::now())
}

fn generate_inner(
    draft: DesignDraft,
    trace: Option<SketchTrace>,
    options: &GenerateOptions,
    started: Instant,
) -> Result<GeneratedDesign> {
    validate_options(options)?;
    let flow = run_pipeline(draft, &options.flow)?;
    let result = &flow.result;
    let target_edge_mm = options.target_edge_mm;
    let retopo = match (options.retopo_mode, target_edge_mm) {
        (RetopoMode::FieldAligned, Some(edge_mm)) => field_aligned_retopology(
            result,
            &FieldRetopoOptions {
                uv_method: options.uv_method,
                target_edge_mm: edge_mm,
                target_quads: None,
                relax_iterations: options.field_relax_iterations,
            },
        )?,
        (RetopoMode::FieldAligned, None) => field_aligned_retopology(
            result,
            &FieldRetopoOptions {
                uv_method: options.uv_method,
                target_edge_mm: 25.0,
                target_quads: None,
                relax_iterations: options.field_relax_iterations,
            },
        )?,
        (RetopoMode::TargetEdge, Some(edge_mm)) => {
            retopologize_with_edge_length(result, edge_mm, options.uv_method)?
        }
        (RetopoMode::TargetEdge, None) => retopologize_with_options(
            result,
            &RetopoOptions {
                uv_method: options.uv_method,
                ..RetopoOptions::default()
            },
        )?,
    };
    let uv_overlap = uv_overlap_report(result, &retopo.uv_layout)?;
    let texture = bake_fabric_texture(result, &retopo.uv_layout, &options.texture)?;
    let spec = flow.draft.spec.clone();
    let steps = build_steps(
        &flow,
        trace.as_ref(),
        &retopo,
        &uv_overlap,
        &texture,
        options,
    );
    let total_ms = started.elapsed().as_secs_f64() * 1000.0;
    Ok(GeneratedDesign {
        draft: flow.draft.clone(),
        spec,
        trace,
        flow,
        retopo,
        texture,
        uv_overlap,
        steps,
        total_ms,
    })
}

fn validate_options(options: &GenerateOptions) -> Result<()> {
    if let Some(edge) = options.target_edge_mm {
        if !edge.is_finite() || edge <= 0.0 {
            return Err(MuslinError::Export(
                "generate target edge must be a positive number of millimetres".to_owned(),
            ));
        }
    }
    Ok(())
}

fn metric(label: &str, value: impl Into<String>) -> WorkflowMetric {
    WorkflowMetric {
        label: label.to_owned(),
        value: value.into(),
    }
}

fn mean_quad_edge_mm(retopo: &RetopoMesh) -> f64 {
    let mut total = 0.0f64;
    let mut count = 0usize;
    for quad in &retopo.quads {
        for k in 0..4 {
            let a = quad[k] as usize;
            let b = quad[(k + 1) % 4] as usize;
            if a < retopo.positions_m.len() && b < retopo.positions_m.len() {
                total += (retopo.positions_m[a] - retopo.positions_m[b]).length();
                count += 1;
            }
        }
    }
    if count == 0 {
        0.0
    } else {
        total / count as f64 * 1000.0
    }
}

fn pattern_seam_count(pattern: &crate::pattern::Pattern) -> usize {
    pattern
        .pieces
        .iter()
        .map(|piece| piece.seam_lines.len())
        .sum()
}

fn input_step(flow: &DesignFlowResult, trace: Option<&SketchTrace>) -> WorkflowStep {
    let draft = &flow.draft;
    let mut metrics = Vec::new();
    let (summary, source_kind) = match &draft.source {
        DesignSource::Prompt { prompt } => {
            metrics.push(metric("Input", "text prompt"));
            metrics.push(metric("Prompt", format!("\"{}\"", prompt.trim())));
            (
                "Parsed garment intents from the prompt with the offline grammar.".to_owned(),
                "prompt",
            )
        }
        DesignSource::Spec => {
            metrics.push(metric("Input", "structured spec"));
            (
                "Built the garment from the structured spec fields.".to_owned(),
                "spec",
            )
        }
        DesignSource::Sketch { path, format } => {
            metrics.push(metric("Input", format!("sketch ({format})")));
            metrics.push(metric("Path", path.clone()));
            if let Some(trace) = trace {
                metrics.push(metric(
                    "Sheet",
                    if trace.front_back_sheet {
                        "front + back contours".to_owned()
                    } else {
                        "single contour + mirrored back".to_owned()
                    },
                ));
                metrics.push(metric(
                    "Traced outline",
                    format!(
                        "{} -> {} points",
                        trace.contour_points, trace.simplified_points
                    ),
                ));
            }
            (
                "Traced closed contour(s) from the sketch into pattern outlines.".to_owned(),
                "sketch",
            )
        }
    };
    if let Some(spec) = &draft.spec {
        metrics.push(metric("Garment", spec.garment.as_str()));
        metrics.push(metric("Sleeves", spec.sleeves.as_str()));
        metrics.push(metric("Neckline", spec.neckline.as_str()));
        metrics.push(metric("Fit", spec.fit.as_str()));
        metrics.push(metric("Length", spec.length.as_str()));
        metrics.push(metric("Fabric", spec.fabric.as_str()));
        metrics.push(metric("Colour", spec.colour.clone()));
    }
    if !draft.understanding.unrecognized.is_empty() {
        metrics.push(metric(
            "Unrecognized",
            draft.understanding.unrecognized.join(", "),
        ));
    }
    if trace.is_none() && source_kind != "sketch" && !draft.understanding.assumptions.is_empty() {
        metrics.push(metric(
            "Assumptions",
            draft.understanding.assumptions.join("; "),
        ));
    }
    WorkflowStep {
        id: "input".to_owned(),
        label: "Input".to_owned(),
        status: "done".to_owned(),
        summary,
        metrics,
    }
}

fn build_steps(
    flow: &DesignFlowResult,
    trace: Option<&SketchTrace>,
    retopo: &RetopoMesh,
    uv_overlap: &UvOverlapReport,
    texture: &BakedTexture,
    options: &GenerateOptions,
) -> Vec<WorkflowStep> {
    let draft = &flow.draft;
    let pattern = &flow.pattern;
    let result = &flow.result;
    let report = &flow.fit_report;

    let input = input_step(flow, trace);

    let pattern_step = WorkflowStep {
        id: "pattern".to_owned(),
        label: "Pattern".to_owned(),
        status: "done".to_owned(),
        summary: format!(
            "Built {} pattern piece(s) for '{}'.",
            pattern.pieces.len(),
            pattern.name
        ),
        metrics: vec![
            metric("Pattern", pattern.name.clone()),
            metric("Pieces", pattern.pieces.len().to_string()),
            metric("Seam lines", pattern_seam_count(pattern).to_string()),
            metric("Notches", pattern.notches.len().to_string()),
            metric(
                "Seam allowance rules",
                pattern.seam_allowances.len().to_string(),
            ),
            metric("Pleats", pattern.pleats.len().to_string()),
            metric("Repairs", draft.repairs.len().to_string()),
        ],
    };

    let sew_step = WorkflowStep {
        id: "sew".to_owned(),
        label: "Sew".to_owned(),
        status: "done".to_owned(),
        summary: format!(
            "Proposed and applied {} sewing relation(s) with {} length mismatch(es).",
            draft.sewing_plan.pairs.len(),
            draft.sewing_plan.mismatches.len()
        ),
        metrics: vec![
            metric("Sewing relations", pattern.sewing.len().to_string()),
            metric("Proposed pairs", draft.sewing_plan.pairs.len().to_string()),
            metric("Mismatches", draft.sewing_plan.mismatches.len().to_string()),
            metric(
                "Unpaired seams",
                draft.sewing_plan.unpaired.len().to_string(),
            ),
            metric(
                "Tolerance",
                format!("{:.0}%", draft.sewing_plan.tolerance_percent),
            ),
        ],
    };

    let simulate_step = WorkflowStep {
        id: "simulate".to_owned(),
        label: "Simulate".to_owned(),
        status: "done".to_owned(),
        summary: format!(
            "Simulated on the avatar with {} fit iteration(s); best score {:.1}{}.",
            report.iterations.len(),
            report.best_fit_score,
            if report.best_fit_ok {
                ", fit checks passed"
            } else {
                ", fit checks open"
            }
        ),
        metrics: vec![
            metric("Solver steps", report.simulation.steps.to_string()),
            metric(
                "Mesh spacing",
                format!("{:.0} mm", report.simulation.spacing_mm),
            ),
            metric("Fabric", report.simulation.fabric.clone()),
            metric("Fit iterations", report.iterations.len().to_string()),
            metric("Best iteration", report.best_iteration.to_string()),
            metric("Fit score", format!("{:.2}", report.best_fit_score)),
            metric(
                "Fit checks",
                if report.best_fit_ok { "passed" } else { "open" },
            ),
            metric(
                "Simulation time",
                format!("{:.1} ms", report.simulation_time_ms),
            ),
            metric("Fitting time", format!("{:.1} ms", report.fitting_time_ms)),
            metric("Cloth particles", result.positions_m.len().to_string()),
            metric("Cloth triangles", result.triangles.len().to_string()),
        ],
    };

    let mean_edge_mm = retopo.mean_edge_mm;
    let retopo_step = WorkflowStep {
        id: "retopo".to_owned(),
        label: "Retopology".to_owned(),
        status: "done".to_owned(),
        summary: format!(
            "Remeshed to {} quad(s) ({:.0}% quads) at {:.1} mm mean edge.",
            retopo.quads.len(),
            retopo.quad_coverage() * 100.0,
            mean_edge_mm
        ),
        metrics: vec![
            metric(
                "Target edge",
                match options.target_edge_mm {
                    Some(edge) => format!("{edge:.1} mm"),
                    None => "natural (unset)".to_owned(),
                },
            ),
            metric("Mean quad edge", format!("{:.1} mm", mean_edge_mm)),
            metric("Quads", retopo.quads.len().to_string()),
            metric("Leftover triangles", retopo.triangles.len().to_string()),
            metric(
                "Quad coverage",
                format!("{:.1}%", retopo.quad_coverage() * 100.0),
            ),
            metric("Source triangles", retopo.source_triangle_count.to_string()),
            metric("Vertices", retopo.positions_m.len().to_string()),
            metric("Mode", retopo.mode.to_string()),
            metric("Edge loops", retopo.loop_count.to_string()),
            metric("Boundary edges", retopo.boundary_edges.to_string()),
            metric(
                "Surface distance (mean)",
                format!("{:.3} mm", retopo.surface_distance_mean_mm),
            ),
            metric(
                "Surface distance (max)",
                format!("{:.3} mm", retopo.surface_distance_max_mm),
            ),
        ]
        .into_iter()
        .chain(if retopo.mode == RetopoMode::FieldAligned {
            Some(metric(
                "Field alignment",
                format!("{:.1} deg", retopo.field_alignment_deg),
            ))
        } else {
            None
        })
        .collect(),
    };

    let layout: &UvLayout = &retopo.uv_layout;
    let uv_step = WorkflowStep {
        id: "uv".to_owned(),
        label: "UV unwrap".to_owned(),
        status: "done".to_owned(),
        summary: format!(
            "Unwrapped {} island(s) with {}; {}.",
            layout.island_count,
            layout.method,
            if uv_overlap.overlap_free {
                "no overlapping islands".to_owned()
            } else {
                format!(
                    "{} overlapping island pair(s)",
                    uv_overlap.overlapping_pairs
                )
            }
        ),
        metrics: vec![
            metric("Method", layout.method.to_string().to_owned()),
            metric("Islands", layout.island_count.to_string()),
            metric("Seam cuts", layout.seam_cut_edges.to_string()),
            metric("Boundary cuts", layout.boundary_cut_edges.to_string()),
            metric(
                "Atlas coverage",
                format!("{:.1}%", layout.atlas_coverage * 100.0),
            ),
            metric("Island padding", format!("{:.3} UV", layout.atlas_padding)),
            metric("Fallback islands", layout.fallback_count.to_string()),
            metric(
                "Overlap check",
                if uv_overlap.overlap_free {
                    "overlap-free".to_owned()
                } else {
                    format!("{} overlapping pair(s)", uv_overlap.overlapping_pairs)
                },
            ),
            metric(
                "UV stretch (mean)",
                format!("{:.4}", layout.stats.stretch_error_mean),
            ),
            metric(
                "UV area error (mean)",
                format!("{:.4}", layout.stats.area_error_mean),
            ),
        ],
    };

    let texture_step = WorkflowStep {
        id: "texture".to_owned(),
        label: "Fabric texture".to_owned(),
        status: "done".to_owned(),
        summary: format!(
            "Baked {} fabric-paint texture ({} x {} px) from the UV layout.",
            texture.pattern.label(),
            texture.width,
            texture.height
        ),
        metrics: vec![
            metric("Pattern", texture.pattern.label()),
            metric(
                "Resolution",
                format!("{} x {} px", texture.width, texture.height),
            ),
            metric(
                "Coverage",
                format!("{:.1}% of texels", texture.covered_fraction * 100.0),
            ),
            metric("PNG bytes", texture.png_rgb.len().to_string()),
            metric(
                "Base colour",
                format!(
                    "#{:02x}{:02x}{:02x}",
                    options.texture.base_color[0],
                    options.texture.base_color[1],
                    options.texture.base_color[2]
                ),
            ),
        ],
    };

    let export_step = WorkflowStep {
        id: "export".to_owned(),
        label: "Export".to_owned(),
        status: "ready".to_owned(),
        summary:
            "Retopo mesh, UVs, and baked texture are ready for OBJ, FBX, glTF, and GLB export."
                .to_owned(),
        metrics: vec![
            metric("Mesh", format!("{} quads + UVs", retopo.quads.len())),
            metric(
                "Texture",
                format!("{} x {} px PNG", texture.width, texture.height),
            ),
            metric("Formats", "OBJ + MTL, FBX, glTF, GLB"),
            metric("Pipeline time", format!("{:.1} ms", flow.fitting_time_ms)),
        ],
    };

    vec![
        input,
        pattern_step,
        sew_step,
        simulate_step,
        retopo_step,
        uv_step,
        texture_step,
        export_step,
    ]
}

/// Mean quad edge length in millimetres for a retopo mesh (helper for callers and reports).
pub fn retopo_mean_edge_mm(retopo: &RetopoMesh) -> f64 {
    mean_quad_edge_mm(retopo)
}

/// Human-readable summary of a generated design for CLI and MCP output.
pub fn generated_summary_lines(generated: &GeneratedDesign) -> Vec<String> {
    let mut lines = Vec::new();
    for step in &generated.steps {
        lines.push(format!(
            "[{}] {} ({})",
            step.status, step.label, step.summary
        ));
        for m in &step.metrics {
            lines.push(format!("    {}: {}", m.label, m.value));
        }
    }
    lines.push(format!("Total: {:.1} ms", generated.total_ms));
    lines
}

/// Mean edge length of a simulation result's triangles in millimetres (diagnostic helper).
pub fn result_mean_edge_mm(result: &SimulationResult) -> f64 {
    let mut total = 0.0f64;
    let mut count = 0usize;
    for tri in &result.triangles {
        for k in 0..3 {
            let a = tri[k] as usize;
            let b = tri[(k + 1) % 3] as usize;
            if a < result.positions_m.len() && b < result.positions_m.len() {
                total += (result.positions_m[a] - result.positions_m[b]).length();
                count += 1;
            }
        }
    }
    if count == 0 {
        0.0
    } else {
        total / count as f64 * 1000.0
    }
}
