//! End-to-end design try-on loop: draft pattern -> simulate on avatar -> critique -> adjust
//! ease and length -> keep the best iteration.
//!
//! The loop is deterministic and offline. Exports are written by the CLI and MCP layers using
//! the returned pattern and simulation result.

use crate::design::{build_from_spec, DesignDraft, GarmentSpec};
use crate::error::{MuslinError, Result};
use crate::fit::{critique, FitMetrics, COVERAGE_GOOD, STRAIN_GOOD};
use crate::math::Vec2;
use crate::patch::repair_and_validate;
use crate::pattern::{Pattern, PinTarget, SegmentGeometry, SewingRelation, TackTarget};
use crate::sewing::{apply_sewing_plan, propose_sewing, SewingPlan};
use crate::sim::{simulate, simulate_with_frames, SimConfig, SimulationResult};
use serde::{Deserialize, Serialize};
use std::time::Instant;

/// Options for automatic fit resize of an existing pattern.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct AutoFitOptions {
    /// Number of automatic re-runs after the baseline run (0..=4).
    pub max_iterations: usize,
    /// Simulation configuration. The avatar is forced on so fit metrics are measured.
    pub sim: SimConfig,
}

impl Default for AutoFitOptions {
    fn default() -> Self {
        let sim = SimConfig {
            avatar: true,
            steps: 110,
            spacing_mm: 30.0,
            substeps: 2,
            iterations: 8,
            ..SimConfig::default()
        };
        Self {
            max_iterations: 2,
            sim,
        }
    }
}

/// Result of the automatic fit resize loop for an existing pattern.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AutoFitResult {
    /// Best pattern after the loop (the baseline pattern when no candidate scored higher).
    pub pattern: Pattern,
    /// Simulation result for the best pattern.
    pub result: SimulationResult,
    /// Every iteration with ease, length scale, metrics, and selection.
    pub fit_report: FitReport,
}

/// Options for the automatic try-on loop.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct DesignFlowOptions {
    /// Number of automatic re-runs after the baseline run. 0 disables iteration; 1 or 2 is
    /// typical.
    pub max_iterations: usize,
    /// Base simulation configuration. The pipeline forces avatar placement and applies the
    /// garment fabric preset before each run.
    pub sim: SimConfig,
    /// Capture animation frames on a final run of the best pattern every N steps (0 disables).
    pub frame_stride: usize,
}

impl Default for DesignFlowOptions {
    fn default() -> Self {
        let sim = SimConfig {
            avatar: true,
            steps: 110,
            spacing_mm: 30.0,
            substeps: 2,
            iterations: 8,
            ..SimConfig::default()
        };
        Self {
            max_iterations: 2,
            sim,
            frame_stride: 0,
        }
    }
}

/// The parameter change that produced one iteration.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FitAdjustment {
    /// Ease change in millimetres applied relative to the previous best run.
    pub ease_delta_mm: f64,
    /// Length multiplier applied relative to the previous best run.
    pub length_multiplier: f64,
    /// New absolute ease after the change.
    pub ease_mm: f64,
    /// New absolute length multiplier after the change.
    pub length_scale: f64,
    /// Why the adjustment was chosen.
    pub reason: String,
}

/// One recorded try-on iteration.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FitIteration {
    /// Iteration index (0 is the baseline).
    pub iteration: usize,
    /// Short label.
    pub label: String,
    /// Ease used, in millimetres.
    pub ease_mm: f64,
    /// Length multiplier used.
    pub length_scale: f64,
    /// Nominal garment length after scaling, in millimetres (0 for sketches).
    pub length_mm: f64,
    /// Adjustment that produced this iteration (None for the baseline).
    pub adjustment: Option<FitAdjustment>,
    /// Fit measurements for this iteration.
    pub metrics: FitMetrics,
    /// Time spent building the pattern and running the simulation, in milliseconds.
    pub run_ms: f64,
    /// Whether this iteration was kept as the best.
    pub selected_as_best: bool,
}

/// Report for the full try-on loop.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FitReport {
    /// Pattern name of the selected iteration.
    pub pattern_name: String,
    /// Design summary or sketch source.
    pub design: String,
    /// Maximum automatic re-runs requested.
    pub max_iterations: usize,
    /// Every iteration in order.
    pub iterations: Vec<FitIteration>,
    /// Index of the selected iteration.
    pub best_iteration: usize,
    /// Fit score of the selected iteration.
    pub best_fit_score: f64,
    /// Whether the selected iteration passes the fit acceptance thresholds.
    pub best_fit_ok: bool,
    /// Simulation configuration summary used for the run.
    pub simulation: FitSimConfig,
    /// Explanation of which iteration was kept and why.
    pub decision: String,
    /// Total wall-clock time for the loop, in milliseconds.
    pub fitting_time_ms: f64,
    /// Total solver time across all evaluated iterations, in milliseconds.
    pub simulation_time_ms: f64,
}

/// Flat copy of the simulation settings recorded in the fit report.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FitSimConfig {
    /// Time steps per run.
    pub steps: usize,
    /// Mesh spacing in millimetres.
    pub spacing_mm: f64,
    /// Solver substeps.
    pub substeps: usize,
    /// Constraint iterations per substep.
    pub iterations: usize,
    /// Fabric preset.
    pub fabric: String,
    /// Avatar body size id.
    pub body_size: String,
    /// Avatar body pose id.
    pub body_pose: String,
    /// Avatar placement enabled.
    pub avatar: bool,
}

/// Output of the end-to-end try-on loop.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DesignFlowResult {
    /// Source draft fields (understanding and sewing plan).
    pub draft: DesignDraft,
    /// Selected validated pattern (with sewing applied).
    pub pattern: Pattern,
    /// Selected sewing plan.
    pub sewing_plan: SewingPlan,
    /// Simulation result for the selected pattern.
    pub result: SimulationResult,
    /// Iteration report.
    pub fit_report: FitReport,
    /// Wall-clock time for the whole pipeline including exports is added by callers; this is
    /// the fitting time in milliseconds.
    pub fitting_time_ms: f64,
}

fn summary_label(iteration: usize) -> String {
    if iteration == 0 {
        "baseline".to_owned()
    } else {
        format!("adjustment {iteration}")
    }
}

/// Apply ease (symmetric width change around X = 0) and a length scale (around Y = 0, or the
/// pattern's minimum Y when it starts near zero) to every piece, internal line, pleat, tack, and
/// point pin. The base pattern is not changed.
fn transform_pattern_ease(base: &Pattern, ease_mm: f64, length_scale: f64) -> Result<Pattern> {
    let mut pattern = base.clone();
    // Measure the total width of body pieces (front and back) and widen symmetrically around
    // X = 0, which keeps the front/back boundary at the avatar's side seams.
    let mut min_x = f64::INFINITY;
    let mut max_x = f64::NEG_INFINITY;
    let mut min_y = f64::INFINITY;
    let mut max_y = f64::NEG_INFINITY;
    for piece in &pattern.pieces {
        for p in piece.outline.flatten(0.5) {
            min_x = min_x.min(p.x);
            max_x = max_x.max(p.x);
            min_y = min_y.min(p.y);
            max_y = max_y.max(p.y);
        }
    }
    let width = (max_x - min_x).max(1.0);
    let height = (max_y - min_y).max(1.0);
    let width_factor = (width + ease_mm.max(-0.4 * width)) / width;
    let y_anchor = if min_y.abs() < 1.0 { min_y } else { 0.0 };
    let _ = height;
    let transform = |p: Vec2| {
        Vec2::new(
            p.x * width_factor,
            y_anchor + (p.y - y_anchor) * length_scale,
        )
    };
    let transform_path = |path: &mut crate::pattern::BezierPath| {
        path.start = transform(path.start);
        for segment in &mut path.segments {
            segment.geometry = match &segment.geometry {
                SegmentGeometry::Line { to } => SegmentGeometry::Line { to: transform(*to) },
                SegmentGeometry::Cubic { c1, c2, to } => SegmentGeometry::Cubic {
                    c1: transform(*c1),
                    c2: transform(*c2),
                    to: transform(*to),
                },
            };
        }
    };
    for piece in &mut pattern.pieces {
        transform_path(&mut piece.outline);
        for line in &mut piece.internal_lines {
            transform_path(&mut line.path);
        }
    }
    for pleat in &mut pattern.pleats {
        pleat.start = transform(pleat.start);
        pleat.end = transform(pleat.end);
        pleat.width_mm *= width_factor;
        pleat.depth_mm *= width_factor;
        if pleat.spacing_mm > 0.0 {
            pleat.spacing_mm *= width_factor;
        }
    }
    for pin in &mut pattern.pins {
        if let PinTarget::Point { at } = &mut pin.target {
            *at = transform(*at);
        }
    }
    for tack in &mut pattern.tacks {
        tack.at_a = transform(tack.at_a);
        match &mut tack.target {
            TackTarget::Point { at, .. } => *at = transform(*at),
            TackTarget::Line { start, end, .. } => {
                *start = transform(*start);
                *end = transform(*end);
            }
            // An edge or seam target follows its piece; the fit loop transforms piece outlines.
            TackTarget::Edge { .. } => {}
        }
    }
    let _: Vec<SewingRelation> = Vec::new();
    repair_and_validate(&mut pattern)?;
    pattern.validate()?;
    Ok(pattern)
}

fn choose_adjustment(
    metrics: &FitMetrics,
    ease_mm: f64,
    length_scale: f64,
    nominal_length_mm: f64,
) -> Option<FitAdjustment> {
    let mut ease_delta = 0.0f64;
    let mut length_multiplier = 1.0f64;
    let mut reasons: Vec<String> = Vec::new();
    if metrics.strain_mean > STRAIN_GOOD || metrics.body_penetration_count > 0 {
        let from_strain = metrics.strain_mean * 500.0;
        let from_penetration = metrics.body_penetration_max_mm * 1.5;
        let delta = from_strain.max(from_penetration).clamp(12.0, 60.0);
        ease_delta += delta;
        reasons.push(format!(
            "strain {:.1}% and {} body penetration particle(s) -> +{:.0} mm ease",
            metrics.strain_mean * 100.0,
            metrics.body_penetration_count,
            delta
        ));
    }
    if metrics.silhouette_coverage < COVERAGE_GOOD {
        length_multiplier *= 1.04;
        if ease_delta <= 0.0 {
            ease_delta += 8.0;
        }
        reasons.push(format!(
            "silhouette coverage {:.0}% below target -> +4% length and wider drape",
            metrics.silhouette_coverage * 100.0
        ));
    }
    if metrics.stitch_gap_max_mm > 8.0 && ease_delta <= 0.0 {
        ease_delta += 6.0;
        reasons.push(format!(
            "largest stitch gap {:.1} mm -> +6 mm ease",
            metrics.stitch_gap_max_mm
        ));
    }
    if ease_delta == 0.0 && length_multiplier == 1.0 {
        if metrics.fit_ok {
            // Baseline is within target: try a slightly closer fit and keep whichever scores
            // higher.
            if ease_mm > 12.0 {
                ease_delta = -8.0;
                reasons.push("baseline within target -> tried 8 mm less ease".to_owned());
            } else {
                length_multiplier = 1.02;
                reasons.push("baseline within target -> tried 2% more length".to_owned());
            }
        } else if metrics.cloth_collision_pair_count > 0 {
            ease_delta = 10.0;
            reasons.push(format!(
                "{} close same-piece pair(s) -> +10 mm ease",
                metrics.cloth_collision_pair_count
            ));
        } else {
            length_multiplier = 1.03;
            reasons.push("fit needed work -> tried 3% more length".to_owned());
        }
    }
    let new_ease = (ease_mm + ease_delta).clamp(0.0, 420.0);
    let new_length_scale = (length_scale * length_multiplier).clamp(0.75, 1.35);
    if (new_ease - ease_mm).abs() < 0.01 && (new_length_scale - length_scale).abs() < 0.001 {
        return None;
    }
    let mut reason = reasons.join("; ");
    if nominal_length_mm > 0.0 && (new_length_scale - length_scale).abs() > 0.001 {
        reason.push_str(&format!(
            " (nominal length {:.0} mm -> {:.0} mm)",
            nominal_length_mm * length_scale,
            nominal_length_mm * new_length_scale
        ));
    }
    Some(FitAdjustment {
        ease_delta_mm: new_ease - ease_mm,
        length_multiplier: new_length_scale / length_scale.max(1e-6),
        ease_mm: new_ease,
        length_scale: new_length_scale,
        reason,
    })
}

fn build_candidate(
    draft: &DesignDraft,
    ease_mm: f64,
    length_scale: f64,
) -> Result<(Pattern, SewingPlan, f64)> {
    if let Some(base_spec) = &draft.spec {
        let mut spec: GarmentSpec = base_spec.clone();
        spec.ease_mm = ease_mm;
        spec.length_scale = length_scale;
        let built = build_from_spec(&spec)?;
        let length_mm = built.spec.length_mm();
        let mut pattern = built.pattern;
        if !draft.pattern.name.trim().is_empty() {
            pattern.name = draft.pattern.name.clone();
        }
        Ok((pattern, built.sewing_plan, length_mm))
    } else {
        let pattern = transform_pattern_ease(&draft.pattern, ease_mm, length_scale)?;
        let plan = propose_sewing(&pattern);
        let mut pattern = pattern;
        apply_sewing_plan(&mut pattern, &plan)?;
        pattern.validate()?;
        Ok((pattern, plan, 0.0))
    }
}

fn effective_config(base: &SimConfig, spec: Option<&GarmentSpec>) -> SimConfig {
    let mut config = base.clone();
    config.avatar = true;
    if let Some(spec) = spec {
        config.apply_fabric(spec.fabric);
    }
    config
}

fn sim_config_summary(config: &SimConfig) -> FitSimConfig {
    FitSimConfig {
        steps: config.steps,
        spacing_mm: config.spacing_mm,
        substeps: config.substeps,
        iterations: config.iterations,
        fabric: config.fabric.as_str().to_owned(),
        body_size: config.body_size.as_str().to_owned(),
        body_pose: config.body_pose.as_str().to_owned(),
        avatar: config.avatar,
    }
}

/// Run the full try-on loop on a reviewed draft.
///
/// Baseline plus up to `options.max_iterations` automatic re-runs adjust ease and length based
/// on the measured critique. Every iteration is recorded and the best fit score is kept.
pub fn run_pipeline(draft: DesignDraft, options: &DesignFlowOptions) -> Result<DesignFlowResult> {
    let loop_start = Instant::now();
    let max_iterations = options.max_iterations.min(4);
    let config = effective_config(&options.sim, draft.spec.as_ref());
    config.validate()?;
    let nominal_length_mm = draft.spec.as_ref().map(|s| s.length_mm()).unwrap_or(0.0);
    let base_ease = draft.spec.as_ref().map(|s| s.ease_mm).unwrap_or(0.0);
    let base_length_scale = draft.spec.as_ref().map(|s| s.length_scale).unwrap_or(1.0);
    let design_label = draft.understanding.summary.clone();

    let mut iterations: Vec<FitIteration> = Vec::new();
    let mut best_ease = base_ease;
    let mut best_length_scale = base_length_scale;
    let mut simulation_time_ms = 0.0f64;

    // Baseline.
    let baseline_start = Instant::now();
    let (best_pattern0, _plan0, length0) = build_candidate(&draft, base_ease, base_length_scale)?;
    let sim_start = Instant::now();
    let result0 = simulate(&best_pattern0, &config)?;
    let sim_ms = sim_start.elapsed().as_secs_f64() * 1000.0;
    simulation_time_ms += sim_ms;
    let metrics0 = critique(&best_pattern0, &result0, &config);
    let run_ms = baseline_start.elapsed().as_secs_f64() * 1000.0;
    let mut best_pattern = best_pattern0;
    let mut best_result = result0;
    let mut best_score = metrics0.fit_score;
    let mut best_index = 0usize;
    iterations.push(FitIteration {
        iteration: 0,
        label: summary_label(0),
        ease_mm: base_ease,
        length_scale: base_length_scale,
        length_mm: length0,
        adjustment: None,
        metrics: metrics0,
        run_ms,
        selected_as_best: true,
    });

    let mut decision_notes: Vec<String> = Vec::new();
    for iteration_index in 1..=max_iterations {
        let best_metrics = iterations[best_index].metrics.clone();
        let Some(adjustment) = choose_adjustment(
            &best_metrics,
            best_ease,
            best_length_scale,
            nominal_length_mm,
        ) else {
            decision_notes.push(format!(
                "stopped before iteration {iteration_index}: no further adjustment available"
            ));
            break;
        };
        let candidate_ease = adjustment.ease_mm;
        let candidate_length_scale = adjustment.length_scale;
        let iter_start = Instant::now();
        let built = match build_candidate(&draft, candidate_ease, candidate_length_scale) {
            Ok(value) => value,
            Err(err) => {
                decision_notes.push(format!(
                    "iteration {iteration_index} skipped: candidate build failed ({err})"
                ));
                break;
            }
        };
        let (pattern, _plan, length_mm) = built;
        let sim_start = Instant::now();
        let result = simulate(&pattern, &config)?;
        let sim_ms = sim_start.elapsed().as_secs_f64() * 1000.0;
        simulation_time_ms += sim_ms;
        let metrics = critique(&pattern, &result, &config);
        let run_ms = iter_start.elapsed().as_secs_f64() * 1000.0;
        let score = metrics.fit_score;
        let improved = score > best_score + 0.001;
        if improved {
            for previous in &mut iterations {
                previous.selected_as_best = false;
            }
            best_score = score;
            best_index = iterations.len();
            best_pattern = pattern;
            best_result = result;
            best_ease = candidate_ease;
            best_length_scale = candidate_length_scale;
            decision_notes.push(format!(
                "iteration {iteration_index} kept: score {:.2} (previous best {:.2})",
                score,
                iterations
                    .last()
                    .map(|i| i.metrics.fit_score)
                    .unwrap_or(f64::NAN)
            ));
        } else {
            decision_notes.push(format!(
                "iteration {iteration_index} rejected: score {:.2} did not beat best {:.2}",
                score, best_score
            ));
        }
        iterations.push(FitIteration {
            iteration: iteration_index,
            label: summary_label(iteration_index),
            ease_mm: candidate_ease,
            length_scale: candidate_length_scale,
            length_mm,
            adjustment: Some(adjustment),
            metrics,
            run_ms,
            selected_as_best: false,
        });
        if improved {
            let last = iterations.last_mut().unwrap();
            last.selected_as_best = true;
        }
        if iterations
            .last()
            .is_some_and(|iter| iter.metrics.fit_ok && iter.selected_as_best)
        {
            decision_notes.push(format!(
                "iteration {iteration_index} passed all fit checks; stopped early"
            ));
            break;
        }
    }

    let best_plan = propose_sewing(&best_pattern);
    let _ = apply_sewing_plan(&mut best_pattern, &best_plan);

    if options.frame_stride > 0 {
        let frames = simulate_with_frames(&best_pattern, &config, options.frame_stride, |_| {})?;
        best_result = frames;
    }
    let fitting_time_ms = loop_start.elapsed().as_secs_f64() * 1000.0;
    let decision = if decision_notes.is_empty() {
        format!("kept baseline iteration 0 (score {:.2})", best_score)
    } else {
        decision_notes.join("; ")
    };
    let best_fit_ok = iterations
        .get(best_index)
        .map(|i| i.metrics.fit_ok)
        .unwrap_or(false);
    let report = FitReport {
        pattern_name: best_pattern.name.clone(),
        design: design_label,
        max_iterations,
        iterations,
        best_iteration: best_index,
        best_fit_score: best_score,
        best_fit_ok,
        simulation: sim_config_summary(&config),
        decision,
        fitting_time_ms,
        simulation_time_ms,
    };
    let mut draft = draft;
    draft.pattern = best_pattern.clone();
    draft.sewing_plan = best_plan.clone();
    let result = DesignFlowResult {
        draft,
        pattern: best_pattern,
        sewing_plan: best_plan,
        result: best_result,
        fit_report: report,
        fitting_time_ms,
    };
    if result.result.pattern_name.is_empty() {
        return Err(MuslinError::Simulation(
            "pipeline produced an empty simulation result".to_owned(),
        ));
    }
    Ok(result)
}

/// Run the automatic fit resize loop on an existing pattern.
///
/// The baseline pattern is simulated on the avatar and critiqued with [`critique`]. Up to
/// `options.max_iterations` candidates widen the pattern (ease) and scale its length; each
/// candidate is simulated and critiqued the same way. The highest fit score is kept (ties keep
/// the earlier run) and returned with every iteration. The input pattern is not changed.
pub fn auto_fit_pattern(pattern: &Pattern, options: &AutoFitOptions) -> Result<AutoFitResult> {
    pattern.validate()?;
    let loop_start = Instant::now();
    let max_iterations = options.max_iterations.min(4);
    let mut config = options.sim.clone();
    config.avatar = true;
    config.validate()?;
    let design_label = format!("Auto-fit on '{}'", pattern.name);

    let mut iterations: Vec<FitIteration> = Vec::new();
    let mut simulation_time_ms = 0.0f64;

    let baseline_start = Instant::now();
    let best_pattern0 = transform_pattern_ease(pattern, 0.0, 1.0)?;
    let sim_start = Instant::now();
    let result0 = simulate(&best_pattern0, &config)?;
    simulation_time_ms += sim_start.elapsed().as_secs_f64() * 1000.0;
    let metrics0 = critique(&best_pattern0, &result0, &config);
    let run_ms = baseline_start.elapsed().as_secs_f64() * 1000.0;
    let mut best_pattern = best_pattern0;
    let mut best_result = result0;
    let mut best_score = metrics0.fit_score;
    let mut best_index = 0usize;
    let mut best_ease = 0.0f64;
    let mut best_length_scale = 1.0f64;
    iterations.push(FitIteration {
        iteration: 0,
        label: summary_label(0),
        ease_mm: 0.0,
        length_scale: 1.0,
        length_mm: 0.0,
        adjustment: None,
        metrics: metrics0,
        run_ms,
        selected_as_best: true,
    });

    let mut decision_notes: Vec<String> = Vec::new();
    for iteration_index in 1..=max_iterations {
        let best_metrics = iterations[best_index].metrics.clone();
        let Some(adjustment) = choose_adjustment(&best_metrics, best_ease, best_length_scale, 0.0)
        else {
            decision_notes.push(format!(
                "stopped before iteration {iteration_index}: no further adjustment available"
            ));
            break;
        };
        let candidate_ease = adjustment.ease_mm;
        let candidate_length_scale = adjustment.length_scale;
        let iter_start = Instant::now();
        let candidate =
            match transform_pattern_ease(pattern, candidate_ease, candidate_length_scale) {
                Ok(value) => value,
                Err(err) => {
                    decision_notes.push(format!(
                        "iteration {iteration_index} skipped: candidate build failed ({err})"
                    ));
                    break;
                }
            };
        let sim_start = Instant::now();
        let result = simulate(&candidate, &config)?;
        simulation_time_ms += sim_start.elapsed().as_secs_f64() * 1000.0;
        let metrics = critique(&candidate, &result, &config);
        let run_ms = iter_start.elapsed().as_secs_f64() * 1000.0;
        let score = metrics.fit_score;
        let improved = score > best_score + 0.001;
        let previous_best = best_score;
        if improved {
            for previous in &mut iterations {
                previous.selected_as_best = false;
            }
            best_score = score;
            best_index = iterations.len();
            best_pattern = candidate;
            best_result = result;
            best_ease = candidate_ease;
            best_length_scale = candidate_length_scale;
            decision_notes.push(format!(
                "iteration {iteration_index} kept: score {:.2} (previous best {:.2})",
                score, previous_best
            ));
        } else {
            decision_notes.push(format!(
                "iteration {iteration_index} rejected: score {:.2} did not beat best {:.2}",
                score, previous_best
            ));
        }
        iterations.push(FitIteration {
            iteration: iteration_index,
            label: summary_label(iteration_index),
            ease_mm: candidate_ease,
            length_scale: candidate_length_scale,
            length_mm: 0.0,
            adjustment: Some(adjustment),
            metrics,
            run_ms,
            selected_as_best: improved,
        });
        if iterations
            .last()
            .is_some_and(|iter| iter.metrics.fit_ok && iter.selected_as_best)
        {
            decision_notes.push(format!(
                "iteration {iteration_index} passed all fit checks; stopped early"
            ));
            break;
        }
    }

    let fitting_time_ms = loop_start.elapsed().as_secs_f64() * 1000.0;
    let decision = if decision_notes.is_empty() {
        format!("kept baseline iteration 0 (score {:.2})", best_score)
    } else {
        decision_notes.join("; ")
    };
    let best_fit_ok = iterations
        .get(best_index)
        .map(|iter| iter.metrics.fit_ok)
        .unwrap_or(false);
    let report = FitReport {
        pattern_name: best_pattern.name.clone(),
        design: design_label,
        max_iterations,
        iterations,
        best_iteration: best_index,
        best_fit_score: best_score,
        best_fit_ok,
        simulation: sim_config_summary(&config),
        decision,
        fitting_time_ms,
        simulation_time_ms,
    };
    Ok(AutoFitResult {
        pattern: best_pattern,
        result: best_result,
        fit_report: report,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::templates::{create_pattern, TemplateKind};

    #[test]
    fn auto_fit_loop_reports_iterations_and_keeps_best() {
        let pattern = create_pattern(TemplateKind::Tshirt, None);
        let before = pattern.clone();
        let options = AutoFitOptions {
            max_iterations: 1,
            sim: SimConfig {
                avatar: true,
                steps: 8,
                spacing_mm: 90.0,
                substeps: 1,
                iterations: 4,
                ..SimConfig::default()
            },
        };
        let outcome = auto_fit_pattern(&pattern, &options).unwrap();
        assert_eq!(pattern, before);
        assert!(outcome.fit_report.best_iteration < outcome.fit_report.iterations.len());
        assert_eq!(
            outcome
                .fit_report
                .iterations
                .iter()
                .filter(|iteration| iteration.selected_as_best)
                .count(),
            1
        );
        assert_eq!(outcome.pattern.pieces.len(), 4);
        assert_eq!(outcome.result.pattern_name, outcome.pattern.name);

        let mut flat = options.clone();
        flat.sim.avatar = false;
        flat.max_iterations = 0;
        let flat_outcome = auto_fit_pattern(&pattern, &flat).unwrap();
        assert!(flat_outcome.result.config.avatar);
    }
}
