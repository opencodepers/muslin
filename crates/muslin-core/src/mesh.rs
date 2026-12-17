//! Cloth mesh generation from pattern pieces.
//!
//! Each piece is flattened and resampled along its outline, interior lattice points are added,
//! and a constrained Delaunay triangulation is built with the outline as constrained edges.
//! Stretch edges come from triangle edges; bend edges connect the two opposite vertices across
//! every interior edge. Sewing relations become zero-length stitch constraints between
//! resampled seam boundary particles.

use crate::error::{MuslinError, Result};
use crate::geom2d::{
    clean_ring, distance_point_to_polygon, is_simple_polygon, point_in_polygon, polygon_area,
    polygon_centroid, polyline_length, sample_polyline,
};
use crate::math::Vec2;
use crate::pattern::{BezierPath, Pattern, PatternPiece, PinTarget};
use serde::{Deserialize, Serialize};
use spade::{ConstrainedDelaunayTriangulation, Point2, Triangulation};
use std::collections::{BTreeMap, BTreeSet};
use std::ops::Range;

/// Meshing parameters. All lengths are in millimetres.
#[derive(Clone, Debug, PartialEq)]
pub struct MeshConfig {
    /// Target spacing of boundary samples and interior lattice points.
    pub spacing_mm: f64,
    /// Maximum flattening error for cubic Bezier curves.
    pub flatten_tolerance_mm: f64,
}

impl Default for MeshConfig {
    fn default() -> Self {
        Self {
            spacing_mm: 25.0,
            flatten_tolerance_mm: 0.2,
        }
    }
}

impl MeshConfig {
    /// Check that meshing parameters are in a supported range.
    pub fn validate(&self) -> Result<()> {
        if !self.spacing_mm.is_finite() || !(2.0..=200.0).contains(&self.spacing_mm) {
            return Err(MuslinError::Mesh(
                "spacing_mm must be a finite number between 2 and 200".to_owned(),
            ));
        }
        if !self.flatten_tolerance_mm.is_finite()
            || !(0.01..=2.0).contains(&self.flatten_tolerance_mm)
        {
            return Err(MuslinError::Mesh(
                "flatten_tolerance_mm must be a finite number between 0.01 and 2".to_owned(),
            ));
        }
        if self.flatten_tolerance_mm > self.spacing_mm * 0.25 {
            return Err(MuslinError::Mesh(
                "flatten_tolerance_mm must not exceed one quarter of spacing_mm".to_owned(),
            ));
        }
        Ok(())
    }
}

/// Mesh statistics for one piece.
#[derive(Clone, Debug)]
pub struct PieceRegion {
    /// Piece identifier.
    pub piece_id: String,
    /// Piece display name.
    pub name: String,
    /// Particle index range in the topology's pattern-space positions.
    pub particle_range: Range<usize>,
    /// Triangle index range in the topology's triangle list.
    pub triangle_range: Range<usize>,
    /// Polygon centroid in pattern millimetres.
    pub pattern_center_mm: Vec2,
    /// Flattened polygon area in square metres.
    pub area_m2: f64,
}

/// Report for one sewing relation after meshing.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SewingMeshReport {
    /// Sewing relation identifier.
    pub id: String,
    /// Sewing relation name.
    pub name: String,
    /// First piece identifier.
    pub piece_a: String,
    /// First seam identifier.
    pub seam_a: String,
    /// Second piece identifier.
    pub piece_b: String,
    /// Second seam identifier.
    pub seam_b: String,
    /// Whether seam B was reversed.
    pub reverse_b: bool,
    /// Arc length of seam A in millimetres.
    pub length_a_mm: f64,
    /// Arc length of seam B in millimetres.
    pub length_b_mm: f64,
    /// Number of stitch constraints created for this relation.
    pub stitch_constraints: usize,
}

/// Cloth topology built from a pattern. Positions are still in pattern space.
#[derive(Clone, Debug)]
pub struct ClothTopology {
    /// Pattern name.
    pub pattern_name: String,
    /// Per-piece particle and triangle ranges.
    pub pieces: Vec<PieceRegion>,
    /// Particle positions in pattern millimetres (X right, Y up).
    pub pattern_positions_mm: Vec<Vec2>,
    /// Piece index for each particle.
    pub piece_of_particle: Vec<usize>,
    /// Triangle vertex indices, counter-clockwise in pattern space, grouped by piece.
    pub triangles: Vec<[usize; 3]>,
    /// Stretch constraints: every unique triangle edge, `[a, b]` with `a < b`.
    pub stretch_edges: Vec<[usize; 2]>,
    /// Bend constraints: opposite vertices across each interior edge, `[a, b]` with `a < b`.
    pub bend_edges: Vec<[usize; 2]>,
    /// Zero-rest-length stitch constraints, sorted and unique.
    pub stitch_pairs: Vec<[usize; 2]>,
    /// Pinned particle indices, sorted and unique.
    pub pinned_particles: Vec<usize>,
    /// Per-relation sewing report.
    pub sewing_reports: Vec<SewingMeshReport>,
    /// Total flattened pattern area in square metres.
    pub total_area_m2: f64,
}

struct BuiltPiece {
    positions_mm: Vec<Vec2>,
    triangles: Vec<[usize; 3]>,
    seam_boundary_indices: BTreeMap<String, Vec<usize>>,
    area_m2: f64,
    center_mm: Vec2,
}

/// Build the cloth topology for a pattern.
pub fn build_topology(pattern: &Pattern, config: &MeshConfig) -> Result<ClothTopology> {
    pattern.validate()?;
    config.validate()?;

    let mut built_pieces = Vec::with_capacity(pattern.pieces.len());
    for piece in &pattern.pieces {
        built_pieces.push(build_piece(piece, config)?);
    }

    let mut pattern_positions_mm = Vec::new();
    let mut piece_of_particle = Vec::new();
    let mut triangles: Vec<[usize; 3]> = Vec::new();
    let mut pieces = Vec::with_capacity(pattern.pieces.len());
    let mut particle_offsets = Vec::with_capacity(pattern.pieces.len());
    let mut total_area_m2 = 0.0;

    for (piece_index, (piece, built)) in pattern.pieces.iter().zip(&built_pieces).enumerate() {
        let particle_offset = pattern_positions_mm.len();
        let triangle_offset = triangles.len();
        let particle_count = built.positions_mm.len();
        let triangle_count = built.triangles.len();

        pattern_positions_mm.extend_from_slice(&built.positions_mm);
        piece_of_particle.extend(std::iter::repeat_n(piece_index, particle_count));
        triangles.extend(built.triangles.iter().map(|t| {
            [
                t[0] + particle_offset,
                t[1] + particle_offset,
                t[2] + particle_offset,
            ]
        }));

        total_area_m2 += built.area_m2;
        particle_offsets.push(particle_offset);
        pieces.push(PieceRegion {
            piece_id: piece.id.clone(),
            name: piece.name.clone(),
            particle_range: particle_offset..particle_offset + particle_count,
            triangle_range: triangle_offset..triangle_offset + triangle_count,
            pattern_center_mm: built.center_mm,
            area_m2: built.area_m2,
        });
    }

    // Collect unique triangle edges and opposite-vertex pairs for bending.
    let mut edge_opposites: BTreeMap<(usize, usize), Vec<usize>> = BTreeMap::new();
    for triangle in &triangles {
        for (a, b, opposite) in [
            (triangle[0], triangle[1], triangle[2]),
            (triangle[1], triangle[2], triangle[0]),
            (triangle[2], triangle[0], triangle[1]),
        ] {
            let key = if a < b { (a, b) } else { (b, a) };
            edge_opposites.entry(key).or_default().push(opposite);
        }
    }
    let stretch_edges: Vec<[usize; 2]> = edge_opposites.keys().map(|&(a, b)| [a, b]).collect();

    let mut bend_set = BTreeSet::new();
    for opposites in edge_opposites.values() {
        if opposites.len() == 2 && opposites[0] != opposites[1] {
            let pair = if opposites[0] < opposites[1] {
                (opposites[0], opposites[1])
            } else {
                (opposites[1], opposites[0])
            };
            bend_set.insert(pair);
        }
    }
    let bend_edges: Vec<[usize; 2]> = bend_set.into_iter().map(|(a, b)| [a, b]).collect();

    // Sewing relations become zero-rest-length stitch pairs.
    let mut stitch_set: BTreeSet<(usize, usize)> = BTreeSet::new();
    let mut sewing_reports = Vec::with_capacity(pattern.sewing.len());
    for sewing in &pattern.sewing {
        let piece_a_index = piece_index(pattern, &sewing.a.piece)?;
        let piece_b_index = piece_index(pattern, &sewing.b.piece)?;
        let built_a = &built_pieces[piece_a_index];
        let built_b = &built_pieces[piece_b_index];

        let seam_a_local = built_a
            .seam_boundary_indices
            .get(&sewing.a.seam)
            .ok_or_else(|| {
                MuslinError::Mesh(format!(
                    "sewing '{}': seam '{}' not found on piece '{}'",
                    sewing.id, sewing.a.seam, sewing.a.piece
                ))
            })?;
        let seam_b_local = built_b
            .seam_boundary_indices
            .get(&sewing.b.seam)
            .ok_or_else(|| {
                MuslinError::Mesh(format!(
                    "sewing '{}': seam '{}' not found on piece '{}'",
                    sewing.id, sewing.b.seam, sewing.b.piece
                ))
            })?;

        let seam_a_points: Vec<Vec2> = seam_a_local
            .iter()
            .map(|&local| built_a.positions_mm[local])
            .collect();
        let seam_b_points: Vec<Vec2> = seam_b_local
            .iter()
            .map(|&local| built_b.positions_mm[local])
            .collect();
        let length_a = polyline_length(&seam_a_points);
        let length_b = polyline_length(&seam_b_points);
        if length_a <= 1e-9 || length_b <= 1e-9 {
            return Err(MuslinError::Mesh(format!(
                "sewing '{}': seam '{}' or '{}' has zero length",
                sewing.id, sewing.a.seam, sewing.b.seam
            )));
        }

        let intervals = ((length_a.min(length_b) / config.spacing_mm).round() as usize).max(2);
        let mut created = 0usize;
        for step in 0..=intervals {
            let t_a = step as f64 / intervals as f64;
            let t_b = if sewing.reverse_b { 1.0 - t_a } else { t_a };
            let target_a = sample_polyline(&seam_a_points, t_a * length_a);
            let target_b = sample_polyline(&seam_b_points, t_b * length_b);
            let nearest_a = nearest_vertex(&seam_a_points, target_a);
            let nearest_b = nearest_vertex(&seam_b_points, target_b);
            let global_a = particle_offsets[piece_a_index] + seam_a_local[nearest_a];
            let global_b = particle_offsets[piece_b_index] + seam_b_local[nearest_b];
            if global_a == global_b {
                continue;
            }
            let key = if global_a < global_b {
                (global_a, global_b)
            } else {
                (global_b, global_a)
            };
            if stitch_set.insert(key) {
                created += 1;
            }
        }

        sewing_reports.push(SewingMeshReport {
            id: sewing.id.clone(),
            name: sewing.name.clone(),
            piece_a: sewing.a.piece.clone(),
            seam_a: sewing.a.seam.clone(),
            piece_b: sewing.b.piece.clone(),
            seam_b: sewing.b.seam.clone(),
            reverse_b: sewing.reverse_b,
            length_a_mm: length_a,
            length_b_mm: length_b,
            stitch_constraints: created,
        });
    }
    let stitch_pairs: Vec<[usize; 2]> = stitch_set.into_iter().map(|(a, b)| [a, b]).collect();

    // Pin groups.
    let mut pin_set = BTreeSet::new();
    for pin in &pattern.pins {
        let index = piece_index(pattern, &pin.piece)?;
        let built = &built_pieces[index];
        let offset = particle_offsets[index];
        match &pin.target {
            PinTarget::Seam { seam } => {
                let seam_local = built.seam_boundary_indices.get(seam).ok_or_else(|| {
                    MuslinError::Mesh(format!(
                        "pin '{}': seam '{}' not found on piece '{}'",
                        pin.id, seam, pin.piece
                    ))
                })?;
                for &local in seam_local {
                    pin_set.insert(offset + local);
                }
            }
            PinTarget::Point { at } => {
                let local = nearest_vertex(&built.positions_mm, *at);
                pin_set.insert(offset + local);
            }
        }
    }
    let pinned_particles: Vec<usize> = pin_set.into_iter().collect();

    Ok(ClothTopology {
        pattern_name: pattern.name.clone(),
        pieces,
        pattern_positions_mm,
        piece_of_particle,
        triangles,
        stretch_edges,
        bend_edges,
        stitch_pairs,
        pinned_particles,
        sewing_reports,
        total_area_m2,
    })
}

fn piece_index(pattern: &Pattern, piece_id: &str) -> Result<usize> {
    pattern
        .pieces
        .iter()
        .position(|p| p.id == piece_id)
        .ok_or_else(|| MuslinError::Mesh(format!("piece '{piece_id}' not found")))
}

fn nearest_vertex(points: &[Vec2], target: Vec2) -> usize {
    let mut best_index = 0usize;
    let mut best_distance = f64::INFINITY;
    for (index, point) in points.iter().enumerate() {
        let d = point.distance(target);
        if d < best_distance {
            best_distance = d;
            best_index = index;
        }
    }
    best_index
}

fn build_piece(piece: &PatternPiece, config: &MeshConfig) -> Result<BuiltPiece> {
    let spacing = config.spacing_mm;
    let mut boundary: Vec<Vec2> = Vec::new();
    let mut segment_ranges: BTreeMap<String, (usize, usize)> = BTreeMap::new();

    for (index, segment) in piece.outline.segments.iter().enumerate() {
        let start = piece.outline.segment_start(index).ok_or_else(|| {
            MuslinError::Mesh(format!(
                "piece '{}': missing start point for segment '{}'",
                piece.id, segment.id
            ))
        })?;
        let mut dense = vec![start];
        dense.extend(BezierPath::flatten_segment(
            start,
            &segment.geometry,
            config.flatten_tolerance_mm,
        ));
        let length = polyline_length(&dense);
        if length <= 1e-6 {
            return Err(MuslinError::Mesh(format!(
                "piece '{}': segment '{}' has zero length",
                piece.id, segment.id
            )));
        }
        let samples = ((length / spacing).ceil() as usize).max(1);
        let range_start = boundary.len();
        for k in 0..samples {
            let distance = length * (k as f64 / samples as f64);
            boundary.push(sample_polyline(&dense, distance));
        }
        segment_ranges.insert(segment.id.clone(), (range_start, samples));
    }

    let boundary_count = boundary.len();
    if boundary_count < 3 {
        return Err(MuslinError::Mesh(format!(
            "piece '{}': outline produces fewer than 3 boundary samples",
            piece.id
        )));
    }
    if !is_simple_polygon(&boundary) {
        return Err(MuslinError::Mesh(format!(
            "piece '{}': outline self-intersects after resampling; reduce spacing_mm or simplify the outline",
            piece.id
        )));
    }

    let area_mm2 = polygon_area(&boundary);
    if area_mm2 <= 1e-3 {
        return Err(MuslinError::Mesh(format!(
            "piece '{}': outline has zero area",
            piece.id
        )));
    }
    let area_m2 = area_mm2 / 1_000_000.0;

    // Map each seam line to boundary particle indices, in seam direction, with its end point.
    let mut seam_boundary_indices: BTreeMap<String, Vec<usize>> = BTreeMap::new();
    for seam in &piece.seam_lines {
        let mut indices = Vec::new();
        let mut last_range = None;
        for segment_id in &seam.segment_ids {
            let &(start, count) = segment_ranges.get(segment_id).ok_or_else(|| {
                MuslinError::Mesh(format!(
                    "piece '{}': seam '{}' references unknown segment '{}'",
                    piece.id, seam.id, segment_id
                ))
            })?;
            for k in 0..count {
                indices.push(start + k);
            }
            last_range = Some((start, count));
        }
        if let Some((start, count)) = last_range {
            indices.push((start + count) % boundary_count);
        }
        seam_boundary_indices.insert(seam.id.clone(), indices);
    }

    // Interior lattice points, aligned to multiples of the spacing.
    let min_x = boundary.iter().map(|p| p.x).fold(f64::INFINITY, f64::min);
    let max_x = boundary
        .iter()
        .map(|p| p.x)
        .fold(f64::NEG_INFINITY, f64::max);
    let min_y = boundary.iter().map(|p| p.y).fold(f64::INFINITY, f64::min);
    let max_y = boundary
        .iter()
        .map(|p| p.y)
        .fold(f64::NEG_INFINITY, f64::max);

    let ix0 = (min_x / spacing).ceil() as i64;
    let ix1 = (max_x / spacing).floor() as i64;
    let iy0 = (min_y / spacing).ceil() as i64;
    let iy1 = (max_y / spacing).floor() as i64;
    let grid_x = (ix1.saturating_sub(ix0).saturating_add(1)).max(0) as u128;
    let grid_y = (iy1.saturating_sub(iy0).saturating_add(1)).max(0) as u128;
    if grid_x.saturating_mul(grid_y) > 4_000_000 {
        return Err(MuslinError::Mesh(format!(
            "piece '{}': too many lattice points at spacing {} mm; increase spacing_mm",
            piece.id, spacing
        )));
    }

    let mut points = boundary.clone();
    let margin = spacing * 0.4;
    for ix in ix0..=ix1 {
        for iy in iy0..=iy1 {
            let point = Vec2::new(ix as f64 * spacing, iy as f64 * spacing);
            if point_in_polygon(point, &boundary)
                && distance_point_to_polygon(point, &boundary) > margin
            {
                points.push(point);
            }
        }
    }

    // Constrained Delaunay triangulation: the outline is a chain of constraints.
    let mut cdt: ConstrainedDelaunayTriangulation<Point2<f64>> =
        ConstrainedDelaunayTriangulation::new();
    let mut handles = Vec::with_capacity(points.len());
    for point in &points {
        let handle = cdt.insert(Point2::new(point.x, point.y)).map_err(|err| {
            MuslinError::Mesh(format!(
                "piece '{}': triangulation failed near ({:.3}, {:.3}): {err}",
                piece.id, point.x, point.y
            ))
        })?;
        handles.push(handle);
    }
    for i in 0..boundary_count {
        let a = handles[i];
        let b = handles[(i + 1) % boundary_count];
        cdt.add_constraint(a, b);
    }

    let mut triangles: Vec<[usize; 3]> = Vec::new();
    for face in cdt.inner_faces() {
        let face_vertices = face.vertices();
        let mut local = [0usize; 3];
        for (slot, vertex) in face_vertices.iter().enumerate() {
            let fixed = vertex.fix();
            local[slot] = handles.iter().position(|h| *h == fixed).ok_or_else(|| {
                MuslinError::Mesh(format!(
                    "piece '{}': triangulation returned an unknown vertex",
                    piece.id
                ))
            })?;
        }
        let [i0, i1, i2] = local;
        let centroid = (points[i0] + points[i1] + points[i2]) * (1.0 / 3.0);
        if !point_in_polygon(centroid, &boundary) {
            continue;
        }
        let cross = (points[i1] - points[i0]).cross(points[i2] - points[i0]);
        if cross.abs() <= 1e-9 {
            continue;
        }
        let mut triangle = local;
        if cross < 0.0 {
            triangle.swap(1, 2);
        }
        // Rotate so the smallest index comes first. This keeps orientation and canonicalises.
        let min_position = triangle
            .iter()
            .enumerate()
            .min_by_key(|(_, value)| **value)
            .map(|(position, _)| position)
            .unwrap_or(0);
        triangle.rotate_left(min_position);
        triangles.push(triangle);
    }
    triangles.sort_unstable();
    if triangles.is_empty() {
        return Err(MuslinError::Mesh(format!(
            "piece '{}': triangulation produced no triangles",
            piece.id
        )));
    }

    let mut used = vec![false; points.len()];
    let mut triangle_area_mm2 = 0.0;
    for triangle in &triangles {
        for &index in triangle {
            used[index] = true;
        }
        let a = points[triangle[0]];
        let b = points[triangle[1]];
        let c = points[triangle[2]];
        triangle_area_mm2 += ((b - a).cross(c - a) * 0.5).abs();
    }
    if let Some(unused) = used.iter().position(|u| !u) {
        return Err(MuslinError::Mesh(format!(
            "piece '{}': mesh point ({:.3}, {:.3}) was not used by any triangle",
            piece.id, points[unused].x, points[unused].y
        )));
    }
    let area_tolerance = (area_mm2 * 1e-5).max(1e-3);
    if (triangle_area_mm2 - area_mm2).abs() > area_tolerance {
        return Err(MuslinError::Mesh(format!(
            "piece '{}': mesh area {:.4} mm^2 does not match outline area {:.4} mm^2",
            piece.id, triangle_area_mm2, area_mm2
        )));
    }

    let cleaned = clean_ring(&boundary);
    Ok(BuiltPiece {
        positions_mm: points,
        triangles,
        seam_boundary_indices,
        area_m2,
        center_mm: polygon_centroid(&cleaned),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pattern::PinTarget;
    use crate::templates::{create_pattern, TemplateKind};

    fn config() -> MeshConfig {
        MeshConfig {
            spacing_mm: 25.0,
            flatten_tolerance_mm: 0.2,
        }
    }

    fn triangle_area_mm2(topo: &ClothTopology) -> f64 {
        topo.triangles
            .iter()
            .map(|t| {
                let a = topo.pattern_positions_mm[t[0]];
                let b = topo.pattern_positions_mm[t[1]];
                let c = topo.pattern_positions_mm[t[2]];
                ((b - a).cross(c - a) * 0.5).abs()
            })
            .sum()
    }

    #[test]
    fn panel_mesh_is_connected_and_matches_area() {
        let pattern = create_pattern(TemplateKind::Panel, None);
        let topo = build_topology(&pattern, &config()).unwrap();
        assert_eq!(topo.pieces.len(), 1);
        assert!(topo.pattern_positions_mm.len() > 100);
        assert!(topo.triangles.len() > 200);
        assert!((topo.total_area_m2 - 0.12).abs() < 1e-9);
        assert!((triangle_area_mm2(&topo) - 120_000.0).abs() < 1e-2);
        assert!(topo.stitch_pairs.is_empty());
        // Top seam: 300 mm / 25 mm = 12 samples, plus the seam end point.
        assert_eq!(topo.pinned_particles.len(), 13);
        assert!(topo.stretch_edges.len() > topo.bend_edges.len());
        assert!(topo.bend_edges.len() > 100);
        assert!(topo.triangles.iter().all(|t| {
            let a = topo.pattern_positions_mm[t[0]];
            let b = topo.pattern_positions_mm[t[1]];
            let c = topo.pattern_positions_mm[t[2]];
            (b - a).cross(c - a) > 0.0
        }));
    }

    #[test]
    fn drape_seams_stitch_matching_points() {
        let pattern = create_pattern(TemplateKind::Drape, None);
        let topo = build_topology(&pattern, &config()).unwrap();
        assert_eq!(topo.pieces.len(), 2);
        assert_eq!(topo.sewing_reports.len(), 1);
        let report = &topo.sewing_reports[0];
        assert!((report.length_a_mm - 500.0).abs() < 1e-9);
        assert!((report.length_b_mm - 500.0).abs() < 1e-9);
        assert_eq!(report.stitch_constraints, 21);
        assert_eq!(topo.stitch_pairs.len(), 21);
        // Both 300 mm top edges are pinned: 12 samples plus the end point each.
        assert_eq!(topo.pinned_particles.len(), 26);
        for pair in &topo.stitch_pairs {
            let a = topo.pattern_positions_mm[pair[0]];
            let b = topo.pattern_positions_mm[pair[1]];
            assert!(a.distance(b) < 1e-9, "seam pair did not start together");
        }
        let (front, back) = (&topo.pieces[0], &topo.pieces[1]);
        assert!((front.area_m2 - 0.15).abs() < 1e-9);
        assert!((back.area_m2 - 0.15).abs() < 1e-9);
    }

    #[test]
    fn point_pin_chooses_nearest_particle() {
        let mut pattern = create_pattern(TemplateKind::Panel, None);
        pattern.pins[0].target = PinTarget::Point {
            at: Vec2::new(150.0, 400.0),
        };
        let topo = build_topology(&pattern, &config()).unwrap();
        assert_eq!(topo.pinned_particles.len(), 1);
        let pos = topo.pattern_positions_mm[topo.pinned_particles[0]];
        assert_eq!(pos, Vec2::new(150.0, 400.0));
    }

    #[test]
    fn rejects_bad_spacing() {
        let pattern = create_pattern(TemplateKind::Panel, None);
        let err = build_topology(
            &pattern,
            &MeshConfig {
                spacing_mm: 0.5,
                flatten_tolerance_mm: 0.2,
            },
        )
        .unwrap_err();
        assert!(err.to_string().contains("spacing_mm"));
    }
}
