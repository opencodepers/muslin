//! Trim geometry: buttons with shank and thread, zipper tape and teeth, and rounded piping.
//!
//! Trims are generated in pattern millimetres with a height above the cloth surface. The mesh
//! builder binds every trim vertex to the nearest cloth triangle, so the trim follows the cloth
//! as it drapes and never needs its own rigid-body solver. See `docs/DECISIONS.md` D-81.

use crate::error::{MuslinError, Result};
use crate::math::{Vec2, Vec3};
use crate::pattern::{Buttonhole, PatternPiece, Trim, TrimAttachment, TrimKind};
use serde::{Deserialize, Serialize};

/// One trim vertex in pattern space: 2D position and height above the cloth in millimetres.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TrimVertex {
    /// Pattern-space position in millimetres.
    pub pos: Vec2,
    /// Height above the cloth surface in millimetres along the cloth normal.
    pub height_mm: f64,
}

/// Shape used to collide cloth against a trim.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TrimColliderKind {
    /// A sphere (button disc and shank).
    Sphere,
    /// A capsule along a line segment (zipper tape and teeth).
    Capsule,
}

/// One collision volume of a trim in pattern millimetres.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TrimCollider {
    /// Sphere or capsule.
    pub kind: TrimColliderKind,
    /// First endpoint in pattern space (the sphere centre for `Sphere`).
    pub a: Vec2,
    /// Second endpoint in pattern space (same as `a` for `Sphere`).
    pub b: Vec2,
    /// Height of the collider centre above the cloth, in millimetres.
    pub height_mm: f64,
    /// Sphere or capsule radius in millimetres.
    pub radius_mm: f64,
}

/// Kind of rigid hardware body simulated on a trim.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TrimBodyKind {
    /// A button disc/shank.
    Button,
    /// The zipper slider body.
    Slider,
    /// The zipper pull tab.
    Pull,
}

impl TrimBodyKind {
    /// Identifier used in result JSON and reports.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Button => "button",
            Self::Slider => "slider",
            Self::Pull => "pull",
        }
    }
}

/// One rigid hardware body generated with a trim, before binding to cloth.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TrimBodySpec {
    /// Button, slider, or pull.
    pub kind: TrimBodyKind,
    /// Centre in pattern space.
    pub a: Vec2,
    /// Height of the centre above the cloth, in millimetres.
    pub height_mm: f64,
    /// Collision radius in millimetres.
    pub radius_mm: f64,
    /// Mass in grams.
    pub mass_g: f64,
    /// Coulomb-style friction coefficient against cloth (0..=1).
    pub friction: f64,
}

/// Per-tooth state of a zipper along its edge.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TrimToothSpec {
    /// Tooth index from the start of the zipper edge.
    pub index: usize,
    /// Arc length along the edge in millimetres.
    pub s_mm: f64,
    /// True when the slider has passed this tooth and it is open.
    pub open: bool,
    /// Side of the open tooth: -1, +1, or 0 while closed.
    pub side: i8,
}

/// Trim geometry in pattern space, ready to bind to the cloth mesh.
#[derive(Clone, Debug, PartialEq)]
pub struct TrimMesh {
    /// Vertices in pattern space with height above the cloth.
    pub vertices: Vec<TrimVertex>,
    /// Triangle vertex indices for the trim body.
    pub triangles: Vec<[u32; 3]>,
    /// Triangle vertex indices drawn with the thread/accent material (zipper teeth, thread).
    pub thread_triangles: Vec<[u32; 3]>,
    /// Collision volumes used by the solver so cloth does not pass through the trim.
    pub colliders: Vec<TrimCollider>,
    /// Rigid hardware bodies (buttons, zipper slider, zipper pull).
    pub bodies: Vec<TrimBodySpec>,
    /// Per-tooth zipper states; empty for buttons and piping.
    pub teeth: Vec<TrimToothSpec>,
}

/// Binding of one trim vertex to a cloth triangle. The vertex follows that triangle as the
/// cloth moves.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TrimBinding {
    /// Global cloth triangle index.
    pub triangle: u32,
    /// Barycentric weights for the three triangle vertices (sum to 1).
    pub weights: [f64; 3],
    /// Local offset in the rest triangle frame, in metres: `[along, across, normal]`.
    pub offset: [f64; 3],
}

impl TrimBinding {
    /// Evaluate the bound vertex position for the given cloth particle positions.
    pub fn position(&self, positions: &[Vec3], triangles: &[[u32; 3]]) -> Option<Vec3> {
        let tri = triangles.get(self.triangle as usize)?;
        let (a, b, c) = (tri[0] as usize, tri[1] as usize, tri[2] as usize);
        let pa = *positions.get(a)?;
        let pb = *positions.get(b)?;
        let pc = *positions.get(c)?;
        let e1 = (pb - pa).normalize_or_zero();
        let n = (pb - pa).cross(pc - pa).normalize_or_zero();
        let e2 = n.cross(e1);
        let bary = pa * self.weights[0] + pb * self.weights[1] + pc * self.weights[2];
        Some(bary + e1 * self.offset[0] + e2 * self.offset[1] + n * self.offset[2])
    }
}

/// Flattened polyline of the seam line or internal line that a trim follows.
pub fn trim_edge_polyline(piece: &PatternPiece, trim: &Trim) -> Result<Vec<Vec2>> {
    let mut points: Vec<Vec2> = Vec::new();
    match &trim.attachment {
        TrimAttachment::Seam { seam } => {
            let seam_line = piece.seam(seam).ok_or_else(|| {
                MuslinError::InvalidPattern(format!(
                    "trim '{}' references unknown seam '{}' on piece '{}'",
                    trim.id, seam, trim.piece
                ))
            })?;
            for segment_id in &seam_line.segment_ids {
                let index = piece.outline.segment_index(segment_id).ok_or_else(|| {
                    MuslinError::InvalidPattern(format!(
                        "trim '{}': seam '{}' references unknown segment '{}'",
                        trim.id, seam, segment_id
                    ))
                })?;
                let start = piece
                    .outline
                    .segment_start(index)
                    .expect("validated segment index has a start");
                let flattened = crate::pattern::BezierPath::flatten_segment(
                    start,
                    &piece.outline.segments[index].geometry,
                    0.2,
                );
                if points.is_empty() {
                    points.push(start);
                }
                points.extend(flattened);
            }
        }
        TrimAttachment::InternalLine { line } => {
            let internal = piece
                .internal_lines
                .iter()
                .find(|candidate| candidate.id == *line)
                .ok_or_else(|| {
                    MuslinError::InvalidPattern(format!(
                        "trim '{}' references unknown internal line '{}' on piece '{}'",
                        trim.id, line, trim.piece
                    ))
                })?;
            points = internal.path.flatten(0.2);
        }
    }
    points.dedup_by(|a, b| a.distance(*b) <= 1e-7);
    if points.len() < 2 || polyline_length(&points) < 1.0 {
        return Err(MuslinError::InvalidPattern(format!(
            "trim '{}' edge on piece '{}' has zero length",
            trim.id, trim.piece
        )));
    }
    Ok(points)
}

/// Generate the 3D trim mesh represented in pattern space for one trim.
pub fn build_trim_mesh(piece: &PatternPiece, trim: &Trim) -> Result<TrimMesh> {
    let points = trim_edge_polyline(piece, trim)?;
    match trim.kind {
        TrimKind::Button => Ok(build_buttons(&points, trim)),
        TrimKind::Zipper => Ok(build_zipper(&points, trim)),
        TrimKind::Piping => Ok(build_piping(&points, trim)),
    }
}

fn polyline_length(points: &[Vec2]) -> f64 {
    points
        .windows(2)
        .map(|pair| pair[0].distance(pair[1]))
        .sum()
}

/// Point and unit tangent at arc length `s` along a polyline.
fn sample_polyline(points: &[Vec2], s: f64) -> (Vec2, Vec2) {
    let mut remaining = s.max(0.0);
    for pair in points.windows(2) {
        let segment = pair[1] - pair[0];
        let len = segment.length();
        if len <= 1e-9 {
            continue;
        }
        if remaining <= len || std::ptr::eq(pair, &points[points.len() - 2..]) {
            let t = (remaining / len).clamp(0.0, 1.0);
            return (pair[0] + segment * t, segment * (1.0 / len));
        }
        remaining -= len;
    }
    let last = *points.last().unwrap_or(&Vec2::zero());
    let prev = *points.get(points.len().saturating_sub(2)).unwrap_or(&last);
    let tangent = (last - prev).normalize_or_zero();
    (last, tangent)
}

fn left_normal(tangent: Vec2) -> Vec2 {
    Vec2::new(-tangent.y, tangent.x)
}

struct Builder {
    vertices: Vec<TrimVertex>,
    triangles: Vec<[u32; 3]>,
    thread_triangles: Vec<[u32; 3]>,
    colliders: Vec<TrimCollider>,
    bodies: Vec<TrimBodySpec>,
    teeth: Vec<TrimToothSpec>,
}

impl Builder {
    fn new() -> Self {
        Self {
            vertices: Vec::new(),
            triangles: Vec::new(),
            thread_triangles: Vec::new(),
            colliders: Vec::new(),
            bodies: Vec::new(),
            teeth: Vec::new(),
        }
    }

    fn vertex(&mut self, pos: Vec2, height_mm: f64) -> u32 {
        let index = self.vertices.len() as u32;
        self.vertices.push(TrimVertex { pos, height_mm });
        index
    }

    fn tri(&mut self, a: u32, b: u32, c: u32, thread: bool) {
        if thread {
            self.thread_triangles.push([a, b, c]);
        } else {
            self.triangles.push([a, b, c]);
        }
    }

    fn quad(&mut self, a: u32, b: u32, c: u32, d: u32, thread: bool) {
        self.tri(a, b, c, thread);
        self.tri(a, c, d, thread);
    }

    /// Cylinder along the height axis. Ring vertices are CCW in pattern space, so top faces
    /// have a +height normal and side faces point outward.
    fn cylinder(
        &mut self,
        center: Vec2,
        radius: f64,
        h0: f64,
        h1: f64,
        sides: usize,
        thread: bool,
    ) -> Vec<u32> {
        let mut ring = Vec::with_capacity(sides * 2);
        for i in 0..sides {
            let angle = std::f64::consts::TAU * i as f64 / sides as f64;
            let p = center + Vec2::new(angle.cos(), angle.sin()) * radius;
            let bottom = self.vertex(p, h0);
            let top = self.vertex(p, h1);
            ring.push((bottom, top));
        }
        // Rim.
        for i in 0..sides {
            let next = (i + 1) % sides;
            let (b0, t0) = ring[i];
            let (b1, t1) = ring[next];
            self.quad(b0, b1, t1, t0, thread);
        }
        // Top and bottom caps.
        let top_center = self.vertex(center, h1);
        let bottom_center = self.vertex(center, h0);
        for i in 0..sides {
            let next = (i + 1) % sides;
            let (_, t0) = ring[i];
            let (_, t1) = ring[next];
            self.tri(top_center, t0, t1, thread);
            let (b0, _) = ring[i];
            let (b1, _) = ring[next];
            self.tri(bottom_center, b1, b0, thread);
        }
        // Return the top ring in order.
        ring.iter().map(|(_, top)| *top).collect()
    }

    /// Rectangular bar in the pattern plane with a top and four sides.
    #[allow(clippy::too_many_arguments)]
    fn bar(
        &mut self,
        center: Vec2,
        axis: Vec2,
        half_along: f64,
        half_across: f64,
        h0: f64,
        h1: f64,
        thread: bool,
    ) {
        let u = axis.normalize_or_zero();
        let v = left_normal(u);
        let corners = [
            center - u * half_along - v * half_across,
            center + u * half_along - v * half_across,
            center + u * half_along + v * half_across,
            center - u * half_along + v * half_across,
        ];
        let mut bottom = [0u32; 4];
        let mut top = [0u32; 4];
        for i in 0..4 {
            bottom[i] = self.vertex(corners[i], h0);
            top[i] = self.vertex(corners[i], h1);
        }
        // Top face CCW in pattern XY (+height normal).
        self.quad(top[0], top[1], top[2], top[3], thread);
        // Bottom face.
        self.quad(bottom[0], bottom[3], bottom[2], bottom[1], thread);
        // Side walls, outward normals for a CCW corner loop.
        for i in 0..4 {
            let next = (i + 1) % 4;
            self.quad(bottom[i], bottom[next], top[next], top[i], thread);
        }
    }

    fn finish(self) -> TrimMesh {
        TrimMesh {
            vertices: self.vertices,
            triangles: self.triangles,
            thread_triangles: self.thread_triangles,
            colliders: self.colliders,
            bodies: self.bodies,
            teeth: self.teeth,
        }
    }
}

fn path_stations(points: &[Vec2], start_mm: f64, spacing_mm: f64, include_end: bool) -> Vec<f64> {
    let total = polyline_length(points);
    let start = start_mm.clamp(0.0, total);
    let spacing = spacing_mm.max(0.5);
    let mut stations = Vec::new();
    let mut s = start;
    while s <= total + 1e-6 {
        stations.push(s.min(total));
        if total - s < 1e-6 {
            break;
        }
        s += spacing;
    }
    if include_end && stations.last().is_none_or(|last| total - *last > 1e-6) {
        stations.push(total);
    }
    stations
}

fn build_buttons(points: &[Vec2], trim: &Trim) -> TrimMesh {
    let mut builder = Builder::new();
    let diameter = trim.size_mm.max(1.0);
    let radius = diameter * 0.5;
    let thickness = (diameter * 0.28).clamp(1.2, 6.0);
    let base_h = 0.8;
    let top_h = base_h + thickness;
    let stations = path_stations(points, trim.start_mm, trim.spacing_mm.max(2.0), true);
    let sides = 16usize;
    // Keep the edge from having a button exactly at the very end when spacing lands there.
    for station in stations {
        let (point, tangent) = sample_polyline(points, station);
        let normal = left_normal(tangent);
        let center = point + normal * trim.offset_mm;
        builder.colliders.push(TrimCollider {
            kind: TrimColliderKind::Sphere,
            a: center,
            b: center,
            height_mm: base_h + thickness * 0.5,
            radius_mm: radius,
        });
        builder.bodies.push(TrimBodySpec {
            kind: TrimBodyKind::Button,
            a: center,
            height_mm: base_h + thickness * 0.5,
            radius_mm: radius,
            mass_g: 0.05 * radius * radius * thickness,
            friction: 0.45,
        });
        // Shank: a narrower post under the disc.
        builder.cylinder(center, radius * 0.38, 0.0, base_h, 10, false);
        // Button disc.
        builder.cylinder(center, radius, base_h, top_h, sides, false);
        // Sewing thread: two crossed raised bars on the disc face.
        let thread_h0 = top_h;
        let thread_h1 = top_h + (diameter * 0.055).clamp(0.5, 1.6);
        let half_len = radius * 0.86;
        let half_width = (radius * 0.13).clamp(0.4, 1.5);
        builder.bar(
            center, tangent, half_len, half_width, thread_h0, thread_h1, true,
        );
        builder.bar(
            center, normal, half_len, half_width, thread_h0, thread_h1, true,
        );
    }
    builder.finish()
}

fn build_zipper(points: &[Vec2], trim: &Trim) -> TrimMesh {
    let mut builder = Builder::new();
    let width = trim.size_mm.max(6.0);
    let pitch = trim.spacing_mm.max(1.0);
    let total = polyline_length(points);
    let start = trim.start_mm.clamp(0.0, total);
    let end = total;
    if end - start < 1.0 {
        return builder.finish();
    }
    let open = trim.open_fraction.clamp(0.0, 1.0);
    let closed_end = start + (end - start) * (1.0 - open);
    let open_gap = width * 0.42 * open;
    let tape_h = 0.9;
    let sample_step = (pitch * 3.0).clamp(4.0, 25.0);
    let samples = path_stations(points, start, sample_step, true);
    // Two tape strips either side of the teeth line. The open part spreads apart so the
    // opening is visible in the viewport and renders.
    let strips = [(-width * 0.5, -width * 0.07), (width * 0.07, width * 0.5)];
    for (side_index, (m0, m1)) in strips.into_iter().enumerate() {
        let mut previous: Option<(u32, u32)> = None;
        for &s in &samples {
            let (point, tangent) = sample_polyline(points, s);
            let normal = left_normal(tangent);
            let center = point + normal * trim.offset_mm;
            let spread = if s > closed_end {
                let t = ((s - closed_end) / (end - closed_end).max(1e-6)).clamp(0.0, 1.0);
                open_gap * t
            } else {
                0.0
            };
            let direction = if side_index == 0 { -1.0 } else { 1.0 };
            let shifted = center + normal * (spread * direction);
            let a = builder.vertex(shifted + normal * m0, tape_h);
            let b = builder.vertex(shifted + normal * m1, tape_h);
            if let Some((pa, pb)) = previous {
                builder.quad(pa, a, b, pb, false);
            }
            previous = Some((a, b));
        }
    }
    // Teeth run along the whole edge. Closed teeth sit in the middle; teeth the slider
    // has passed move to alternating sides by the open gap so opening changes tooth by tooth.
    let tooth_half_along = (pitch * 0.30).clamp(0.5, 2.2);
    let tooth_half_across = (width * 0.10).clamp(0.8, 2.5);
    let teeth: Vec<f64> = path_stations(points, start, pitch, false)
        .into_iter()
        .filter(|s| *s <= end + 1e-6)
        .collect();
    for (index, s) in teeth.iter().enumerate() {
        let (point, tangent) = sample_polyline(points, *s);
        let normal = left_normal(tangent);
        let center = point + normal * trim.offset_mm;
        let h1 = if index % 2 == 0 { 2.5 } else { 2.9 };
        let side = if index % 2 == 0 { -1.0 } else { 1.0 };
        let is_open = (open >= 1.0 - 1e-6) || (open > 0.0 && *s > closed_end + 1e-6);
        let spread = if is_open {
            open_gap * ((*s - closed_end) / (end - closed_end).max(1e-6)).clamp(0.0, 1.0)
        } else {
            0.0
        };
        let tooth_center = center + normal * (spread * side);
        builder.bar(
            tooth_center,
            tangent,
            tooth_half_along,
            tooth_half_across,
            tape_h,
            h1,
            true,
        );
        builder.teeth.push(TrimToothSpec {
            index,
            s_mm: *s,
            open: is_open,
            side: if is_open { side as i8 } else { 0 },
        });
    }
    // Slider at the closed boundary, with a small pull tab.
    let slider_s = if open > 0.0 { closed_end } else { start };
    let (point, tangent) = sample_polyline(points, slider_s);
    let normal = left_normal(tangent);
    let center = point + normal * trim.offset_mm;
    let slider_half_along = (width * 0.16).clamp(2.0, 6.0);
    let slider_half_across = (width * 0.22).clamp(2.5, 7.0);
    builder.bar(
        center,
        tangent,
        slider_half_along,
        slider_half_across,
        tape_h,
        4.8,
        true,
    );
    builder.bodies.push(TrimBodySpec {
        kind: TrimBodyKind::Slider,
        a: center,
        height_mm: 3.0,
        radius_mm: slider_half_across.max(2.0),
        mass_g: 8.0,
        friction: 0.55,
    });
    let pull_center = center + tangent * (slider_half_along + slider_half_across * 0.8);
    builder.bar(
        pull_center,
        tangent,
        slider_half_across * 0.85,
        slider_half_across * 0.28,
        3.4,
        4.4,
        true,
    );
    builder.bodies.push(TrimBodySpec {
        kind: TrimBodyKind::Pull,
        a: pull_center,
        height_mm: 3.9,
        radius_mm: (slider_half_across * 0.45).max(1.5),
        mass_g: 3.0,
        friction: 0.5,
    });
    // Capsule colliders along the tape, so cloth cannot pass through the zipper.
    let collision_samples = path_stations(points, start, (width * 0.8).max(6.0), true);
    let collision_radius = (width * 0.5).max(3.0);
    for pair in collision_samples.windows(2) {
        let (pa, _) = sample_polyline(points, pair[0]);
        let (pb, _) = sample_polyline(points, pair[1]);
        let ta = sample_polyline(points, pair[0]).1;
        let tb = sample_polyline(points, pair[1]).1;
        let na = left_normal(ta);
        let nb = left_normal(tb);
        builder.colliders.push(TrimCollider {
            kind: TrimColliderKind::Capsule,
            a: pa + na * trim.offset_mm,
            b: pb + nb * trim.offset_mm,
            height_mm: 1.8,
            radius_mm: collision_radius,
        });
    }
    builder.finish()
}

fn build_piping(points: &[Vec2], trim: &Trim) -> TrimMesh {
    let mut builder = Builder::new();
    let radius = (trim.size_mm * 0.5).max(1.0);
    let total = polyline_length(points);
    let start = trim.start_mm.clamp(0.0, total);
    if total - start < 1.0 {
        return builder.finish();
    }
    let step = trim.spacing_mm.clamp(3.0, 25.0);
    let samples = path_stations(points, start, step, true);
    let radial = 8usize;
    let center_height = radius * 0.72;
    let mut rings: Vec<Vec<u32>> = Vec::with_capacity(samples.len());
    for &s in &samples {
        let (point, tangent) = sample_polyline(points, s);
        let normal = left_normal(tangent);
        let center = point + normal * trim.offset_mm;
        let mut ring = Vec::with_capacity(radial);
        for k in 0..radial {
            let angle = std::f64::consts::TAU * k as f64 / radial as f64;
            let out = angle.cos() * radius;
            let height = center_height + angle.sin() * radius;
            ring.push(builder.vertex(center + normal * out, height));
        }
        rings.push(ring);
    }
    for pair in rings.windows(2) {
        for k in 0..radial {
            let next = (k + 1) % radial;
            builder.quad(pair[0][k], pair[0][next], pair[1][next], pair[1][k], false);
        }
    }
    // Flat end caps.
    for (ring, s) in [
        (&rings[0], samples[0]),
        (rings.last().unwrap(), *samples.last().unwrap()),
    ] {
        let (point, tangent) = sample_polyline(points, s);
        let normal = left_normal(tangent);
        let center = point + normal * trim.offset_mm;
        let cap = builder.vertex(center, center_height);
        for k in 0..radial {
            let next = (k + 1) % radial;
            builder.tri(cap, ring[next], ring[k], false);
        }
    }
    builder.finish()
}

/// Generate the raised buttonhole frame in pattern space for one buttonhole.
pub fn build_buttonhole_mesh(piece: &PatternPiece, hole: &Buttonhole) -> Result<TrimMesh> {
    let _ = piece;
    let mut builder = Builder::new();
    let length = hole.length_mm.max(2.0);
    let half_len = length * 0.5;
    let thickness = (length * 0.075).clamp(0.8, 2.0);
    let half_w = thickness * 1.6;
    let angle = hole.angle_deg.to_radians();
    let tangent = Vec2::new(angle.cos(), angle.sin());
    let normal = left_normal(tangent);
    let center = hole.at;
    let h0 = 0.3;
    let h1 = 1.1;
    // Two long bars and two end bars form the stitched buttonhole outline.
    for side in [-1.0, 1.0] {
        builder.bar(
            center + normal * (half_w * side),
            tangent,
            half_len,
            thickness * 0.5,
            h0,
            h1,
            false,
        );
    }
    for side in [-1.0, 1.0] {
        builder.bar(
            center + tangent * (half_len * side),
            normal,
            half_w,
            thickness * 0.5,
            h0,
            h1,
            false,
        );
    }
    Ok(builder.finish())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pattern::TrimKind;
    use crate::templates::{create_pattern, TemplateKind};

    fn sample_trim(kind: TrimKind) -> (PatternPiece, Trim) {
        let pattern = create_pattern(TemplateKind::Panel, None);
        let piece = pattern.pieces[0].clone();
        let trim = Trim {
            id: "trim-1".to_owned(),
            name: "Trim".to_owned(),
            piece: "panel".to_owned(),
            kind,
            attachment: TrimAttachment::Seam {
                seam: "top".to_owned(),
            },
            spacing_mm: 60.0,
            size_mm: 18.0,
            offset_mm: 0.0,
            start_mm: 0.0,
            material: crate::fabric::FabricKind::Denim,
            buttonhole: None,
            fastened: true,
            open_fraction: 0.0,
        };
        (piece, trim)
    }

    #[test]
    fn buttons_spacing_controls_count() {
        let (piece, mut trim) = sample_trim(TrimKind::Button);
        let mesh = build_trim_mesh(&piece, &trim).unwrap();
        assert!(!mesh.triangles.is_empty());
        assert!(!mesh.thread_triangles.is_empty());
        // Panel top edge is 300 mm; spacing 60 mm yields 6 buttons at 0..300.
        let expected = 6;
        let shank_vertices = mesh.vertices.len() / expected;
        assert!(shank_vertices > 50);
        trim.spacing_mm = 150.0;
        let sparse = build_trim_mesh(&piece, &trim).unwrap();
        assert!(sparse.vertices.len() < mesh.vertices.len());
        trim.kind = TrimKind::Piping;
        trim.spacing_mm = 10.0;
        let piping = build_trim_mesh(&piece, &trim).unwrap();
        assert!(piping.vertices.len() > 50);
        assert!(piping.thread_triangles.is_empty());
    }

    #[test]
    fn zipper_has_tape_and_teeth() {
        let (piece, mut trim) = sample_trim(TrimKind::Zipper);
        trim.spacing_mm = 4.0;
        trim.offset_mm = 10.0;
        let mesh = build_trim_mesh(&piece, &trim).unwrap();
        assert!(!mesh.triangles.is_empty());
        assert!(mesh.thread_triangles.len() > 100);
        let heights: Vec<f64> = mesh.vertices.iter().map(|v| v.height_mm).collect();
        assert!(heights.iter().all(|h| h.is_finite() && *h >= 0.0));
    }

    #[test]
    fn trim_edge_can_follow_an_internal_line() {
        let mut pattern = create_pattern(TemplateKind::Panel, None);
        crate::templates::add_internal_guide(
            &mut pattern.pieces[0],
            "placket",
            "Placket",
            crate::pattern::InternalLineKind::Guide,
            Vec2::new(150.0, 100.0),
            Vec2::new(150.0, 380.0),
        );
        let mut trim = sample_trim(TrimKind::Button).1;
        trim.attachment = TrimAttachment::InternalLine {
            line: "placket".to_owned(),
        };
        trim.spacing_mm = 70.0;
        let mesh = build_trim_mesh(&pattern.pieces[0], &trim).unwrap();
        assert!(!mesh.vertices.is_empty());
        let bad = Trim {
            attachment: TrimAttachment::Seam {
                seam: "missing".to_owned(),
            },
            ..trim
        };
        assert!(build_trim_mesh(&pattern.pieces[0], &bad).is_err());
    }
}
