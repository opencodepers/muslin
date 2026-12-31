//! Sketch tracing: SVG paths and PNG raster contours to a draft pattern.
//!
//! SVG input reads `<path>`, `<polygon>`, `<polyline>`, `<rect>`, `<circle>`, and `<ellipse>`
//! elements. PNG input is decoded with a small built-in decoder (no external image crate),
//! thresholded with an edge/gradient mask, and traced with contour following on the pixel
//! boundary. Both paths simplify the contour (Ramer-Douglas-Peucker) and fit cubic Bezier
//! segments. A mirrored back piece is proposed by default.

use crate::design::{DesignDraft, DesignSource, DesignUnderstanding, UnderstandingField};
use crate::error::{MuslinError, Result};
use crate::geom2d::{clean_ring, is_simple_polygon, polygon_area, signed_area};
use crate::math::Vec2;
use crate::patch::{repair_and_validate, ValidationReport};
use crate::pattern::{
    BezierPath, InternalLine, InternalLineKind, PathSegment, Pattern, PatternPiece, SeamLine,
    SegmentGeometry, SCHEMA_VERSION, UNITS_MM,
};
use crate::sewing::{apply_sewing_plan, propose_sewing};
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::Path;

/// Target length of the longest sketch dimension in pattern millimetres.
pub const DEFAULT_TARGET_MM: f64 = 560.0;

/// Options for converting a sketch into a draft pattern.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct SketchOptions {
    /// Longest side of the traced piece in millimetres.
    pub target_mm: f64,
    /// Propose a mirrored back piece.
    pub propose_back: bool,
    /// Simplification tolerance in source pixels.
    pub simplify_px: f64,
    /// Catmull-Rom curve tension for cubic fitting, 0..1.
    pub curve_tension: f64,
}

impl Default for SketchOptions {
    fn default() -> Self {
        Self {
            target_mm: DEFAULT_TARGET_MM,
            propose_back: true,
            simplify_px: 1.5,
            curve_tension: 0.75,
        }
    }
}

/// Statistics and source details for one traced sketch.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SketchTrace {
    /// Register format: `svg` or `png`.
    pub format: String,
    /// Source width in source units (pixels or SVG user units).
    pub source_width: f64,
    /// Source height in source units.
    pub source_height: f64,
    /// Contour points before simplification.
    pub contour_points: usize,
    /// Points after simplification.
    pub simplified_points: usize,
    /// Number of cubic Bezier segments fitted.
    pub cubic_segments: usize,
    /// Number of straight line segments fitted.
    pub line_segments: usize,
    /// True when the outline was closed.
    pub closed: bool,
    /// Flattened outline area after scaling, in square millimetres.
    pub area_mm2: f64,
    /// Width of the traced piece in pattern millimetres.
    pub width_mm: f64,
    /// Height of the traced piece in pattern millimetres.
    pub height_mm: f64,
    /// True when a mirrored back piece was proposed.
    pub back_proposed: bool,
    /// True when two separate front and back contours were traced from one sheet.
    #[serde(default)]
    pub front_back_sheet: bool,
    /// Number of pattern pieces produced from the sketch.
    #[serde(default)]
    pub piece_count: usize,
}

/// What a sketch file contained, before scaling.
#[derive(Clone, Debug)]
pub struct TracedContour {
    /// Closed polygon in source coordinates (y down for raster/SVG).
    pub points: Vec<Vec2>,
    /// Source width.
    pub source_width: f64,
    /// Source height.
    pub source_height: f64,
    /// Format string.
    pub format: String,
    /// Contour point count before simplification.
    pub contour_points: usize,
}

/// Read and trace a sketch file (SVG or PNG) into a reviewable draft pattern.
pub fn sketch_to_draft(path: &Path, options: &SketchOptions) -> Result<(DesignDraft, SketchTrace)> {
    let bytes = fs::read(path).map_err(|err| {
        MuslinError::InvalidPattern(format!("reading sketch {}: {err}", path.display()))
    })?;
    let extension = path
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("")
        .to_ascii_lowercase();
    let contours = match extension.as_str() {
        "svg" => {
            let text = String::from_utf8_lossy(&bytes);
            trace_svg_contours(&text)?
        }
        "png" => trace_png_contours(&bytes)?,
        other => {
            return Err(MuslinError::InvalidPattern(format!(
                "unsupported sketch format '.{other}' for {} (expected .svg or .png)",
                path.display()
            )))
        }
    };
    let source_label = path.display().to_string();
    build_sketch_draft(contours, Some(source_label), options)
}

/// Trace an SVG string into a draft pattern.
pub fn sketch_from_svg(
    svg: &str,
    label: Option<String>,
    options: &SketchOptions,
) -> Result<(DesignDraft, SketchTrace)> {
    let contours = trace_svg_contours(svg)?;
    build_sketch_draft(contours, label, options)
}

/// Trace PNG bytes into a draft pattern.
pub fn sketch_from_png(
    bytes: &[u8],
    label: Option<String>,
    options: &SketchOptions,
) -> Result<(DesignDraft, SketchTrace)> {
    let contours = trace_png_contours(bytes)?;
    build_sketch_draft(contours, label, options)
}

struct BuiltOutline {
    outline: BezierPath,
    width_mm: f64,
    height_mm: f64,
    simplified_points: usize,
    cubic_segments: usize,
    line_segments: usize,
    contour_points: usize,
}

/// Scale, simplify, and fit one traced contour. The front slot spans `[-width, 0]`; the back
/// slot spans `[0, width]` so front and back sit side by side without overlapping.
fn build_outline_from_contour(
    contour: &TracedContour,
    options: &SketchOptions,
    front_slot: bool,
) -> Result<BuiltOutline> {
    if contour.points.len() < 3 {
        return Err(MuslinError::InvalidPattern(
            "sketch contour has fewer than 3 points".to_owned(),
        ));
    }
    // Source y grows downward for both SVG and PNG; flip so pattern Y grows upward.
    let raw_points: Vec<Vec2> = contour
        .points
        .iter()
        .map(|p| Vec2::new(p.x, -p.y))
        .collect();
    let (min_x, max_x, min_y, max_y) = bounds(&raw_points);
    let source_w = (max_x - min_x).max(1e-6);
    let source_h = (max_y - min_y).max(1e-6);
    let longest = source_w.max(source_h);
    let scale = options.target_mm / longest;
    let width = source_w * scale;
    let height = source_h * scale;
    let x_start = if front_slot { -width } else { 0.0 };
    let mut points: Vec<Vec2> = raw_points
        .iter()
        .map(|p| Vec2::new(x_start + (p.x - min_x) * scale, (p.y - min_y) * scale))
        .collect();
    points = clean_ring(&points);
    if points.len() < 3 {
        return Err(MuslinError::InvalidPattern(
            "sketch contour collapsed after scaling".to_owned(),
        ));
    }
    if signed_area(&points) < 0.0 {
        points.reverse();
    }
    // Rotate to start at the lowest point (bottom-left on ties) so seam chain order is stable.
    let start_index = bottom_left_index(&points);
    points.rotate_left(start_index);
    let simplified = simplify_closed(&points, options.simplify_px.max(0.1) * scale / 1.0);
    let simplified = if simplified.len() >= 4 && is_simple_polygon(&simplified) {
        simplified
    } else {
        // Fall back to a coarser tolerance or the full ring when smoothing would self-intersect.
        let coarse = simplify_closed(&points, (options.simplify_px * 2.5).max(1.0) * scale);
        if coarse.len() >= 4 && is_simple_polygon(&coarse) {
            coarse
        } else {
            points.clone()
        }
    };
    let tolerance_mm = (options.target_mm * 0.0015).max(0.3);
    let outline = fit_outline(
        &simplified,
        options.curve_tension.clamp(0.0, 1.2),
        tolerance_mm,
    );
    let mut outline = if simple_outline(&outline) {
        outline
    } else {
        line_outline(&simplified)
    };
    // Keep CCW orientation for validation.
    if signed_area(&outline.flatten(0.5)) < 0.0 {
        outline = reverse_outline(&outline);
    }
    let cubic_segments = count_segments(&outline, true);
    let line_segments = count_segments(&outline, false);
    Ok(BuiltOutline {
        outline,
        width_mm: width,
        height_mm: height,
        simplified_points: simplified.len(),
        cubic_segments,
        line_segments,
        contour_points: contour.contour_points,
    })
}

fn build_sketch_draft(
    contours: Vec<TracedContour>,
    source_label: Option<String>,
    options: &SketchOptions,
) -> Result<(DesignDraft, SketchTrace)> {
    if !options.target_mm.is_finite() || options.target_mm < 100.0 || options.target_mm > 1500.0 {
        return Err(MuslinError::InvalidPattern(
            "sketch target_mm must be finite and in [100, 1500]".to_owned(),
        ));
    }
    let contour = contours
        .first()
        .ok_or_else(|| MuslinError::InvalidPattern("sketch contains no contours".to_owned()))?
        .clone();
    let first = build_outline_from_contour(&contour, options, true)?;
    let two_contours = contours.len() >= 2;
    let mut front = piece_from_outline("front", "Front piece", first.outline.clone());
    if two_contours {
        front = assign_spatial_seams(front);
    }
    let mut pieces = vec![front.clone()];
    let mut back_proposed = false;
    let mut front_back_sheet = false;
    if let Some(back_contour) = contours.get(1) {
        // Two closed contours on one sheet: left is the front, right is the traced back.
        let second = build_outline_from_contour(back_contour, options, false)?;
        let back = assign_spatial_seams(piece_from_outline(
            "back",
            "Back piece (traced)",
            second.outline,
        ));
        pieces.push(back);
        front_back_sheet = true;
    } else if options.propose_back {
        let mirror = mirror_outline(&front.outline);
        let back_outline = if simple_outline(&mirror) {
            mirror
        } else {
            let mut mirrored_points: Vec<Vec2> = front
                .outline
                .flatten(0.25)
                .iter()
                .map(|p| Vec2::new(-p.x, p.y))
                .collect();
            mirrored_points.reverse();
            if signed_area(&mirrored_points) < 0.0 {
                mirrored_points.reverse();
            }
            let rot = bottom_left_index(&mirrored_points);
            mirrored_points.rotate_left(rot);
            line_outline(&mirrored_points)
        };
        // The back is traversed in reverse when sewn; keep CCW orientation for validation.
        let back_outline = if signed_area(&back_outline.flatten(0.5)) < 0.0 {
            reverse_outline(&back_outline)
        } else {
            back_outline
        };
        let back = piece_from_outline("back", "Back piece (mirrored)", back_outline);
        pieces.push(back);
        back_proposed = true;
    }
    let mut pattern = Pattern {
        schema_version: SCHEMA_VERSION,
        name: format!("Sketch pattern ({})", contour.format),
        units: UNITS_MM.to_owned(),
        pieces,
        sewing: Vec::new(),
        pins: Vec::new(),
        tacks: Vec::new(),
        pleats: Vec::new(),
        trims: Vec::new(),
        buttonholes: Vec::new(),

        notches: Vec::new(),
        seam_allowances: Vec::new(),
        uv_edit: None,
        annotations: Vec::new(),
    };
    let repairs = repair_and_validate(&mut pattern)?;
    let sewing_plan = propose_sewing(&pattern);
    apply_sewing_plan(&mut pattern, &sewing_plan)?;
    pattern.validate()?;
    let flattened = pattern.pieces[0].outline.flatten(0.5);
    let area_mm2 = polygon_area(&flattened);
    let path_label = source_label
        .clone()
        .unwrap_or_else(|| format!("<{}>", contour.format));
    let trace = SketchTrace {
        format: contour.format.clone(),
        source_width: contour.source_width,
        source_height: contour.source_height,
        contour_points: first.contour_points,
        simplified_points: first.simplified_points,
        cubic_segments: first.cubic_segments,
        line_segments: first.line_segments,
        closed: true,
        area_mm2,
        width_mm: first.width_mm,
        height_mm: first.height_mm,
        back_proposed,
        front_back_sheet,
        piece_count: pattern.pieces.len(),
    };
    let piece_label = if front_back_sheet {
        "front + back (traced sheet)".to_owned()
    } else if back_proposed {
        "front + mirrored back".to_owned()
    } else {
        "front only".to_owned()
    };
    let mut fields = vec![
        UnderstandingField {
            field: "source".to_owned(),
            value: contour.format.clone(),
            source: "sketch".to_owned(),
        },
        UnderstandingField {
            field: "outline".to_owned(),
            value: format!(
                "{} traced points -> {} simplified points -> {} curves + {} lines",
                trace.contour_points,
                trace.simplified_points,
                trace.cubic_segments,
                trace.line_segments
            ),
            source: "sketch".to_owned(),
        },
        UnderstandingField {
            field: "size".to_owned(),
            value: format!("{:.0} x {:.0} mm", trace.width_mm, trace.height_mm),
            source: "inferred".to_owned(),
        },
        UnderstandingField {
            field: "pieces".to_owned(),
            value: piece_label,
            source: if front_back_sheet {
                "sketch"
            } else {
                "inferred"
            }
            .to_owned(),
        },
    ];
    if let Some(label) = &source_label {
        fields.insert(
            0,
            UnderstandingField {
                field: "path".to_owned(),
                value: label.clone(),
                source: "sketch".to_owned(),
            },
        );
    }
    let mut assumptions = vec![format!(
        "sketch scaled so its longest side is {:.0} mm",
        options.target_mm
    )];
    if front_back_sheet {
        assumptions.push(
            "two largest closed contours read left-to-right as front and back; each is scaled so its own longest side is target_mm"
                .to_owned(),
        );
    }
    let understanding = DesignUnderstanding {
        prompt: String::new(),
        fields,
        assumptions,
        unrecognized: Vec::new(),
        summary: format!(
            "{} sketch -> {} Bezier segments ({:.0} x {:.0} mm, {} piece(s))",
            contour.format.to_uppercase(),
            trace.cubic_segments + trace.line_segments,
            trace.width_mm,
            trace.height_mm,
            trace.piece_count
        ),
    };
    let validation = ValidationReport {
        validated: true,
        piece_count: pattern.pieces.len(),
        sewing_count: pattern.sewing.len(),
        repairs: repairs.clone(),
    };
    let source = DesignSource::Sketch {
        path: path_label,
        format: contour.format.clone(),
    };
    let draft = DesignDraft {
        schema_version: 1,
        source,
        spec: None,
        understanding,
        pattern,
        sewing_plan,
        validation,
        repairs,
    };
    Ok((draft, trace))
}

fn bounds(points: &[Vec2]) -> (f64, f64, f64, f64) {
    let mut min_x = f64::INFINITY;
    let mut max_x = f64::NEG_INFINITY;
    let mut min_y = f64::INFINITY;
    let mut max_y = f64::NEG_INFINITY;
    for p in points {
        min_x = min_x.min(p.x);
        max_x = max_x.max(p.x);
        min_y = min_y.min(p.y);
        max_y = max_y.max(p.y);
    }
    (min_x, max_x, min_y, max_y)
}

fn bottom_left_index(points: &[Vec2]) -> usize {
    let min_y = points.iter().map(|p| p.y).fold(f64::INFINITY, f64::min);
    let tol = (points.iter().map(|p| p.y).fold(f64::NEG_INFINITY, f64::max) - min_y) * 0.02 + 1e-6;
    let mut best = 0usize;
    for (i, p) in points.iter().enumerate() {
        if p.y <= min_y + tol
            && (best == 0 || p.x < points[best].x || (points[best].y > min_y + tol))
        {
            best = i;
        }
    }
    best
}

fn simplify_closed(points: &[Vec2], epsilon: f64) -> Vec<Vec2> {
    let ring = clean_ring(points);
    if ring.len() <= 4 {
        return ring;
    }
    let far = ring
        .iter()
        .enumerate()
        .max_by(|a, b| {
            a.1.distance(ring[0])
                .partial_cmp(&b.1.distance(ring[0]))
                .unwrap_or(std::cmp::Ordering::Equal)
        })
        .map(|(i, _)| i)
        .unwrap_or(1)
        .max(1)
        .min(ring.len() - 1);
    let first = rdp(&ring[..=far], epsilon);
    let mut second_points = ring[far..].to_vec();
    second_points.push(ring[0]);
    let second = rdp(&second_points, epsilon);
    let mut out = first;
    out.pop();
    out.extend(second);
    out.pop();
    clean_ring(&out)
}

fn rdp(points: &[Vec2], epsilon: f64) -> Vec<Vec2> {
    if points.len() <= 2 {
        return points.to_vec();
    }
    let a = points[0];
    let b = *points.last().unwrap();
    let mut max_dist = 0.0f64;
    let mut max_index = 0usize;
    for (i, p) in points.iter().enumerate().skip(1).take(points.len() - 2) {
        let d = if a.distance(b) <= 1e-12 {
            p.distance(a)
        } else {
            let ab = b - a;
            let cross = (ab.x * (p.y - a.y) - ab.y * (p.x - a.x)).abs();
            cross / ab.length()
        };
        if d > max_dist {
            max_dist = d;
            max_index = i;
        }
    }
    if max_dist > epsilon && max_index > 0 {
        let mut left = rdp(&points[..=max_index], epsilon);
        let right = rdp(&points[max_index..], epsilon);
        left.pop();
        left.extend(right);
        left
    } else {
        vec![a, b]
    }
}

fn fit_outline(points: &[Vec2], tension: f64, tolerance_mm: f64) -> BezierPath {
    let n = points.len();
    let mut segments = Vec::with_capacity(n);
    for i in 0..n {
        let prev = points[(i + n - 1) % n];
        let current = points[i];
        let next = points[(i + 1) % n];
        let after = points[(i + 2) % n];
        let id = format!("edge_{}", i + 1);
        let chord = next - current;
        let len = chord.length();
        if len <= 1e-9 {
            continue;
        }
        let mut c1 = current + (next - prev) * (tension / 6.0);
        let mut c2 = next - (after - current) * (tension / 6.0);
        // Keep control points within a sane neighbourhood of their endpoints.
        let limit = len * 0.6;
        let clamp_control = |base: Vec2, control: Vec2, limit: f64| -> Vec2 {
            let delta = control - base;
            let d = delta.length();
            if d > limit && d > 1e-12 {
                base + delta * (limit / d)
            } else {
                control
            }
        };
        c1 = clamp_control(current, c1, limit);
        c2 = clamp_control(next, c2, limit);
        let chord_dir = chord * (1.0 / len);
        let dev1 = ((c1 - current).x * chord_dir.y - (c1 - current).y * chord_dir.x).abs();
        let dev2 = ((c2 - next).x * chord_dir.y - (c2 - next).y * chord_dir.x).abs();
        let deviation = dev1.max(dev2);
        let geometry = if deviation < tolerance_mm.max(0.5) || tension <= 0.01 {
            SegmentGeometry::Line { to: next }
        } else {
            SegmentGeometry::Cubic { c1, c2, to: next }
        };
        segments.push(PathSegment { id, geometry });
    }
    if segments.is_empty() {
        return line_outline(points);
    }
    // The closing segment must end exactly at the start point.
    if let Some(last) = segments.last_mut() {
        match &mut last.geometry {
            SegmentGeometry::Line { to } => *to = points[0],
            SegmentGeometry::Cubic { c1, c2, to } => {
                let _ = (c1, c2);
                *to = points[0];
            }
        }
    }
    let _ = tolerance_mm;
    BezierPath {
        start: points[0],
        segments,
        closed: true,
    }
}

fn line_outline(points: &[Vec2]) -> BezierPath {
    let ring = clean_ring(points);
    let n = ring.len();
    let segments = (0..n)
        .map(|i| PathSegment {
            id: format!("edge_{}", i + 1),
            geometry: SegmentGeometry::Line {
                to: ring[(i + 1) % n],
            },
        })
        .collect();
    BezierPath {
        start: ring[0],
        segments,
        closed: true,
    }
}

fn simple_outline(outline: &BezierPath) -> bool {
    let poly = clean_ring(&outline.flatten(0.25));
    if poly.len() < 3 {
        return false;
    }
    if signed_area(&poly).abs() <= 1.0 {
        return false;
    }
    if !is_simple_polygon(&poly) {
        return false;
    }
    // Every segment must be non-zero length.
    let mut current = outline.start;
    for segment in &outline.segments {
        if !segment.geometry.is_finite() {
            return false;
        }
        let to = segment.geometry.to();
        if current.distance(to) <= 1e-4 {
            return false;
        }
        current = to;
    }
    current.distance(outline.start) <= 1e-6
}

fn reverse_outline(outline: &BezierPath) -> BezierPath {
    let poly = outline.flatten(0.25);
    let mut reversed = poly;
    reversed.reverse();
    if signed_area(&reversed) < 0.0 {
        reversed.reverse();
    }
    let idx = bottom_left_index(&reversed);
    reversed.rotate_left(idx);
    line_outline(&reversed)
}

fn mirror_outline(outline: &BezierPath) -> BezierPath {
    // Mirror across the Y axis (front spans [-w, 0], back spans [0, w]) and reverse the
    // traversal so the back outline stays counter-clockwise. Keeping the original segments
    // keeps seam chain lengths identical to the front for matching.
    let n = outline.segments.len();
    let mirror = |p: Vec2| Vec2::new(-p.x, p.y);
    let vertices: Vec<Vec2> = (0..n)
        .map(|i| outline.segment_start(i).unwrap_or(outline.start))
        .collect();
    let mut segments = Vec::with_capacity(n);
    for k in 0..n {
        let j = n - 1 - k;
        let geometry = match &outline.segments[j].geometry {
            SegmentGeometry::Line { .. } => SegmentGeometry::Line {
                to: mirror(vertices[j]),
            },
            SegmentGeometry::Cubic { c1, c2, .. } => SegmentGeometry::Cubic {
                c1: mirror(*c2),
                c2: mirror(*c1),
                to: mirror(vertices[j]),
            },
        };
        segments.push(PathSegment {
            id: outline.segments[j].id.clone(),
            geometry,
        });
    }
    // Start at M(v0); rotate the new outline so it starts at its lowest-left vertex.
    let mut path = BezierPath {
        start: mirror(outline.start),
        segments,
        closed: true,
    };
    let count = path.segments.len();
    let vertices: Vec<Vec2> = (0..count)
        .map(|i| path.segment_start(i).unwrap_or(path.start))
        .collect();
    let target = vertices
        .iter()
        .enumerate()
        .min_by(|a, b| {
            a.1.y
                .partial_cmp(&b.1.y)
                .unwrap_or(std::cmp::Ordering::Equal)
                .then(
                    a.1.x
                        .partial_cmp(&b.1.x)
                        .unwrap_or(std::cmp::Ordering::Equal),
                )
        })
        .map(|(i, _)| i)
        .unwrap_or(0);
    if target > 0 && target < count {
        path = rotate_outline(&path, target);
    }
    path
}

fn rotate_outline(outline: &BezierPath, start_segment: usize) -> BezierPath {
    let n = outline.segments.len();
    if n == 0 || start_segment == 0 || start_segment >= n {
        return outline.clone();
    }
    let new_start = outline
        .segment_start(start_segment)
        .unwrap_or(outline.start);
    let mut segments = Vec::with_capacity(n);
    for offset in 0..n {
        let index = (start_segment + offset) % n;
        segments.push(outline.segments[index].clone());
    }
    BezierPath {
        start: new_start,
        segments,
        closed: outline.closed,
    }
}

fn count_segments(outline: &BezierPath, cubic: bool) -> usize {
    outline
        .segments
        .iter()
        .filter(|s| matches!(s.geometry, SegmentGeometry::Cubic { .. }) == cubic)
        .count()
}

fn piece_from_outline(id: &str, name: &str, outline: BezierPath) -> PatternPiece {
    let quarters = [
        ("bottom", "Bottom edge"),
        ("side_right", "Right edge"),
        ("top", "Top edge"),
        ("side_left", "Left edge"),
    ];
    // Split the closed outline into four contiguous chains by arc-length quarter, so front and
    // back pieces of the same shape get matching chain boundaries even if their segment counts
    // differ.
    let mut segment_lengths = Vec::with_capacity(outline.segments.len());
    let mut total_length = 0.0f64;
    for (index, segment) in outline.segments.iter().enumerate() {
        let from = outline.segment_start(index).unwrap_or(outline.start);
        let points = BezierPath::flatten_segment(from, &segment.geometry, 0.5);
        let mut previous = from;
        let mut length = 0.0;
        for point in points {
            length += previous.distance(point);
            previous = point;
        }
        total_length += length;
        segment_lengths.push(length);
    }
    let mut assigned: Vec<Vec<String>> = vec![Vec::new(); 4];
    let mut travelled = 0.0f64;
    for (index, segment) in outline.segments.iter().enumerate() {
        let length = segment_lengths[index];
        let midpoint = travelled + length * 0.5;
        travelled += length;
        let fraction = if total_length > 1e-9 {
            midpoint / total_length
        } else {
            0.0
        };
        let chain = ((fraction * 4.0).floor() as usize).min(3);
        assigned[chain].push(segment.id.clone());
    }
    let mut seam_lines = Vec::new();
    for (k, (seam_id, seam_name)) in quarters.iter().enumerate() {
        if !assigned[k].is_empty() {
            seam_lines.push(SeamLine {
                id: (*seam_id).to_owned(),
                name: (*seam_name).to_owned(),
                segment_ids: std::mem::take(&mut assigned[k]),
            });
        }
    }
    let _ = &mut assigned;
    // Merge chain groups that wrapped around the path end: the outline starts at bottom-left,
    // so chains are contiguous in order and need no merge for normal sketches.
    let poly = outline.flatten(0.5);
    let (min_x, max_x, min_y, max_y) = if poly.is_empty() {
        (0.0, 0.0, 0.0, 0.0)
    } else {
        bounds(&poly)
    };
    let center_x = (min_x + max_x) * 0.5;
    let grain = InternalLine {
        id: "grainline".to_owned(),
        name: "Grain line".to_owned(),
        kind: InternalLineKind::Grainline,
        path: BezierPath {
            start: Vec2::new(center_x, min_y + (max_y - min_y) * 0.15),
            segments: vec![PathSegment {
                id: "line".to_owned(),
                geometry: SegmentGeometry::Line {
                    to: Vec2::new(center_x, min_y + (max_y - min_y) * 0.65),
                },
            }],
            closed: false,
        },

        dart: None,
    };
    PatternPiece {
        id: id.to_owned(),
        name: name.to_owned(),
        layer: 0,
        outline,
        seam_lines,
        internal_lines: vec![grain],
    }
}

/// Re-label seam chains by spatial side (left/right/top/bottom of the piece bounds) instead
/// of arc-length quarters. Two traced contours can differ in segment count and aspect ratio, so
/// spatial labels make the front's right side pair with the back's left side at the side seam.
fn assign_spatial_seams(mut piece: PatternPiece) -> PatternPiece {
    let poly = piece.outline.flatten(0.5);
    let n = piece.outline.segments.len();
    if poly.len() < 3 || n == 0 {
        return piece;
    }
    let (min_x, max_x, min_y, max_y) = bounds(&poly);
    // Label each segment by the nearest edge of the piece bounding box:
    // 0 bottom, 1 side_right, 2 top, 3 side_left.
    let mut labels: Vec<usize> = Vec::with_capacity(n);
    let mut ids: Vec<String> = Vec::with_capacity(n);
    for (index, segment) in piece.outline.segments.iter().enumerate() {
        let from = piece
            .outline
            .segment_start(index)
            .unwrap_or(piece.outline.start);
        let samples = BezierPath::flatten_segment(from, &segment.geometry, 0.5);
        let mid = samples.get(samples.len() / 2).copied().unwrap_or(from);
        let d_left = (mid.x - min_x).abs();
        let d_right = (max_x - mid.x).abs();
        let d_bottom = (mid.y - min_y).abs();
        let d_top = (max_y - mid.y).abs();
        let (lr_chain, lr_best) = if d_right <= d_left {
            (1usize, d_right)
        } else {
            (3usize, d_left)
        };
        let (tb_chain, tb_best) = if d_top <= d_bottom {
            (2usize, d_top)
        } else {
            (0usize, d_bottom)
        };
        labels.push(if tb_best + 1e-9 < lr_best {
            tb_chain
        } else {
            lr_chain
        });
        ids.push(segment.id.clone());
    }
    // Rotate so no run wraps across the start/end of the outline.
    let start = (0..n)
        .find(|&i| labels[i] != labels[(i + n - 1) % n])
        .unwrap_or(0);
    labels.rotate_left(start);
    ids.rotate_left(start);
    // Merge consecutive segments with the same label into contiguous runs.
    let mut runs: Vec<(usize, Vec<String>)> = Vec::new();
    for (label, id) in labels.into_iter().zip(ids) {
        match runs.last_mut() {
            Some((last_label, segment_ids)) if *last_label == label => segment_ids.push(id),
            _ => runs.push((label, vec![id])),
        }
    }
    // If a side appears in more than one run (noisy pixel stair-steps), keep the first run
    // for that side and give later duplicates the nearest unused side label.
    let mut used = [false; 4];
    for (label, _) in &mut runs {
        if !used[*label] {
            used[*label] = true;
            continue;
        }
        let side_distances = [0usize, 1, 2, 3];
        let replacement = side_distances
            .into_iter()
            .filter(|candidate| !used[*candidate])
            .min_by_key(|candidate| match candidate {
                0 => 0,
                1 => 1,
                2 => 2,
                _ => 3,
            });
        if let Some(candidate) = replacement {
            *label = candidate;
            used[candidate] = true;
        }
    }
    // Merge runs that became equal after relabelling and stayed adjacent.
    let mut merged: Vec<(usize, Vec<String>)> = Vec::new();
    for (label, segment_ids) in runs {
        match merged.last_mut() {
            Some((last_label, existing)) if *last_label == label => {
                existing.extend(segment_ids);
            }
            _ => merged.push((label, segment_ids)),
        }
    }
    let names = ["bottom", "side_right", "top", "side_left"];
    let labels_text = ["Bottom edge", "Right edge", "Top edge", "Left edge"];
    merged.sort_by_key(|(label, _)| *label);
    piece.seam_lines = merged
        .into_iter()
        .map(|(label, segment_ids)| SeamLine {
            id: names[label].to_owned(),
            name: labels_text[label].to_owned(),
            segment_ids,
        })
        .collect();
    piece
}

// ---------------------------------------------------------------------------
// SVG path parsing
// ---------------------------------------------------------------------------

fn trace_svg_contours(svg: &str) -> Result<Vec<TracedContour>> {
    let tags = svg_tags(svg);
    let mut subpaths: Vec<Vec<Vec2>> = Vec::new();
    let mut source_width = 0.0f64;
    let mut source_height = 0.0f64;
    let root_attrs = tags
        .iter()
        .find(|(name, _)| name == "svg")
        .map(|(_, attrs)| attrs.clone())
        .unwrap_or_default();
    if let Some(view_box) = root_attrs.get("viewBox") {
        let nums: Vec<f64> = view_box
            .split(|c: char| c.is_whitespace() || c == ',')
            .filter_map(|t| t.parse::<f64>().ok())
            .collect();
        if nums.len() == 4 {
            source_width = nums[2].abs();
            source_height = nums[3].abs();
        }
    }
    if source_width <= 0.0 {
        source_width = parse_length(root_attrs.get("width")).unwrap_or(0.0);
    }
    if source_height <= 0.0 {
        source_height = parse_length(root_attrs.get("height")).unwrap_or(0.0);
    }
    for (name, attrs) in &tags {
        match name.as_str() {
            "path" => {
                if let Some(d) = attrs.get("d") {
                    let paths = parse_svg_path(d)?;
                    for points in paths {
                        if points.len() >= 3 {
                            subpaths.push(points);
                        }
                    }
                }
            }
            "polygon" | "polyline" => {
                if let Some(points) = attrs.get("points") {
                    let nums: Vec<f64> = points
                        .split(|c: char| c.is_whitespace() || c == ',')
                        .filter_map(|t| t.parse::<f64>().ok())
                        .collect();
                    let mut poly = Vec::new();
                    for pair in nums.as_chunks::<2>().0 {
                        poly.push(Vec2::new(pair[0], pair[1]));
                    }
                    if poly.len() >= 3 {
                        subpaths.push(poly);
                    }
                }
            }
            "rect" => {
                let x = attrs
                    .get("x")
                    .and_then(|v| v.parse::<f64>().ok())
                    .unwrap_or(0.0);
                let y = attrs
                    .get("y")
                    .and_then(|v| v.parse::<f64>().ok())
                    .unwrap_or(0.0);
                let w = attrs
                    .get("width")
                    .and_then(|v| v.parse::<f64>().ok())
                    .unwrap_or(0.0);
                let h = attrs
                    .get("height")
                    .and_then(|v| v.parse::<f64>().ok())
                    .unwrap_or(0.0);
                // Skip a full-canvas background rectangle.
                let background = source_width > 0.0
                    && source_height > 0.0
                    && w >= source_width * 0.95
                    && h >= source_height * 0.95;
                if w > 0.0 && h > 0.0 && !background {
                    subpaths.push(vec![
                        Vec2::new(x, y),
                        Vec2::new(x + w, y),
                        Vec2::new(x + w, y + h),
                        Vec2::new(x, y + h),
                    ]);
                }
            }
            "circle" | "ellipse" => {
                let cx = attrs
                    .get("cx")
                    .and_then(|v| v.parse::<f64>().ok())
                    .unwrap_or(0.0);
                let cy = attrs
                    .get("cy")
                    .and_then(|v| v.parse::<f64>().ok())
                    .unwrap_or(0.0);
                let rx = if name == "circle" {
                    attrs
                        .get("r")
                        .and_then(|v| v.parse::<f64>().ok())
                        .unwrap_or(0.0)
                } else {
                    attrs
                        .get("rx")
                        .and_then(|v| v.parse::<f64>().ok())
                        .unwrap_or(0.0)
                };
                let ry = if name == "circle" {
                    rx
                } else {
                    attrs
                        .get("ry")
                        .and_then(|v| v.parse::<f64>().ok())
                        .unwrap_or(0.0)
                };
                if rx > 0.0 && ry > 0.0 {
                    let mut poly = Vec::new();
                    for i in 0..32 {
                        let a = std::f64::consts::PI * 2.0 * i as f64 / 32.0;
                        poly.push(Vec2::new(cx + rx * a.cos(), cy + ry * a.sin()));
                    }
                    subpaths.push(poly);
                }
            }
            _ => {}
        }
    }
    if subpaths.is_empty() {
        return Err(MuslinError::InvalidPattern(
            "SVG sketch has no supported shapes (path, polygon, polyline, rect, circle, or ellipse)"
                .to_owned(),
        ));
    }
    // Keep up to two closed contours: front and back pieces on one sheet. When there are
    // more subpaths, the two largest by enclosed area win; if exactly two remain, order them
    // left-to-right so the left piece is the front and the right piece is the back.
    let mut ranked: Vec<(usize, f64)> = subpaths
        .iter()
        .enumerate()
        .map(|(index, points)| (index, polygon_area(points)))
        .filter(|(_, area)| *area > 1e-6)
        .collect();
    ranked.sort_by(|a, b| {
        b.1.partial_cmp(&a.1)
            .unwrap_or(std::cmp::Ordering::Equal)
            .then(a.0.cmp(&b.0))
    });
    if ranked.is_empty() {
        return Err(MuslinError::InvalidPattern(
            "SVG sketch outline has zero area".to_owned(),
        ));
    }
    ranked.truncate(2);
    if ranked.len() == 2 {
        let center = |points: &[Vec2]| {
            let (min_x, max_x, _, _) = bounds(points);
            (min_x + max_x) * 0.5
        };
        let a = center(&subpaths[ranked[0].0]);
        let b = center(&subpaths[ranked[1].0]);
        if a > b {
            ranked.swap(0, 1);
        }
    }
    let mut contours = Vec::with_capacity(ranked.len());
    for (index, _) in ranked {
        let mut points = subpaths[index].clone();
        let (min_x, max_x, min_y, max_y) = bounds(&points);
        let piece_source_width = if source_width > 0.0 {
            source_width
        } else {
            (max_x - min_x).max(1.0)
        };
        let piece_source_height = if source_height > 0.0 {
            source_height
        } else {
            (max_y - min_y).max(1.0)
        };
        let contour_points = points.len();
        points = clean_ring(&points);
        if points.len() < 3 || polygon_area(&points) < 1e-6 {
            return Err(MuslinError::InvalidPattern(
                "SVG sketch outline has zero area".to_owned(),
            ));
        }
        contours.push(TracedContour {
            points,
            source_width: piece_source_width,
            source_height: piece_source_height,
            format: "svg".to_owned(),
            contour_points,
        });
    }
    Ok(contours)
}

fn parse_length(value: Option<&String>) -> Option<f64> {
    value.map(|text| {
        text.trim()
            .trim_end_matches("px")
            .trim_end_matches("mm")
            .parse::<f64>()
            .unwrap_or(0.0)
    })
}

fn svg_tags(svg: &str) -> Vec<(String, HashMap<String, String>)> {
    let mut tags = Vec::new();
    let mut rest = svg;
    while let Some(open) = rest.find('<') {
        rest = &rest[open + 1..];
        let Some(close) = rest.find('>') else {
            break;
        };
        let inner = &rest[..close];
        rest = &rest[close + 1..];
        let inner = inner.trim();
        if inner.is_empty()
            || inner.starts_with('/')
            || inner.starts_with('?')
            || inner.starts_with('!')
        {
            continue;
        }
        let inner = inner.trim_end_matches('/').trim();
        let mut name_end = 0usize;
        for (idx, ch) in inner.char_indices() {
            if ch.is_whitespace() {
                name_end = idx;
                break;
            }
            name_end = idx + ch.len_utf8();
        }
        let name = inner[..name_end].to_ascii_lowercase();
        let mut attrs = HashMap::new();
        let mut attr_text = &inner[name_end..];
        loop {
            attr_text = attr_text.trim_start();
            if attr_text.is_empty() {
                break;
            }
            let Some(eq) = attr_text.find('=') else {
                break;
            };
            let key = attr_text[..eq].trim().to_ascii_lowercase();
            attr_text = &attr_text[eq + 1..];
            attr_text = attr_text.trim_start();
            let Some(quote) = attr_text.chars().next() else {
                break;
            };
            if quote != '"' && quote != '\'' {
                break;
            }
            attr_text = &attr_text[quote.len_utf8()..];
            let Some(end) = attr_text.find(quote) else {
                break;
            };
            let value = attr_text[..end].to_owned();
            attr_text = &attr_text[end + quote.len_utf8()..];
            attrs.insert(key, value);
        }
        tags.push((name, attrs));
    }
    tags
}

struct PathTokenizer<'a> {
    bytes: &'a [u8],
    pos: usize,
}

impl<'a> PathTokenizer<'a> {
    fn new(text: &'a str) -> Self {
        Self {
            bytes: text.as_bytes(),
            pos: 0,
        }
    }

    fn skip_separators(&mut self) {
        while self.pos < self.bytes.len() {
            let c = self.bytes[self.pos] as char;
            if c.is_whitespace() || c == ',' {
                self.pos += 1;
            } else {
                break;
            }
        }
    }

    fn next_command(&mut self) -> Option<char> {
        self.skip_separators();
        if self.pos >= self.bytes.len() {
            return None;
        }
        let c = self.bytes[self.pos] as char;
        if c.is_ascii_alphabetic() {
            self.pos += 1;
            Some(c)
        } else {
            None
        }
    }

    fn next_number(&mut self) -> Option<f64> {
        self.skip_separators();
        if self.pos >= self.bytes.len() {
            return None;
        }
        let start = self.pos;
        if self.bytes[self.pos] == b'+' || self.bytes[self.pos] == b'-' {
            self.pos += 1;
        }
        let mut seen_digit = false;
        while self.pos < self.bytes.len() && self.bytes[self.pos].is_ascii_digit() {
            self.pos += 1;
            seen_digit = true;
        }
        if self.pos < self.bytes.len() && self.bytes[self.pos] == b'.' {
            self.pos += 1;
            while self.pos < self.bytes.len() && self.bytes[self.pos].is_ascii_digit() {
                self.pos += 1;
                seen_digit = true;
            }
        }
        if !seen_digit {
            self.pos = start;
            return None;
        }
        if self.pos < self.bytes.len()
            && (self.bytes[self.pos] == b'e' || self.bytes[self.pos] == b'E')
        {
            let exp_start = self.pos;
            self.pos += 1;
            if self.pos < self.bytes.len()
                && (self.bytes[self.pos] == b'+' || self.bytes[self.pos] == b'-')
            {
                self.pos += 1;
            }
            let mut exp_digit = false;
            while self.pos < self.bytes.len() && self.bytes[self.pos].is_ascii_digit() {
                self.pos += 1;
                exp_digit = true;
            }
            if !exp_digit {
                self.pos = exp_start;
            }
        }
        std::str::from_utf8(&self.bytes[start..self.pos])
            .ok()?
            .parse::<f64>()
            .ok()
    }

    fn has_number(&mut self) -> bool {
        self.skip_separators();
        if self.pos >= self.bytes.len() {
            return false;
        }
        let c = self.bytes[self.pos] as char;
        c.is_ascii_digit() || c == '-' || c == '+' || c == '.'
    }
}

fn sample_quadratic(p0: Vec2, control: Vec2, p1: Vec2, steps: usize, out: &mut Vec<Vec2>) {
    for i in 1..=steps {
        let t = i as f64 / steps as f64;
        let u = 1.0 - t;
        out.push(Vec2::new(
            u * u * p0.x + 2.0 * u * t * control.x + t * t * p1.x,
            u * u * p0.y + 2.0 * u * t * control.y + t * t * p1.y,
        ));
    }
}

fn sample_cubic(p0: Vec2, c1: Vec2, c2: Vec2, p1: Vec2, steps: usize, out: &mut Vec<Vec2>) {
    for i in 1..=steps {
        let t = i as f64 / steps as f64;
        let u = 1.0 - t;
        let x =
            u * u * u * p0.x + 3.0 * u * u * t * c1.x + 3.0 * u * t * t * c2.x + t * t * t * p1.x;
        let y =
            u * u * u * p0.y + 3.0 * u * u * t * c1.y + 3.0 * u * t * t * c2.y + t * t * t * p1.y;
        out.push(Vec2::new(x, y));
    }
}

fn parse_svg_path(d: &str) -> Result<Vec<Vec<Vec2>>> {
    let mut tokenizer = PathTokenizer::new(d);
    let mut subpaths: Vec<Vec<Vec2>> = Vec::new();
    let mut current_subpath: Vec<Vec2> = Vec::new();
    let mut current = Vec2::zero();
    let mut start = Vec2::zero();
    let mut last_command: Option<char> = None;
    let mut last_control: Option<Vec2> = None;
    let mut last_quad_control: Option<Vec2> = None;
    while let Some(command) = tokenizer.next_command() {
        let mut active = command;
        // A command with repeated coordinate groups is handled by looping while numbers remain.
        let mut first_group = true;
        loop {
            if !first_group && !tokenizer.has_number() {
                break;
            }
            match active {
                'M' | 'm' => {
                    let Some(x) = tokenizer.next_number() else {
                        break;
                    };
                    let Some(y) = tokenizer.next_number() else {
                        break;
                    };
                    let p = if active == 'm' {
                        current + Vec2::new(x, y)
                    } else {
                        Vec2::new(x, y)
                    };
                    if !current_subpath.is_empty() {
                        subpaths.push(std::mem::take(&mut current_subpath));
                    }
                    current = p;
                    start = p;
                    current_subpath.push(p);
                    // Subsequent pairs after M are implicit line-to commands.
                    active = if active == 'm' { 'l' } else { 'L' };
                    last_control = None;
                    last_quad_control = None;
                }
                'L' | 'l' => {
                    let Some(x) = tokenizer.next_number() else {
                        break;
                    };
                    let Some(y) = tokenizer.next_number() else {
                        break;
                    };
                    let p = if active == 'l' {
                        current + Vec2::new(x, y)
                    } else {
                        Vec2::new(x, y)
                    };
                    current_subpath.push(p);
                    current = p;
                    last_control = None;
                    last_quad_control = None;
                }
                'H' | 'h' => {
                    let Some(x) = tokenizer.next_number() else {
                        break;
                    };
                    let p = if active == 'h' {
                        Vec2::new(current.x + x, current.y)
                    } else {
                        Vec2::new(x, current.y)
                    };
                    current_subpath.push(p);
                    current = p;
                    last_control = None;
                    last_quad_control = None;
                }
                'V' | 'v' => {
                    let Some(y) = tokenizer.next_number() else {
                        break;
                    };
                    let p = if active == 'v' {
                        Vec2::new(current.x, current.y + y)
                    } else {
                        Vec2::new(current.x, y)
                    };
                    current_subpath.push(p);
                    current = p;
                    last_control = None;
                    last_quad_control = None;
                }
                'C' | 'c' => {
                    let Some(x1) = tokenizer.next_number() else {
                        break;
                    };
                    let Some(y1) = tokenizer.next_number() else {
                        break;
                    };
                    let Some(x2) = tokenizer.next_number() else {
                        break;
                    };
                    let Some(y2) = tokenizer.next_number() else {
                        break;
                    };
                    let Some(x) = tokenizer.next_number() else {
                        break;
                    };
                    let Some(y) = tokenizer.next_number() else {
                        break;
                    };
                    let relative = active == 'c';
                    let base = if relative { current } else { Vec2::zero() };
                    let c1 = base + Vec2::new(x1, y1);
                    let c2 = base + Vec2::new(x2, y2);
                    let p = base + Vec2::new(x, y);
                    sample_cubic(current, c1, c2, p, 20, &mut current_subpath);
                    last_control = Some(c2);
                    last_quad_control = None;
                    current = p;
                }
                'S' | 's' => {
                    let Some(x2) = tokenizer.next_number() else {
                        break;
                    };
                    let Some(y2) = tokenizer.next_number() else {
                        break;
                    };
                    let Some(x) = tokenizer.next_number() else {
                        break;
                    };
                    let Some(y) = tokenizer.next_number() else {
                        break;
                    };
                    let base = if active == 's' { current } else { Vec2::zero() };
                    let c1 = match last_control {
                        Some(prev) if matches!(last_command, Some('C' | 'c' | 'S' | 's')) => {
                            current * 2.0 - prev
                        }
                        _ => current,
                    };
                    let c2 = base + Vec2::new(x2, y2);
                    let p = base + Vec2::new(x, y);
                    sample_cubic(current, c1, c2, p, 20, &mut current_subpath);
                    last_control = Some(c2);
                    last_quad_control = None;
                    current = p;
                }
                'Q' | 'q' => {
                    let Some(x1) = tokenizer.next_number() else {
                        break;
                    };
                    let Some(y1) = tokenizer.next_number() else {
                        break;
                    };
                    let Some(x) = tokenizer.next_number() else {
                        break;
                    };
                    let Some(y) = tokenizer.next_number() else {
                        break;
                    };
                    let base = if active == 'q' { current } else { Vec2::zero() };
                    let control = base + Vec2::new(x1, y1);
                    let p = base + Vec2::new(x, y);
                    sample_quadratic(current, control, p, 16, &mut current_subpath);
                    last_quad_control = Some(control);
                    last_control = None;
                    current = p;
                }
                'T' | 't' => {
                    let Some(x) = tokenizer.next_number() else {
                        break;
                    };
                    let Some(y) = tokenizer.next_number() else {
                        break;
                    };
                    let base = if active == 't' { current } else { Vec2::zero() };
                    let control = match last_quad_control {
                        Some(prev) if matches!(last_command, Some('Q' | 'q' | 'T' | 't')) => {
                            current * 2.0 - prev
                        }
                        _ => current,
                    };
                    let p = base + Vec2::new(x, y);
                    sample_quadratic(current, control, p, 16, &mut current_subpath);
                    last_quad_control = Some(control);
                    last_control = None;
                    current = p;
                }
                'A' | 'a' => {
                    // Arcs are sampled as a straight line between endpoints; rare in sketches.
                    let mut last = 0.0;
                    for _ in 0..7 {
                        let Some(value) = tokenizer.next_number() else {
                            break;
                        };
                        last = value;
                    }
                    let p = if active == 'a' {
                        current + Vec2::new(last, 0.0)
                    } else {
                        Vec2::new(last, current.y)
                    };
                    current_subpath.push(p);
                    current = p;
                    last_control = None;
                    last_quad_control = None;
                }
                'Z' | 'z' => {
                    if !current_subpath.is_empty() {
                        current_subpath.push(start);
                        subpaths.push(std::mem::take(&mut current_subpath));
                    }
                    current = start;
                    last_control = None;
                    last_quad_control = None;
                    break;
                }
                _ => break,
            }
            last_command = Some(command);
            first_group = false;
            if matches!(command, 'Z' | 'z') {
                break;
            }
        }
    }
    if !current_subpath.is_empty() {
        subpaths.push(current_subpath);
    }
    if subpaths.is_empty() {
        return Err(MuslinError::InvalidPattern(
            "SVG path has no drawable commands".to_owned(),
        ));
    }
    Ok(subpaths)
}

// ---------------------------------------------------------------------------
// PNG decoding (built-in, no external image crate)
// ---------------------------------------------------------------------------

struct PngImage {
    width: usize,
    height: usize,
    luma: Vec<u8>,
    alpha: Vec<u8>,
    has_alpha: bool,
}

fn read_u32_be(data: &[u8], offset: usize) -> Option<u32> {
    Some(
        ((*data.get(offset)? as u32) << 24)
            | ((*data.get(offset + 1)? as u32) << 16)
            | ((*data.get(offset + 2)? as u32) << 8)
            | (*data.get(offset + 3)? as u32),
    )
}

fn decode_png(bytes: &[u8]) -> Result<PngImage> {
    const SIGNATURE: &[u8; 8] = b"\x89PNG\r\n\x1a\n";
    if bytes.len() < 8 || &bytes[..8] != SIGNATURE {
        return Err(MuslinError::InvalidPattern(
            "PNG sketch does not start with the PNG signature".to_owned(),
        ));
    }
    let mut offset = 8usize;
    let mut width = 0usize;
    let mut height = 0usize;
    let mut bit_depth = 0u8;
    let mut color_type = 0u8;
    let mut interlace = 0u8;
    let mut idat: Vec<u8> = Vec::new();
    while offset + 8 <= bytes.len() {
        let length = read_u32_be(bytes, offset).unwrap_or(0) as usize;
        let kind = &bytes[offset + 4..offset + 8];
        let data_start = offset + 8;
        let data_end = data_start.saturating_add(length);
        if data_end + 4 > bytes.len() {
            break;
        }
        let data = &bytes[data_start..data_end];
        match kind {
            b"IHDR" => {
                if data.len() < 13 {
                    return Err(MuslinError::InvalidPattern(
                        "PNG IHDR chunk is truncated".to_owned(),
                    ));
                }
                width = read_u32_be(data, 0).unwrap_or(0) as usize;
                height = read_u32_be(data, 4).unwrap_or(0) as usize;
                bit_depth = data[8];
                color_type = data[9];
                interlace = data[12];
            }
            b"IDAT" => idat.extend_from_slice(data),
            b"IEND" => break,
            _ => {}
        }
        offset = data_end + 4;
    }
    if width == 0 || height == 0 {
        return Err(MuslinError::InvalidPattern(
            "PNG sketch has no IHDR dimensions".to_owned(),
        ));
    }
    if width > 8192 || height > 8192 || width * height > 16_000_000 {
        return Err(MuslinError::InvalidPattern(
            "PNG sketch is too large (maximum 8192 px per side and 16 megapixels)".to_owned(),
        ));
    }
    if bit_depth != 8 {
        return Err(MuslinError::InvalidPattern(format!(
            "PNG sketch bit depth {bit_depth} is not supported (use 8-bit PNG)"
        )));
    }
    if interlace != 0 {
        return Err(MuslinError::InvalidPattern(
            "interlaced PNG sketches are not supported (save a non-interlaced PNG)".to_owned(),
        ));
    }
    let channels = match color_type {
        0 => 1usize,
        2 => 3,
        4 => 2,
        6 => 4,
        other => {
            return Err(MuslinError::InvalidPattern(format!(
                "PNG colour type {other} is not supported (use grayscale, RGB, grayscale+alpha, or RGBA)"
            )))
        }
    };
    let raw = zlib_decompress(&idat)?;
    let row_bytes = width * channels;
    let expected = (row_bytes + 1) * height;
    if raw.len() < expected {
        return Err(MuslinError::InvalidPattern(format!(
            "PNG image data is truncated ({} of {} bytes)",
            raw.len(),
            expected
        )));
    }
    let mut pixels = vec![0u8; row_bytes * height];
    for y in 0..height {
        let row_start = y * (row_bytes + 1);
        let filter = raw[row_start];
        let src = &raw[row_start + 1..row_start + 1 + row_bytes];
        let dst_start = y * row_bytes;
        for x in 0..row_bytes {
            let left = if x >= channels {
                pixels[dst_start + x - channels]
            } else {
                0
            };
            let up = if y > 0 {
                pixels[dst_start - row_bytes + x]
            } else {
                0
            };
            let up_left = if x >= channels && y > 0 {
                pixels[dst_start - row_bytes + x - channels]
            } else {
                0
            };
            let predictor = match filter {
                0 => 0u8,
                1 => left,
                2 => up,
                3 => ((left as u16 + up as u16) / 2) as u8,
                4 => paeth(left, up, up_left),
                other => {
                    return Err(MuslinError::InvalidPattern(format!(
                        "PNG uses unsupported filter type {other}"
                    )))
                }
            };
            pixels[dst_start + x] = src[x].wrapping_add(predictor);
        }
    }
    let mut luma = vec![0u8; width * height];
    let mut alpha = vec![255u8; width * height];
    let mut has_alpha = false;
    for i in 0..width * height {
        let base = i * channels;
        let (l, a) = match color_type {
            0 => (pixels[base], 255u8),
            2 => (
                (0.299 * pixels[base] as f64
                    + 0.587 * pixels[base + 1] as f64
                    + 0.114 * pixels[base + 2] as f64) as u8,
                255u8,
            ),
            4 => (pixels[base], pixels[base + 1]),
            6 => (
                (0.299 * pixels[base] as f64
                    + 0.587 * pixels[base + 1] as f64
                    + 0.114 * pixels[base + 2] as f64) as u8,
                pixels[base + 3],
            ),
            _ => (0, 255),
        };
        luma[i] = l;
        alpha[i] = a;
        if matches!(color_type, 4 | 6) && a < 250 {
            has_alpha = true;
        }
    }
    Ok(PngImage {
        width,
        height,
        luma,
        alpha,
        has_alpha,
    })
}

fn paeth(a: u8, b: u8, c: u8) -> u8 {
    let p = a as i32 + b as i32 - c as i32;
    let pa = (p - a as i32).abs();
    let pb = (p - b as i32).abs();
    let pc = (p - c as i32).abs();
    if pa <= pb && pa <= pc {
        a
    } else if pb <= pc {
        b
    } else {
        c
    }
}

struct BitReader<'a> {
    data: &'a [u8],
    bit_pos: usize,
}

impl<'a> BitReader<'a> {
    fn new(data: &'a [u8]) -> Self {
        Self { data, bit_pos: 0 }
    }

    fn read_bit(&mut self) -> Result<u32> {
        let byte = self.bit_pos / 8;
        if byte >= self.data.len() {
            return Err(MuslinError::InvalidPattern(
                "deflate stream ended unexpectedly".to_owned(),
            ));
        }
        let bit = (self.data[byte] >> (self.bit_pos % 8)) & 1;
        self.bit_pos += 1;
        Ok(bit as u32)
    }

    fn read_bits(&mut self, count: u32) -> Result<u32> {
        let mut value = 0u32;
        for i in 0..count {
            value |= self.read_bit()? << i;
        }
        Ok(value)
    }

    fn align_byte(&mut self) {
        let rem = self.bit_pos % 8;
        if rem != 0 {
            self.bit_pos += 8 - rem;
        }
    }

    fn read_byte(&mut self) -> Result<u8> {
        let byte = self.bit_pos / 8;
        if byte >= self.data.len() {
            return Err(MuslinError::InvalidPattern(
                "deflate stored block ended unexpectedly".to_owned(),
            ));
        }
        let value = self.data[byte];
        self.bit_pos += 8;
        Ok(value)
    }
}

struct HuffmanTable {
    /// `codes[len]` holds `(canonical_code, symbol)` pairs.
    codes: Vec<Vec<(u32, u16)>>,
}

impl HuffmanTable {
    fn build(lengths: &[u8]) -> Result<Self> {
        let max_len = 15usize;
        let mut counts = vec![0u32; max_len + 1];
        for &len in lengths {
            if len as usize > max_len {
                return Err(MuslinError::InvalidPattern(
                    "invalid deflate Huffman code length".to_owned(),
                ));
            }
            if len > 0 {
                counts[len as usize] += 1;
            }
        }
        let mut next_code = vec![0u32; max_len + 1];
        let mut code = 0u32;
        for bits in 1..=max_len {
            code = (code + counts[bits - 1]) << 1;
            next_code[bits] = code;
        }
        let mut codes: Vec<Vec<(u32, u16)>> = vec![Vec::new(); max_len + 1];
        for (symbol, &len) in lengths.iter().enumerate() {
            if len == 0 {
                continue;
            }
            let l = len as usize;
            let assigned = next_code[l];
            next_code[l] += 1;
            codes[l].push((assigned, symbol as u16));
        }
        Ok(Self { codes })
    }

    fn decode(&self, reader: &mut BitReader) -> Result<u16> {
        let mut code = 0u32;
        for entries in self.codes.iter().take(16).skip(1) {
            code = (code << 1) | reader.read_bit()?;
            for &(candidate, symbol) in entries {
                if candidate == code {
                    return Ok(symbol);
                }
            }
        }
        Err(MuslinError::InvalidPattern(
            "invalid deflate Huffman code".to_owned(),
        ))
    }
}

const LENGTH_BASE: [u16; 29] = [
    3, 4, 5, 6, 7, 8, 9, 10, 11, 13, 15, 17, 19, 23, 27, 31, 35, 43, 51, 59, 67, 83, 99, 115, 131,
    163, 195, 227, 258,
];
const LENGTH_EXTRA: [u8; 29] = [
    0, 0, 0, 0, 0, 0, 0, 0, 1, 1, 1, 1, 2, 2, 2, 2, 3, 3, 3, 3, 4, 4, 4, 4, 5, 5, 5, 5, 0,
];
const DIST_BASE: [u16; 30] = [
    1, 2, 3, 4, 5, 7, 9, 13, 17, 25, 33, 49, 65, 97, 129, 193, 257, 385, 513, 769, 1025, 1537,
    2049, 3073, 4097, 6145, 8193, 12289, 16385, 24577,
];
const DIST_EXTRA: [u8; 30] = [
    0, 0, 0, 0, 1, 1, 2, 2, 3, 3, 4, 4, 5, 5, 6, 6, 7, 7, 8, 8, 9, 9, 10, 10, 11, 11, 12, 12, 13,
    13,
];

fn inflate_huffman(
    reader: &mut BitReader,
    lit: &HuffmanTable,
    dist: &HuffmanTable,
    out: &mut Vec<u8>,
) -> Result<()> {
    loop {
        let symbol = lit.decode(reader)?;
        if symbol < 256 {
            out.push(symbol as u8);
        } else if symbol == 256 {
            return Ok(());
        } else if symbol <= 285 {
            let index = (symbol - 257) as usize;
            let extra = LENGTH_EXTRA[index] as u32;
            let length = LENGTH_BASE[index] as usize + reader.read_bits(extra)? as usize;
            let dist_symbol = dist.decode(reader)? as usize;
            if dist_symbol >= 30 {
                return Err(MuslinError::InvalidPattern(
                    "invalid deflate distance code".to_owned(),
                ));
            }
            let extra = DIST_EXTRA[dist_symbol] as u32;
            let distance = DIST_BASE[dist_symbol] as usize + reader.read_bits(extra)? as usize;
            if distance == 0 || distance > out.len() {
                return Err(MuslinError::InvalidPattern(
                    "deflate back-reference is out of range".to_owned(),
                ));
            }
            for _ in 0..length {
                let byte = out[out.len() - distance];
                out.push(byte);
            }
        } else {
            return Err(MuslinError::InvalidPattern(
                "invalid deflate literal/length code".to_owned(),
            ));
        }
    }
}

fn zlib_decompress(data: &[u8]) -> Result<Vec<u8>> {
    if data.len() < 6 {
        return Err(MuslinError::InvalidPattern(
            "PNG IDAT stream is too short".to_owned(),
        ));
    }
    let cmf = data[0];
    let flg = data[1];
    if cmf & 0x0f != 8 {
        return Err(MuslinError::InvalidPattern(
            "PNG IDAT is not a deflate stream".to_owned(),
        ));
    }
    if flg & 0x20 != 0 {
        return Err(MuslinError::InvalidPattern(
            "PNG IDAT uses a preset dictionary, which is not supported".to_owned(),
        ));
    }
    let mut reader = BitReader::new(&data[2..data.len().saturating_sub(4)]);
    let mut out = Vec::new();
    loop {
        let final_block = reader.read_bit()? == 1;
        let block_type = reader.read_bits(2)?;
        match block_type {
            0 => {
                reader.align_byte();
                let len = reader.read_byte()? as u16 | ((reader.read_byte()? as u16) << 8);
                let nlen = reader.read_byte()? as u16 | ((reader.read_byte()? as u16) << 8);
                if len != !nlen {
                    return Err(MuslinError::InvalidPattern(
                        "deflate stored block length check failed".to_owned(),
                    ));
                }
                for _ in 0..len {
                    out.push(reader.read_byte()?);
                }
            }
            1 => {
                let mut lit_lengths = vec![0u8; 288];
                for (i, len) in lit_lengths.iter_mut().enumerate() {
                    *len = if i <= 143 {
                        8
                    } else if i <= 255 {
                        9
                    } else if i <= 279 {
                        7
                    } else {
                        8
                    };
                }
                let dist_lengths = vec![5u8; 32];
                let lit = HuffmanTable::build(&lit_lengths)?;
                let dist = HuffmanTable::build(&dist_lengths)?;
                inflate_huffman(&mut reader, &lit, &dist, &mut out)?;
            }
            2 => {
                let hlit = reader.read_bits(5)? as usize + 257;
                let hdist = reader.read_bits(5)? as usize + 1;
                let hclen = reader.read_bits(4)? as usize + 4;
                let order = [
                    16u8, 17, 18, 0, 8, 7, 9, 6, 10, 5, 11, 4, 12, 3, 13, 2, 14, 1, 15,
                ];
                let mut code_lengths = vec![0u8; 19];
                for &idx in order.iter().take(hclen) {
                    code_lengths[idx as usize] = reader.read_bits(3)? as u8;
                }
                let code_table = HuffmanTable::build(&code_lengths)?;
                let total = hlit + hdist;
                let mut lengths = Vec::with_capacity(total);
                while lengths.len() < total {
                    let symbol = code_table.decode(&mut reader)?;
                    match symbol {
                        0..=15 => lengths.push(symbol as u8),
                        16 => {
                            let Some(&prev) = lengths.last() else {
                                return Err(MuslinError::InvalidPattern(
                                    "deflate repeat code with no previous length".to_owned(),
                                ));
                            };
                            let repeat = reader.read_bits(2)? as usize + 3;
                            for _ in 0..repeat {
                                lengths.push(prev);
                            }
                        }
                        17 => {
                            let repeat = reader.read_bits(3)? as usize + 3;
                            lengths.extend(std::iter::repeat_n(0, repeat));
                        }
                        18 => {
                            let repeat = reader.read_bits(7)? as usize + 11;
                            lengths.extend(std::iter::repeat_n(0, repeat));
                        }
                        _ => {
                            return Err(MuslinError::InvalidPattern(
                                "invalid deflate code-length symbol".to_owned(),
                            ))
                        }
                    }
                }
                if lengths.len() != total {
                    return Err(MuslinError::InvalidPattern(
                        "deflate code lengths do not match header counts".to_owned(),
                    ));
                }
                let lit = HuffmanTable::build(&lengths[..hlit])?;
                let dist = HuffmanTable::build(&lengths[hlit..])?;
                inflate_huffman(&mut reader, &lit, &dist, &mut out)?;
            }
            _ => {
                return Err(MuslinError::InvalidPattern(
                    "invalid deflate block type".to_owned(),
                ))
            }
        }
        if final_block {
            break;
        }
    }
    Ok(out)
}

fn trace_png_contours(bytes: &[u8]) -> Result<Vec<TracedContour>> {
    let image = decode_png(bytes)?;
    let w = image.width;
    let h = image.height;
    let n = w * h;
    let border = border_luma(&image);
    let mut mask = vec![false; n];
    let mut foreground_count = 0usize;
    if image.has_alpha {
        for i in 0..n {
            if image.alpha[i] > 128 {
                mask[i] = true;
                foreground_count += 1;
            }
        }
    } else {
        for i in 0..n {
            let diff = (image.luma[i] as i32 - border as i32).abs();
            if diff > 48 {
                mask[i] = true;
                foreground_count += 1;
            }
        }
    }
    // Edge detection with a Sobel gradient, used when the tonal threshold finds nothing (for
    // example a light garment outline on a mid-grey background).
    if foreground_count < n / 500 {
        let gradient = sobel_mask(&image.luma, w, h, 90);
        mask = gradient;
        foreground_count = mask.iter().filter(|m| **m).count();
    }
    if foreground_count < 16 {
        return Err(MuslinError::InvalidPattern(
            "PNG sketch has no visible outline or shape (try a darker outline on a plain background)"
                .to_owned(),
        ));
    }
    // Close one-pixel gaps so contour following stays on a connected boundary.
    let dilated = dilate(&mask, w, h);
    // Trace the two largest connected components (8-connectivity): front and back outlines on
    // one sheet. Each component is traced on its own so a stroked outline's inner hole cannot
    // be mistaken for the second piece.
    let components = trace_components(&dilated, w, h, 2);
    let mut traced: Vec<(f64, TracedContour)> = Vec::with_capacity(components.len());
    for component in components {
        let Ok(loop_points) = trace_boundary_loop(&component, w, h) else {
            continue;
        };
        let contour_points = loop_points.len();
        let points = loop_points
            .into_iter()
            .map(|p| Vec2::new(p.0 as f64, p.1 as f64))
            .collect::<Vec<_>>();
        let (min_x, max_x, _, _) = bounds(&points);
        traced.push((
            (min_x + max_x) * 0.5,
            TracedContour {
                points,
                source_width: w as f64,
                source_height: h as f64,
                format: "png".to_owned(),
                contour_points,
            },
        ));
    }
    if traced.is_empty() {
        return Err(MuslinError::InvalidPattern(
            "could not trace a closed contour from the PNG sketch".to_owned(),
        ));
    }
    traced.sort_by(|a, b| a.0.partial_cmp(&b.0).unwrap_or(std::cmp::Ordering::Equal));
    Ok(traced.into_iter().map(|(_, contour)| contour).collect())
}

/// Return up to `limit` connected components of `mask` (8-connectivity), largest first.
fn trace_components(mask: &[bool], w: usize, h: usize, limit: usize) -> Vec<Vec<bool>> {
    let mut label = vec![0u32; w * h];
    let mut sizes: Vec<usize> = vec![0];
    let mut next_label = 1u32;
    let mut stack: Vec<(usize, usize)> = Vec::new();
    for y in 0..h {
        for x in 0..w {
            let idx = y * w + x;
            if !mask[idx] || label[idx] != 0 {
                continue;
            }
            let current = next_label;
            next_label += 1;
            let mut size = 0usize;
            label[idx] = current;
            stack.push((x, y));
            while let Some((cx, cy)) = stack.pop() {
                size += 1;
                for dy in -1isize..=1 {
                    for dx in -1isize..=1 {
                        if dx == 0 && dy == 0 {
                            continue;
                        }
                        let nx = cx as isize + dx;
                        let ny = cy as isize + dy;
                        if nx < 0 || ny < 0 || nx >= w as isize || ny >= h as isize {
                            continue;
                        }
                        let ni = ny as usize * w + nx as usize;
                        if mask[ni] && label[ni] == 0 {
                            label[ni] = current;
                            stack.push((nx as usize, ny as usize));
                        }
                    }
                }
            }
            sizes.push(size);
        }
    }
    let mut ranked: Vec<(u32, usize)> = sizes
        .iter()
        .enumerate()
        .skip(1)
        .map(|(label, size)| (label as u32, *size))
        .collect();
    ranked.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(&b.0)));
    ranked.truncate(limit.max(1));
    ranked
        .into_iter()
        .map(|(component_label, _)| {
            label
                .iter()
                .map(|l| *l == component_label && component_label != 0)
                .collect()
        })
        .collect()
}

fn border_luma(image: &PngImage) -> u8 {
    let w = image.width;
    let h = image.height;
    let mut values = Vec::new();
    for x in 0..w {
        values.push(image.luma[x]);
        values.push(image.luma[(h - 1) * w + x]);
    }
    for y in 0..h {
        values.push(image.luma[y * w]);
        values.push(image.luma[y * w + w - 1]);
    }
    values.sort_unstable();
    values[values.len() / 2]
}

fn sobel_mask(luma: &[u8], w: usize, h: usize, threshold: i32) -> Vec<bool> {
    let mut mask = vec![false; w * h];
    let at = |x: isize, y: isize| -> i32 {
        let cx = x.clamp(0, w as isize - 1) as usize;
        let cy = y.clamp(0, h as isize - 1) as usize;
        luma[cy * w + cx] as i32
    };
    for y in 1..h.saturating_sub(1) {
        for x in 1..w.saturating_sub(1) {
            let xi = x as isize;
            let yi = y as isize;
            let gx = -at(xi - 1, yi - 1) - 2 * at(xi - 1, yi) - at(xi - 1, yi + 1)
                + at(xi + 1, yi - 1)
                + 2 * at(xi + 1, yi)
                + at(xi + 1, yi + 1);
            let gy = -at(xi - 1, yi - 1) - 2 * at(xi, yi - 1) - at(xi + 1, yi - 1)
                + at(xi - 1, yi + 1)
                + 2 * at(xi, yi + 1)
                + at(xi + 1, yi + 1);
            if gx.abs() + gy.abs() > threshold {
                mask[y * w + x] = true;
            }
        }
    }
    mask
}

fn dilate(mask: &[bool], w: usize, h: usize) -> Vec<bool> {
    let mut out = mask.to_vec();
    for y in 0..h {
        for x in 0..w {
            if !mask[y * w + x] {
                continue;
            }
            for dy in -1isize..=1 {
                for dx in -1isize..=1 {
                    let nx = x as isize + dx;
                    let ny = y as isize + dy;
                    if nx >= 0 && ny >= 0 && nx < w as isize && ny < h as isize {
                        out[ny as usize * w + nx as usize] = true;
                    }
                }
            }
        }
    }
    out
}

fn trace_boundary_loop(mask: &[bool], w: usize, h: usize) -> Result<Vec<(i32, i32)>> {
    let is_object = |x: isize, y: isize| -> bool {
        x >= 0 && y >= 0 && x < w as isize && y < h as isize && mask[y as usize * w + x as usize]
    };
    // Directed boundary edges with the object pixel on the left.
    let mut edges: HashMap<(i32, i32), Vec<(i32, i32)>> = HashMap::new();
    for y in 0..h {
        for x in 0..w {
            if !mask[y * w + x] {
                continue;
            }
            let xi = x as i32;
            let yi = y as i32;
            if !is_object(xi as isize, yi as isize - 1) {
                edges.entry((xi, yi)).or_default().push((xi + 1, yi));
            }
            if !is_object(xi as isize + 1, yi as isize) {
                edges
                    .entry((xi + 1, yi))
                    .or_default()
                    .push((xi + 1, yi + 1));
            }
            if !is_object(xi as isize, yi as isize + 1) {
                edges
                    .entry((xi + 1, yi + 1))
                    .or_default()
                    .push((xi, yi + 1));
            }
            if !is_object(xi as isize - 1, yi as isize) {
                edges.entry((xi, yi + 1)).or_default().push((xi, yi));
            }
        }
    }
    let mut visited_starts: HashSet<((i32, i32), usize)> = HashSet::new();
    let mut best_loop: Vec<(i32, i32)> = Vec::new();
    let mut best_area = 0i64;
    let starts: Vec<(i32, i32)> = edges.keys().copied().collect();
    for start in starts {
        let count = edges.get(&start).map(|v| v.len()).unwrap_or(0);
        for edge_index in 0..count {
            if visited_starts.contains(&(start, edge_index)) {
                continue;
            }
            let mut path = vec![start];
            let mut current = start;
            let mut chosen_index = edge_index;
            let mut steps = 0usize;
            let limit = w * h * 4 + 16;
            while let Some(nexts) = edges.get(&current) {
                let Some(&next) = nexts.get(chosen_index) else {
                    break;
                };
                visited_starts.insert((current, chosen_index));
                if next == start {
                    break;
                }
                // Choose the next outgoing edge. At ambiguous diagonal vertices prefer the
                // leftmost turn around the object, which keeps the boundary simple.
                let Some(nexts2) = edges.get(&next) else {
                    break;
                };
                let mut picked = None;
                let incoming = (next.0 - current.0, next.1 - current.1);
                let priority = |dir: (i32, i32)| -> i32 {
                    // Prefer turning right relative to incoming edge in screen coordinates.
                    match (incoming, dir) {
                        ((1, 0), (0, 1)) => 0,
                        ((1, 0), (1, 0)) => 1,
                        ((1, 0), (-1, 0)) => 2,
                        ((1, 0), (0, -1)) => 3,
                        ((0, 1), (-1, 0)) => 0,
                        ((0, 1), (0, 1)) => 1,
                        ((0, 1), (0, -1)) => 2,
                        ((0, 1), (1, 0)) => 3,
                        ((-1, 0), (0, -1)) => 0,
                        ((-1, 0), (-1, 0)) => 1,
                        ((-1, 0), (1, 0)) => 2,
                        ((-1, 0), (0, 1)) => 3,
                        ((0, -1), (1, 0)) => 0,
                        ((0, -1), (0, -1)) => 1,
                        ((0, -1), (0, 1)) => 2,
                        ((0, -1), (-1, 0)) => 3,
                        _ => 10,
                    }
                };
                for (candidate_index, target) in nexts2.iter().enumerate() {
                    let dir = (target.0 - next.0, target.1 - next.1);
                    let score = priority(dir);
                    let better = match picked {
                        None => true,
                        Some((best_score, best_index)) => {
                            score < best_score
                                || (score == best_score && candidate_index < best_index)
                        }
                    };
                    if better {
                        picked = Some((score, candidate_index));
                    }
                }
                let Some((_, index)) = picked else { break };
                if visited_starts.contains(&(next, index)) {
                    break;
                }
                current = next;
                chosen_index = index;
                path.push(current);
                steps += 1;
                if steps > limit {
                    break;
                }
            }
            if path.len() < 4 {
                continue;
            }
            let mut area2 = 0i64;
            for i in 0..path.len() {
                let a = path[i];
                let b = path[(i + 1) % path.len()];
                area2 += a.0 as i64 * b.1 as i64 - b.0 as i64 * a.1 as i64;
            }
            let area = area2.abs() / 2;
            if area > best_area {
                best_area = area;
                best_loop = path;
            }
        }
    }
    if best_loop.len() < 4 {
        return Err(MuslinError::InvalidPattern(
            "could not trace a closed contour from the PNG sketch".to_owned(),
        ));
    }
    Ok(best_loop)
}
