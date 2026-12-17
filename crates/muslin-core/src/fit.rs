//! Fit critique for a simulation result.
//!
//! Measures deterministic, explainable numbers from the final cloth state: cloth strain, body
//! penetration and gap, cloth self-collision pairs, seam stitch gap, and silhouette coverage.
//! The numbers drive the automatic try-on iteration in [`crate::pipeline`].

use crate::avatar::{mannequin_for, BodyPose, BodyPrimitive, BodySize};
use crate::math::{Vec2, Vec3};
use crate::pattern::Pattern;
use crate::sim::SimulationResult;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;

/// Deterministic fit measurements for one simulation run.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FitMetrics {
    /// Mean relative stretch error (cloth strain) over stretch constraints.
    pub strain_mean: f64,
    /// Maximum relative stretch error (worst local strain).
    pub strain_max: f64,
    /// Mean stitch gap at seams, in millimetres.
    pub stitch_gap_mean_mm: f64,
    /// Maximum stitch gap at seams, in millimetres.
    pub stitch_gap_max_mm: f64,
    /// Number of cloth particles inside the avatar body.
    pub body_penetration_count: usize,
    /// Share of cloth particles inside the avatar body, 0..1.
    pub body_penetration_ratio: f64,
    /// Deepest body penetration, in millimetres.
    pub body_penetration_max_mm: f64,
    /// Mean distance from cloth particles to the body surface, in millimetres.
    pub body_gap_mean_mm: f64,
    /// Smallest non-negative distance from cloth particles to the body surface, in millimetres.
    pub body_gap_min_mm: f64,
    /// Number of same-piece particle pairs that are close in space but far apart in the flat
    /// pattern, a proxy for cloth self-collision or fold interpenetration.
    pub cloth_collision_pair_count: usize,
    /// Cloth particles in ground contact at the end.
    pub ground_contact_particle_count: usize,
    /// Share of the avatar silhouette inside the garment's bounding box covered by cloth, 0..1.
    pub silhouette_coverage: f64,
    /// Cloth particle count.
    pub particle_count: usize,
    /// Cloth triangle count.
    pub triangle_count: usize,
    /// Single scalar fit score in 0..100 (higher is better).
    pub fit_score: f64,
    /// True when the run is within the acceptance thresholds.
    pub fit_ok: bool,
    /// Human-readable notes on what drove the score.
    pub notes: Vec<String>,
}

/// Analysis threshold for silhouette coverage.
pub const COVERAGE_GOOD: f64 = 0.80;
/// Analysis threshold for mean strain.
pub const STRAIN_GOOD: f64 = 0.02;
/// Analysis threshold for maximum stitch gap in millimetres.
pub const STITCH_GAP_GOOD_MM: f64 = 8.0;

fn closest_point_on_segment(p: Vec3, a: Vec3, b: Vec3) -> Vec3 {
    let ab = b - a;
    let len_sq = ab.length_sq();
    if len_sq <= 1e-18 {
        return a;
    }
    let t = ((p - a).dot(ab) / len_sq).clamp(0.0, 1.0);
    a + ab * t
}

/// Signed distance to a body primitive: negative inside, positive outside, in metres.
fn signed_distance(primitive: &BodyPrimitive, point: Vec3) -> f64 {
    match primitive {
        BodyPrimitive::Ellipsoid { center, radii } => {
            let q = Vec3::new(
                (point.x - center.x) / radii.x,
                (point.y - center.y) / radii.y,
                (point.z - center.z) / radii.z,
            );
            let len = q.length();
            let min_r = radii.x.min(radii.y).min(radii.z);
            if len <= 1e-9 {
                return -min_r;
            }
            (len - 1.0) * min_r
        }
        BodyPrimitive::Capsule { a, b, radius } => {
            let closest = closest_point_on_segment(point, *a, *b);
            point.distance(closest) - *radius
        }
    }
}

fn inside_any(body: &[BodyPrimitive], point: Vec3) -> bool {
    body.iter()
        .any(|primitive| signed_distance(primitive, point) < 0.0)
}

fn body_signed_distance(body: &[BodyPrimitive], point: Vec3) -> f64 {
    let mut best = f64::INFINITY;
    for primitive in body {
        let d = signed_distance(primitive, point);
        if d < best {
            best = d;
        }
    }
    best
}

/// Count same-piece particle pairs that are close in 3D after folding but far apart in the flat
/// pattern. This avoids counting adjacent particles or sewn seams.
fn collision_pair_count(result: &SimulationResult) -> usize {
    let positions = &result.positions_m;
    let n = positions.len();
    if n == 0 {
        return 0;
    }
    let threshold = (result.config.thickness_mm * 0.55 / 1000.0).max(0.00025);
    let cell = threshold.max(0.0005);
    let mut piece_of = vec![usize::MAX; n];
    for (piece_index, region) in result.pieces.iter().enumerate() {
        let [start, end] = region.particle_range;
        for slot in piece_of.iter_mut().take(end.min(n)).skip(start) {
            *slot = piece_index;
        }
    }
    let has_pattern = result.pattern_positions_mm.len() == n;
    let far_apart_flat = |i: usize, j: usize| -> bool {
        if !has_pattern {
            return true;
        }
        let a = result.pattern_positions_mm[i];
        let b = result.pattern_positions_mm[j];
        a.distance(b) > 65.0
    };
    let mut grid: HashMap<(i64, i64, i64), Vec<usize>> = HashMap::new();
    let key = |p: Vec3| -> (i64, i64, i64) {
        (
            (p.x / cell).floor() as i64,
            (p.y / cell).floor() as i64,
            (p.z / cell).floor() as i64,
        )
    };
    let mut count = 0usize;
    for i in 0..n {
        let p = positions[i];
        let (cx, cy, cz) = key(p);
        for dx in -1..=1 {
            for dy in -1..=1 {
                for dz in -1..=1 {
                    if let Some(bucket) = grid.get(&(cx + dx, cy + dy, cz + dz)) {
                        for &j in bucket {
                            if piece_of[i] != piece_of[j] {
                                continue;
                            }
                            // Only count pairs listed once (i > j).
                            if i <= j {
                                continue;
                            }
                            let d = p.distance(positions[j]);
                            if d < threshold && far_apart_flat(i, j) {
                                count += 1;
                            }
                        }
                    }
                }
            }
        }
        grid.entry((cx, cy, cz)).or_default().push(i);
    }
    count
}

fn silhouette_coverage(
    body: &[BodyPrimitive],
    positions: &[Vec3],
    bounds_min: Vec3,
    bounds_max: Vec3,
) -> f64 {
    // Sample the avatar silhouette on the z=0 plane inside the garment's bounding box.
    let step = 0.018;
    let x0 = bounds_min.x - 0.06;
    let x1 = bounds_max.x + 0.06;
    let y0 = bounds_min.y - 0.03;
    let y1 = bounds_max.y + 0.03;
    if x1 <= x0 || y1 <= y0 || positions.is_empty() {
        return 0.0;
    }
    let nx = (((x1 - x0) / step).ceil() as usize).clamp(1, 120);
    let ny = (((y1 - y0) / step).ceil() as usize).clamp(1, 160);
    // Coarse spatial hash of cloth particles in XY.
    let cell = 0.08;
    let mut grid: HashMap<(i64, i64), Vec<usize>> = HashMap::new();
    for (index, p) in positions.iter().enumerate() {
        let key = ((p.x / cell).floor() as i64, (p.y / cell).floor() as i64);
        grid.entry(key).or_default().push(index);
    }
    let reach = 0.065_f64;
    let mut total = 0usize;
    let mut covered = 0usize;
    for ix in 0..nx {
        let x = x0 + (ix as f64 + 0.5) * (x1 - x0) / nx as f64;
        for iy in 0..ny {
            let y = y0 + (iy as f64 + 0.5) * (y1 - y0) / ny as f64;
            if !inside_any(body, Vec3::new(x, y, 0.0)) {
                continue;
            }
            total += 1;
            let cx = (x / cell).floor() as i64;
            let cy = (y / cell).floor() as i64;
            let mut found = false;
            'search: for dx in -1..=1 {
                for dy in -1..=1 {
                    if let Some(bucket) = grid.get(&(cx + dx, cy + dy)) {
                        for &index in bucket {
                            let p = positions[index];
                            let d2 = (p.x - x) * (p.x - x) + (p.y - y) * (p.y - y);
                            if d2 <= reach * reach {
                                found = true;
                                break 'search;
                            }
                        }
                    }
                }
            }
            if found {
                covered += 1;
            }
        }
    }
    if total == 0 {
        0.0
    } else {
        covered as f64 / total as f64
    }
}

/// Compute fit metrics for a simulation result on its avatar.
pub fn critique(
    _pattern: &Pattern,
    result: &SimulationResult,
    config: &crate::sim::SimConfig,
) -> FitMetrics {
    let n = result.positions_m.len();
    let summary = &result.summary;
    let body_size: BodySize = config.body_size;
    let body_pose: BodyPose = config.body_pose;
    let body = mannequin_for(body_size, body_pose);
    let mut penetration_count = 0usize;
    let mut penetration_max = 0.0f64;
    let mut gap_sum = 0.0f64;
    let mut gap_min = f64::INFINITY;
    let mut body_used = config.avatar;
    if body_used {
        for p in &result.positions_m {
            let d = body_signed_distance(&body, *p);
            if d < 0.0 {
                penetration_count += 1;
                penetration_max = penetration_max.max(-d);
            } else {
                gap_sum += d;
                gap_min = gap_min.min(d);
            }
        }
    } else {
        body_used = false;
    }
    let penetration_ratio = if n == 0 {
        0.0
    } else {
        penetration_count as f64 / n as f64
    };
    let non_penetrating = n.saturating_sub(penetration_count);
    let body_gap_mean_mm = if body_used && non_penetrating > 0 {
        (gap_sum / non_penetrating as f64) * 1000.0
    } else {
        0.0
    };
    let body_gap_min_mm = if body_used && gap_min.is_finite() {
        gap_min.max(0.0) * 1000.0
    } else {
        0.0
    };
    let collisions = collision_pair_count(result);
    let coverage = if body_used {
        silhouette_coverage(
            &body,
            &result.positions_m,
            summary.bounds_min_m,
            summary.bounds_max_m,
        )
    } else {
        0.0
    };

    let strain_mean = summary.stretch_error_mean_ratio;
    let strain_max = summary.stretch_error_max_ratio;
    let mut score = 100.0f64;
    score -= (strain_mean * 500.0).min(30.0);
    score -= (strain_max * 100.0).min(15.0);
    score -= (penetration_ratio * 100.0 * 0.6).min(30.0);
    score -= (penetration_max * 1000.0 * 0.25).min(10.0);
    if body_used {
        score -= ((1.0 - coverage).max(0.0) * 30.0).min(30.0);
    }
    score -= (summary.stitch_gap_max_mm.max(0.0) * 0.2).min(10.0);
    score -= (collisions as f64 * 0.1).min(10.0);
    let fit_score = score.clamp(0.0, 100.0);

    let mut notes = Vec::new();
    if strain_mean > STRAIN_GOOD {
        notes.push(format!(
            "mean cloth strain {:.1}% is above the {:.0}% target",
            strain_mean * 100.0,
            STRAIN_GOOD * 100.0
        ));
    }
    if penetration_count > 0 {
        notes.push(format!(
            "{penetration_count} cloth particles ({:.1}%) sit inside the avatar by up to {:.1} mm",
            penetration_ratio * 100.0,
            penetration_max * 1000.0
        ));
    }
    if body_used && coverage < COVERAGE_GOOD {
        notes.push(format!(
            "silhouette coverage {:.0}% is below the {:.0}% target",
            coverage * 100.0,
            COVERAGE_GOOD * 100.0
        ));
    }
    if summary.stitch_gap_max_mm > STITCH_GAP_GOOD_MM {
        notes.push(format!(
            "largest seam stitch gap {:.1} mm exceeds the {:.0} mm target",
            summary.stitch_gap_max_mm, STITCH_GAP_GOOD_MM
        ));
    }
    if collisions > 0 {
        notes.push(format!(
            "{collisions} close same-piece particle pairs (possible fold interpenetration)"
        ));
    }
    if notes.is_empty() {
        notes.push("all measured fit checks are within target".to_owned());
    }

    let allowed_penetration = (n / 200).max(2);
    let fit_ok = penetration_count <= allowed_penetration
        && (strain_mean <= STRAIN_GOOD || !config.avatar)
        && (!config.avatar || coverage >= COVERAGE_GOOD)
        && summary.stitch_gap_max_mm <= STITCH_GAP_GOOD_MM;

    FitMetrics {
        strain_mean,
        strain_max,
        stitch_gap_mean_mm: summary.stitch_gap_mean_mm,
        stitch_gap_max_mm: summary.stitch_gap_max_mm,
        body_penetration_count: penetration_count,
        body_penetration_ratio: penetration_ratio,
        body_penetration_max_mm: penetration_max * 1000.0,
        body_gap_mean_mm,
        body_gap_min_mm,
        cloth_collision_pair_count: collisions,
        ground_contact_particle_count: summary.ground_contact_particle_count,
        silhouette_coverage: coverage,
        particle_count: summary.particle_count,
        triangle_count: summary.triangle_count,
        fit_score,
        fit_ok,
        notes,
    }
}

/// Format fit metrics as short text lines for CLI output.
pub fn fit_lines(metrics: &FitMetrics) -> Vec<String> {
    let mut lines = vec![
        format!(
            "Fit score {:.1}/100 ({}), strain mean {:.2}% max {:.2}%, body penetration {} ({:.2}%, max {:.2} mm), gap mean {:.1} mm min {:.1} mm, collisions {}, silhouette coverage {:.0}%, stitch gap max {:.2} mm",
            metrics.fit_score,
            if metrics.fit_ok { "ok" } else { "needs work" },
            metrics.strain_mean * 100.0,
            metrics.strain_max * 100.0,
            metrics.body_penetration_count,
            metrics.body_penetration_ratio * 100.0,
            metrics.body_penetration_max_mm,
            metrics.body_gap_mean_mm,
            metrics.body_gap_min_mm,
            metrics.cloth_collision_pair_count,
            metrics.silhouette_coverage * 100.0,
            metrics.stitch_gap_max_mm
        ),
    ];
    for note in &metrics.notes {
        lines.push(format!("  note: {note}"));
    }
    lines
}

/// Convert a pattern point in millimetres to metres (used by tests and reports).
pub fn mm_to_m(point: Vec2) -> Vec3 {
    Vec3::new(point.x / 1000.0, point.y / 1000.0, 0.0)
}
