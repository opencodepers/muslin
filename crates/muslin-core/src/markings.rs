//! Pattern notches and seam allowance.
//!
//! Seam allowance rules live on the pattern document (`Pattern::seam_allowances`): a rule
//! with `segment = None` sets the piece default, a rule with `segment = Some(id)` overrides
//! one outline edge. Notches sit on an outline segment at a parameter `t` measured by arc
//! length. The same functions feed the 2D editor, SVG/DXF export, and the cloth mesher so the
//! sewn simulation uses the allowance outline.

use crate::error::{MuslinError, Result};
use crate::geom2d::{polyline_length, sample_polyline};
use crate::math::Vec2;
use crate::pattern::{
    BezierPath, Notch, NotchKind, Pattern, PatternPiece, SeamAllowanceRule, SegmentGeometry,
};
use serde::{Deserialize, Serialize};
use std::fmt::Write as _;
use std::path::Path;

/// Largest supported seam allowance or notch depth in millimetres.
pub const MAX_MARKING_MM: f64 = 100.0;
/// Default notch depth in millimetres.
pub const DEFAULT_NOTCH_DEPTH_MM: f64 = 8.0;

fn signed_ring_area(points: &[Vec2]) -> f64 {
    let n = points.len();
    let mut sum = 0.0;
    for i in 0..n {
        let a = points[i];
        let b = points[(i + 1) % n];
        sum += a.x * b.y - b.x * a.y;
    }
    sum * 0.5
}

/// Outward unit normal of an edge direction for a ring with the given signed area.
fn outward_normal(direction: Vec2, ccw: bool) -> Vec2 {
    let n = Vec2::new(direction.y, -direction.x);
    if ccw {
        n
    } else {
        n * -1.0
    }
}

fn inward_normal(direction: Vec2, ccw: bool) -> Vec2 {
    outward_normal(direction, ccw) * -1.0
}

/// Find the intersection of two lines through `p` with direction `dp` and `q` with direction
/// `dq`. Returns `None` when the lines are nearly parallel or the intersection is far away.
fn line_intersection(
    p: Vec2,
    dp: Vec2,
    q: Vec2,
    dq: Vec2,
    corner: Vec2,
    limit: f64,
) -> Option<Vec2> {
    let denom = dp.x * dq.y - dp.y * dq.x;
    if denom.abs() <= 1e-9 {
        return None;
    }
    let diff = q - p;
    let t = (diff.x * dq.y - diff.y * dq.x) / denom;
    let hit = p + dp * t;
    if !hit.is_finite() || hit.distance(corner) > limit {
        return None;
    }
    Some(hit)
}

fn segment_dense(piece: &PatternPiece, tolerance: f64) -> Result<Vec<Vec<Vec2>>> {
    let mut out = Vec::with_capacity(piece.outline.segments.len());
    for (index, segment) in piece.outline.segments.iter().enumerate() {
        let start = piece.outline.segment_start(index).ok_or_else(|| {
            MuslinError::InvalidPattern(format!(
                "piece '{}': missing start point for segment '{}'",
                piece.id, segment.id
            ))
        })?;
        let mut dense = vec![start];
        dense.extend(BezierPath::flatten_segment(
            start,
            &segment.geometry,
            tolerance,
        ));
        out.push(dense);
    }
    Ok(out)
}

/// Offset outline of one piece: per-segment dense offset polylines plus the closed ring.
#[derive(Clone, Debug, PartialEq)]
pub struct OffsetOutline {
    /// Offset dense polyline for each outline segment, including start and end points.
    pub segments: Vec<Vec<Vec2>>,
    /// Closed offset ring (first point repeated at the end) for drawing and export.
    pub ring: Vec<Vec2>,
    /// True when at least one segment has a positive allowance.
    pub has_offset: bool,
}

/// Compute the piece outline offset outward by the per-segment seam allowance.
///
/// Corners use a miter join between adjacent offset edges with a miter limit of three times
/// the larger adjacent allowance. Nearly parallel or very sharp corners fall back to a bridge
/// between the two offset endpoints so the ring never folds over.
pub fn offset_piece_outline(
    piece: &PatternPiece,
    allowances: &[f64],
    tolerance: f64,
) -> Result<OffsetOutline> {
    let dense = segment_dense(piece, tolerance)?;
    let segment_count = dense.len();
    if allowances.len() != segment_count {
        return Err(MuslinError::InvalidPattern(format!(
            "piece '{}': seam allowance count does not match outline segments",
            piece.id
        )));
    }
    if segment_count == 0 {
        return Ok(OffsetOutline {
            segments: Vec::new(),
            ring: Vec::new(),
            has_offset: false,
        });
    }
    // Ring orientation from the flattened outline.
    let mut ring_orig: Vec<Vec2> = Vec::new();
    for points in &dense {
        if points.len() > 1 {
            ring_orig.extend_from_slice(&points[..points.len() - 1]);
        }
    }
    let ccw = signed_ring_area(&ring_orig) >= 0.0;
    let has_offset = allowances.iter().any(|&a| a > 0.0);
    if !has_offset {
        let mut ring = ring_orig;
        if let Some(first) = ring.first().copied() {
            ring.push(first);
        }
        return Ok(OffsetOutline {
            segments: dense,
            ring,
            has_offset: false,
        });
    }

    // Offset each segment independently by its own allowance.
    let mut offset_segments: Vec<Vec<Vec2>> = Vec::with_capacity(segment_count);
    for (index, points) in dense.iter().enumerate() {
        let allow = allowances[index];
        if allow <= 0.0 || points.len() < 2 {
            offset_segments.push(points.clone());
            continue;
        }
        let edge_count = points.len() - 1;
        let mut edge_normals = Vec::with_capacity(edge_count);
        for k in 0..edge_count {
            let dir = points[k + 1] - points[k];
            let len = dir.length();
            if len <= 1e-9 {
                edge_normals.push(Vec2::zero());
            } else {
                edge_normals.push(outward_normal(dir * (1.0 / len), ccw));
            }
        }
        let mut offset = Vec::with_capacity(points.len());
        for k in 0..points.len() {
            let normal = if k == 0 {
                edge_normals[0]
            } else if k == edge_count {
                edge_normals[edge_count - 1]
            } else {
                let n0 = edge_normals[k - 1];
                let n1 = edge_normals[k];
                let sum = n0 + n1;
                let len = sum.length();
                if len <= 1e-9 {
                    n0
                } else {
                    let miter = sum * (1.0 / len);
                    let cos_half = miter.dot(n0).max(0.35);
                    miter * (1.0 / cos_half)
                }
            };
            offset.push(points[k] + normal * allow);
        }
        offset_segments.push(offset);
    }

    // Miter-join adjacent offset segments at each original corner.
    for i in 0..segment_count {
        let j = (i + 1) % segment_count;
        let end_dir = dense[i][dense[i].len() - 1] - dense[i][dense[i].len() - 2];
        let start_dir = dense[j][1] - dense[j][0];
        let end_p = *offset_segments[i].last().unwrap_or(&Vec2::zero());
        let start_p = *offset_segments[j].first().unwrap_or(&Vec2::zero());
        let corner = *dense[i].last().unwrap_or(&Vec2::zero());
        let limit = 3.0 * allowances[i].max(allowances[j]).max(1e-6) + 1e-6;
        if end_dir.length() > 1e-9 && start_dir.length() > 1e-9 {
            let e_len = end_dir.length();
            let s_len = start_dir.length();
            if let Some(hit) = line_intersection(
                end_p,
                end_dir * (1.0 / e_len),
                start_p,
                start_dir * (1.0 / s_len),
                corner,
                limit,
            ) {
                if let Some(last) = offset_segments[i].last_mut() {
                    *last = hit;
                }
                if let Some(first) = offset_segments[j].first_mut() {
                    *first = hit;
                }
            }
        }
    }

    let mut ring: Vec<Vec2> = Vec::new();
    for points in &offset_segments {
        if points.len() > 1 {
            ring.extend_from_slice(&points[..points.len() - 1]);
        }
    }
    if let Some(first) = ring.first().copied() {
        ring.push(first);
    }
    Ok(OffsetOutline {
        segments: offset_segments,
        ring,
        has_offset,
    })
}

/// Effective seam allowance for every outline segment of a piece, in outline order.
pub fn effective_allowances(pattern: &Pattern, piece: &PatternPiece) -> Vec<f64> {
    let piece_default = pattern
        .seam_allowances
        .iter()
        .find(|rule| rule.piece == piece.id && rule.segment.is_none())
        .map(|rule| rule.allow_mm)
        .unwrap_or(0.0);
    piece
        .outline
        .segments
        .iter()
        .map(|segment| {
            pattern
                .seam_allowances
                .iter()
                .find(|rule| {
                    rule.piece == piece.id && rule.segment.as_deref() == Some(segment.id.as_str())
                })
                .map(|rule| rule.allow_mm)
                .unwrap_or(piece_default)
        })
        .collect()
}

/// Allowance for a piece without a segment override.
pub fn piece_allowance(pattern: &Pattern, piece_id: &str) -> f64 {
    pattern
        .seam_allowances
        .iter()
        .find(|rule| rule.piece == piece_id && rule.segment.is_none())
        .map(|rule| rule.allow_mm)
        .unwrap_or(0.0)
}

/// Allowance for one outline segment.
pub fn segment_allowance(pattern: &Pattern, piece_id: &str, segment_id: &str) -> f64 {
    let piece_default = piece_allowance(pattern, piece_id);
    pattern
        .seam_allowances
        .iter()
        .find(|rule| rule.piece == piece_id && rule.segment.as_deref() == Some(segment_id))
        .map(|rule| rule.allow_mm)
        .unwrap_or(piece_default)
}

fn validate_allowance(piece_id: &str, mm: f64) -> Result<()> {
    if !mm.is_finite() || !(0.0..=MAX_MARKING_MM).contains(&mm) {
        return Err(MuslinError::InvalidPattern(format!(
            "piece '{piece_id}': seam allowance must be a finite number in [0, {MAX_MARKING_MM}] millimetres"
        )));
    }
    Ok(())
}

/// Set the per-piece seam allowance in millimetres. Zero removes the rule.
pub fn set_piece_seam_allowance(pattern: &mut Pattern, piece_id: &str, mm: f64) -> Result<()> {
    if !pattern.pieces.iter().any(|piece| piece.id == piece_id) {
        return Err(MuslinError::InvalidPattern(format!(
            "piece '{piece_id}' not found"
        )));
    }
    validate_allowance(piece_id, mm)?;
    pattern
        .seam_allowances
        .retain(|rule| !(rule.piece == piece_id && rule.segment.is_none()));
    if mm > 0.0 {
        pattern.seam_allowances.push(SeamAllowanceRule {
            piece: piece_id.to_owned(),
            segment: None,
            allow_mm: mm,
        });
    }
    Ok(())
}

/// Set a per-edge seam allowance in millimetres. Zero removes the override.
pub fn set_edge_seam_allowance(
    pattern: &mut Pattern,
    piece_id: &str,
    segment_id: &str,
    mm: f64,
) -> Result<()> {
    let piece = pattern
        .pieces
        .iter()
        .find(|piece| piece.id == piece_id)
        .ok_or_else(|| MuslinError::InvalidPattern(format!("piece '{piece_id}' not found")))?;
    if piece.outline.segment_index(segment_id).is_none() {
        return Err(MuslinError::InvalidPattern(format!(
            "piece '{piece_id}' has no outline segment '{segment_id}'"
        )));
    }
    validate_allowance(piece_id, mm)?;
    pattern
        .seam_allowances
        .retain(|rule| !(rule.piece == piece_id && rule.segment.as_deref() == Some(segment_id)));
    if mm > 0.0 {
        pattern.seam_allowances.push(SeamAllowanceRule {
            piece: piece_id.to_owned(),
            segment: Some(segment_id.to_owned()),
            allow_mm: mm,
        });
    }
    Ok(())
}

fn validate_notch(
    pattern: &Pattern,
    piece_id: &str,
    segment_id: &str,
    t: f64,
    depth_mm: f64,
) -> Result<()> {
    let piece = pattern
        .pieces
        .iter()
        .find(|piece| piece.id == piece_id)
        .ok_or_else(|| MuslinError::InvalidPattern(format!("piece '{piece_id}' not found")))?;
    if piece.outline.segment_index(segment_id).is_none() {
        return Err(MuslinError::InvalidPattern(format!(
            "piece '{piece_id}' has no outline segment '{segment_id}'"
        )));
    }
    if !t.is_finite() || !(0.0..=1.0).contains(&t) {
        return Err(MuslinError::InvalidPattern(
            "notch position t must be a finite number in [0, 1]".to_owned(),
        ));
    }
    if !depth_mm.is_finite() || !(0.5..=MAX_MARKING_MM).contains(&depth_mm) {
        return Err(MuslinError::InvalidPattern(format!(
            "notch depth must be a finite number in [0.5, {MAX_MARKING_MM}] millimetres"
        )));
    }
    Ok(())
}

/// Add a notch mark to a pattern edge and return it.
#[allow(clippy::too_many_arguments)]
pub fn add_notch(
    pattern: &mut Pattern,
    piece_id: &str,
    segment_id: &str,
    t: f64,
    kind: NotchKind,
    depth_mm: f64,
    label: Option<String>,
    id: Option<String>,
) -> Result<Notch> {
    validate_notch(pattern, piece_id, segment_id, t, depth_mm)?;
    let mut next = pattern.notches.len() + 1;
    let notch_id = match id {
        Some(value) if !value.trim().is_empty() => {
            if pattern.notches.iter().any(|notch| notch.id == value) {
                return Err(MuslinError::InvalidPattern(format!(
                    "notch '{value}' already exists"
                )));
            }
            value
        }
        _ => loop {
            let candidate = format!("notch-{next}");
            if !pattern.notches.iter().any(|notch| notch.id == candidate) {
                break candidate;
            }
            next += 1;
        },
    };
    let label = label.filter(|text| !text.trim().is_empty());
    let notch = Notch {
        id: notch_id,
        piece: piece_id.to_owned(),
        segment: segment_id.to_owned(),
        t,
        kind,
        depth_mm,
        label,
    };
    pattern.notches.push(notch.clone());
    Ok(notch)
}

/// Change a notch's position, segment, depth, kind, or label.
#[allow(clippy::too_many_arguments)]
pub fn set_notch(
    pattern: &mut Pattern,
    notch_id: &str,
    segment_id: Option<&str>,
    t: Option<f64>,
    kind: Option<NotchKind>,
    depth_mm: Option<f64>,
    label: Option<Option<String>>,
) -> Result<Notch> {
    let index = pattern
        .notches
        .iter()
        .position(|notch| notch.id == notch_id)
        .ok_or_else(|| MuslinError::InvalidPattern(format!("notch '{notch_id}' not found")))?;
    let existing = pattern.notches[index].clone();
    let segment = segment_id.unwrap_or(&existing.segment).to_owned();
    let t = t.unwrap_or(existing.t);
    let depth = depth_mm.unwrap_or(existing.depth_mm);
    validate_notch(pattern, &existing.piece, &segment, t, depth)?;
    let updated = Notch {
        id: existing.id,
        piece: existing.piece,
        segment,
        t,
        kind: kind.unwrap_or(existing.kind),
        depth_mm: depth,
        label: label.unwrap_or(existing.label),
    };
    pattern.notches[index] = updated.clone();
    Ok(updated)
}

/// Remove a notch by id.
pub fn remove_notch(pattern: &mut Pattern, notch_id: &str) -> Result<Notch> {
    let index = pattern
        .notches
        .iter()
        .position(|notch| notch.id == notch_id)
        .ok_or_else(|| MuslinError::InvalidPattern(format!("notch '{notch_id}' not found")))?;
    Ok(pattern.notches.remove(index))
}

/// Validate notch ids, references, and seam allowance rules. Returns a message on failure.
pub fn validate_markings(pattern: &Pattern) -> std::result::Result<(), String> {
    let mut ids = std::collections::BTreeSet::new();
    for notch in &pattern.notches {
        if notch.id.trim().is_empty() {
            return Err("notch id must not be empty".to_owned());
        }
        if !ids.insert(notch.id.as_str()) {
            return Err(format!("duplicate notch id '{}'", notch.id));
        }
        let Some(piece) = pattern.pieces.iter().find(|piece| piece.id == notch.piece) else {
            return Err(format!(
                "notch '{}' references unknown piece '{}'",
                notch.id, notch.piece
            ));
        };
        if piece.outline.segment_index(&notch.segment).is_none() {
            return Err(format!(
                "notch '{}' references unknown segment '{}' on piece '{}'",
                notch.id, notch.segment, notch.piece
            ));
        }
        if !notch.t.is_finite() || !(0.0..=1.0).contains(&notch.t) {
            return Err(format!("notch '{}' position t must be in [0, 1]", notch.id));
        }
        if !notch.depth_mm.is_finite() || !(0.5..=MAX_MARKING_MM).contains(&notch.depth_mm) {
            return Err(format!(
                "notch '{}' depth must be in [0.5, {MAX_MARKING_MM}] millimetres",
                notch.id
            ));
        }
    }
    let mut seen = std::collections::BTreeSet::new();
    for rule in &pattern.seam_allowances {
        let Some(piece) = pattern.pieces.iter().find(|piece| piece.id == rule.piece) else {
            return Err(format!(
                "seam allowance references unknown piece '{}'",
                rule.piece
            ));
        };
        if let Some(segment) = &rule.segment {
            if piece.outline.segment_index(segment).is_none() {
                return Err(format!(
                    "seam allowance on piece '{}' references unknown segment '{}'",
                    rule.piece, segment
                ));
            }
        }
        if !rule.allow_mm.is_finite() || !(0.0..=MAX_MARKING_MM).contains(&rule.allow_mm) {
            return Err(format!(
                "seam allowance on piece '{}' must be in [0, {MAX_MARKING_MM}] millimetres",
                rule.piece
            ));
        }
        if !seen.insert((rule.piece.as_str(), rule.segment.as_deref())) {
            return Err(format!(
                "duplicate seam allowance rule on piece '{}'",
                rule.piece
            ));
        }
    }
    Ok(())
}

/// Resolved notch geometry in pattern millimetres.
#[derive(Clone, Debug, PartialEq)]
pub struct NotchGeometry {
    /// Notch specification.
    pub notch: Notch,
    /// Point on the outline segment.
    pub point: Vec2,
    /// Unit tangent along the outline at the notch.
    pub tangent: Vec2,
    /// Unit normal pointing into the piece.
    pub inward: Vec2,
    /// Slit line segments (one line per mark) in pattern millimetres.
    pub lines: Vec<(Vec2, Vec2)>,
}

/// Compute the geometry of one notch on a piece.
pub fn notch_geometry(
    piece: &PatternPiece,
    notch: &Notch,
    tolerance: f64,
) -> Option<NotchGeometry> {
    let index = piece.outline.segment_index(&notch.segment)?;
    let start = piece.outline.segment_start(index)?;
    let geometry = &piece.outline.segments[index].geometry;
    let mut dense = vec![start];
    dense.extend(BezierPath::flatten_segment(
        start,
        geometry,
        tolerance.max(1e-4),
    ));
    let length = polyline_length(&dense);
    if length <= 1e-9 {
        return None;
    }
    let distance = notch.t.clamp(0.0, 1.0) * length;
    let point = sample_polyline(&dense, distance);
    let delta = (length * 0.002).clamp(1e-3, 1.0);
    let a = sample_polyline(&dense, (distance - delta).max(0.0));
    let b = sample_polyline(&dense, (distance + delta).min(length));
    let dir = b - a;
    let len = dir.length();
    let tangent = if len > 1e-9 {
        dir * (1.0 / len)
    } else {
        Vec2::new(1.0, 0.0)
    };
    let ring = piece.outline.flatten(0.2);
    let ccw = signed_ring_area(&ring) >= 0.0;
    let inward = inward_normal(tangent, ccw).normalize_or_zero();
    let depth = notch.depth_mm.max(0.5);
    let lines = match notch.kind {
        NotchKind::Single => vec![(point, point + inward * depth)],
        NotchKind::Double => {
            let spread = 2.5;
            let offset = tangent * spread;
            vec![
                (point + offset, point + offset + inward * depth),
                (point - offset, point - offset + inward * depth),
            ]
        }
        NotchKind::V => {
            let spread = (depth * 0.45).clamp(1.5, 6.0);
            let tip = point + inward * depth;
            vec![
                (point + tangent * spread, tip),
                (point - tangent * spread, tip),
            ]
        }
    };
    Some(NotchGeometry {
        notch: notch.clone(),
        point,
        tangent,
        inward,
        lines,
    })
}

/// All notch geometries of a pattern, in pattern order.
pub fn notch_geometries(pattern: &Pattern) -> Vec<NotchGeometry> {
    let mut out = Vec::new();
    for notch in &pattern.notches {
        if let Some(piece) = pattern.pieces.iter().find(|piece| piece.id == notch.piece) {
            if let Some(geometry) = notch_geometry(piece, notch, 0.2) {
                out.push(geometry);
            }
        }
    }
    out
}

/// SVG path data for a list of notch slit lines.
pub fn notch_path_d(lines: &[(Vec2, Vec2)]) -> String {
    let mut d = String::new();
    for (index, (a, b)) in lines.iter().enumerate() {
        if index > 0 {
            d.push(' ');
        }
        let _ = write!(d, "M {:.3} {:.3} L {:.3} {:.3}", a.x, a.y, b.x, b.y);
    }
    d
}

/// Summary of notches and seam allowance rules for CLI/MCP output.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct MarkingsSummary {
    /// Notch count.
    pub notch_count: usize,
    /// Seam allowance rule count.
    pub seam_allowance_count: usize,
    /// Notch ids and positions.
    pub notches: Vec<Notch>,
    /// Seam allowance rules.
    pub seam_allowances: Vec<SeamAllowanceRule>,
}

/// Summarise the markings stored on a pattern.
pub fn markings_summary(pattern: &Pattern) -> MarkingsSummary {
    MarkingsSummary {
        notch_count: pattern.notches.len(),
        seam_allowance_count: pattern.seam_allowances.len(),
        notches: pattern.notches.clone(),
        seam_allowances: pattern.seam_allowances.clone(),
    }
}

/// Write a markings JSON report.
pub fn write_markings_json(path: &Path, summary: &MarkingsSummary) -> Result<usize> {
    let text = serde_json::to_string_pretty(summary)?;
    if let Some(parent) = path.parent() {
        if !parent.as_os_str().is_empty() {
            std::fs::create_dir_all(parent)?;
        }
    }
    std::fs::write(path, text.as_bytes())?;
    Ok(text.len())
}

/// Flatten helpers used by the export code.
pub fn outline_segment_points(
    piece: &PatternPiece,
    segment_id: &str,
    tolerance: f64,
) -> Option<Vec<Vec2>> {
    let index = piece.outline.segment_index(segment_id)?;
    let start = piece.outline.segment_start(index)?;
    let mut dense = vec![start];
    dense.extend(BezierPath::flatten_segment(
        start,
        &piece.outline.segments[index].geometry,
        tolerance,
    ));
    Some(dense)
}

#[allow(dead_code)]
fn segment_geometry_end(geometry: &SegmentGeometry) -> Vec2 {
    geometry.to()
}
