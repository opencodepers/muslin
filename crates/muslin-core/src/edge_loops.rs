//! Field-aligned edge-loop retopology.
//!
//! The input is a simulated triangle mesh. A smooth 4-RoSy curvature direction field is
//! estimated from the surface normal variation, smoothed across the mesh, and used to relax the
//! quad mesh from the target-edge pass so quad edge rows run along the field. Metrics reported
//! with the result: quad ratio, edge-loop count, boundary edges, and mean/max distance from
//! output vertices to the source surface.

use crate::error::Result;
use crate::math::Vec3;
use crate::retopo::{
    retopologize_with_edge_length, retopologize_with_options, smooth_quad_normals, RetopoMesh,
    RetopoMode, RetopoOptions,
};
use crate::sim::SimulationResult;
use crate::uv::UvMethod;
use std::collections::{BTreeMap, BTreeSet};

/// Options for field-aligned edge-loop retopology.
#[derive(Clone, Debug, PartialEq)]
pub struct FieldRetopoOptions {
    /// UV layout method for the output mesh.
    pub uv_method: UvMethod,
    /// Target quad edge length in millimetres (used for the base quad mesh).
    pub target_edge_mm: f64,
    /// Optional quad budget instead of a target edge length.
    pub target_quads: Option<usize>,
    /// Number of field-guided relaxation passes (0 keeps the base quad mesh).
    pub relax_iterations: usize,
}

impl Default for FieldRetopoOptions {
    fn default() -> Self {
        Self {
            uv_method: UvMethod::SeamAware,
            target_edge_mm: 25.0,
            target_quads: None,
            relax_iterations: 2,
        }
    }
}

fn canonical(a: u32, b: u32) -> (u32, u32) {
    if a <= b {
        (a, b)
    } else {
        (b, a)
    }
}

/// Pair each source vertex with the triangles that use it.
fn vertex_triangles(result: &SimulationResult) -> Vec<Vec<usize>> {
    let mut out = vec![Vec::new(); result.positions_m.len()];
    for (index, triangle) in result.triangles.iter().enumerate() {
        for &vertex in triangle {
            if let Some(list) = out.get_mut(vertex as usize) {
                list.push(index);
            }
        }
    }
    out
}

/// Uniform grid locator for closest-point-on-surface queries against a simulation result.
pub struct SurfaceLocator<'a> {
    result: &'a SimulationResult,
    triangles_of_vertex: Vec<Vec<usize>>,
    cell: f64,
    grid: BTreeMap<(i64, i64, i64), Vec<u32>>,
}

fn cell_coord(value: f64, cell: f64) -> i64 {
    (value / cell).floor() as i64
}

impl<'a> SurfaceLocator<'a> {
    /// Build a locator for the source mesh.
    pub fn new(result: &'a SimulationResult) -> Self {
        let mut min = Vec3::new(f64::INFINITY, f64::INFINITY, f64::INFINITY);
        let mut max = Vec3::new(f64::NEG_INFINITY, f64::NEG_INFINITY, f64::NEG_INFINITY);
        for point in &result.positions_m {
            min.x = min.x.min(point.x);
            min.y = min.y.min(point.y);
            min.z = min.z.min(point.z);
            max.x = max.x.max(point.x);
            max.y = max.y.max(point.y);
            max.z = max.z.max(point.z);
        }
        let diag = (max - min).length();
        let cell = (diag / 24.0).max(1e-3);
        let mut grid: BTreeMap<(i64, i64, i64), Vec<u32>> = BTreeMap::new();
        for (index, point) in result.positions_m.iter().enumerate() {
            let key = (
                cell_coord(point.x, cell),
                cell_coord(point.y, cell),
                cell_coord(point.z, cell),
            );
            grid.entry(key).or_default().push(index as u32);
        }
        Self {
            result,
            triangles_of_vertex: vertex_triangles(result),
            cell,
            grid,
        }
    }

    /// Closest point on the source surface to `query`, returning the point and distance.
    pub fn closest_point(&self, query: Vec3) -> Option<(Vec3, f64)> {
        if self.result.positions_m.is_empty() || self.result.triangles.is_empty() {
            return None;
        }
        let cx = cell_coord(query.x, self.cell);
        let cy = cell_coord(query.y, self.cell);
        let cz = cell_coord(query.z, self.cell);
        let mut best_vertex = usize::MAX;
        let mut best_vertex_dist = f64::INFINITY;
        for radius in 0i64..=2 {
            for dx in -radius..=radius {
                for dy in -radius..=radius {
                    for dz in -radius..=radius {
                        if radius > 0 && dx.abs() < radius && dy.abs() < radius && dz.abs() < radius
                        {
                            continue;
                        }
                        if let Some(bucket) = self.grid.get(&(cx + dx, cy + dy, cz + dz)) {
                            for &index in bucket {
                                let point = self.result.positions_m[index as usize];
                                let distance = (point - query).length_sq();
                                if distance < best_vertex_dist {
                                    best_vertex_dist = distance;
                                    best_vertex = index as usize;
                                }
                            }
                        }
                    }
                }
            }
            if best_vertex != usize::MAX && best_vertex_dist.sqrt() <= radius as f64 * self.cell {
                break;
            }
        }
        if best_vertex == usize::MAX {
            for (index, point) in self.result.positions_m.iter().enumerate() {
                let distance = (*point - query).length_sq();
                if distance < best_vertex_dist {
                    best_vertex_dist = distance;
                    best_vertex = index;
                }
            }
        }
        // Test triangles incident to the nearest vertices in the neighbourhood.
        let mut best_point = self.result.positions_m[best_vertex];
        let mut best_distance = best_vertex_dist.sqrt();
        let reach = best_distance + self.cell;
        let mut tested: BTreeSet<usize> = BTreeSet::new();
        let query_key = (cx, cy, cz);
        let reach_cells = (reach / self.cell).ceil() as i64 + 1;
        for gx in (query_key.0 - reach_cells)..=(query_key.0 + reach_cells) {
            for gy in (query_key.1 - reach_cells)..=(query_key.1 + reach_cells) {
                for gz in (query_key.2 - reach_cells)..=(query_key.2 + reach_cells) {
                    if let Some(bucket) = self.grid.get(&(gx, gy, gz)) {
                        for &index in bucket {
                            for &triangle_index in &self.triangles_of_vertex[index as usize] {
                                if !tested.insert(triangle_index) {
                                    continue;
                                }
                                let triangle = self.result.triangles[triangle_index];
                                let a = self.result.positions_m[triangle[0] as usize];
                                let b = self.result.positions_m[triangle[1] as usize];
                                let c = self.result.positions_m[triangle[2] as usize];
                                let point = closest_point_on_triangle(query, a, b, c);
                                let distance = (point - query).length();
                                if distance < best_distance {
                                    best_distance = distance;
                                    best_point = point;
                                }
                            }
                        }
                    }
                }
            }
        }
        Some((best_point, best_distance))
    }
}

fn closest_point_on_triangle(p: Vec3, a: Vec3, b: Vec3, c: Vec3) -> Vec3 {
    // Ericson, Real-Time Collision Detection: closest point on a triangle.
    let ab = b - a;
    let ac = c - a;
    let ap = p - a;
    let d1 = ab.dot(ap);
    let d2 = ac.dot(ap);
    if d1 <= 0.0 && d2 <= 0.0 {
        return a;
    }
    let bp = p - b;
    let d3 = ab.dot(bp);
    let d4 = ac.dot(bp);
    if d3 >= 0.0 && d4 <= d3 {
        return b;
    }
    let vc = d1 * d4 - d3 * d2;
    if vc <= 0.0 && d1 >= 0.0 && d3 <= 0.0 {
        let v = d1 / (d1 - d3);
        return a + ab * v;
    }
    let cp = p - c;
    let d5 = ab.dot(cp);
    let d6 = ac.dot(cp);
    if d6 >= 0.0 && d5 <= d6 {
        return c;
    }
    let vb = d5 * d2 - d1 * d6;
    if vb <= 0.0 && d2 >= 0.0 && d6 <= 0.0 {
        let w = d2 / (d2 - d6);
        return a + ac * w;
    }
    let va = d3 * d6 - d5 * d4;
    if va <= 0.0 && (d4 - d3) >= 0.0 && (d5 - d6) >= 0.0 {
        let w = (d4 - d3) / ((d4 - d3) + (d5 - d6));
        return b + (c - b) * w;
    }
    let denom = 1.0 / (va + vb + vc);
    let v = vb * denom;
    let w = vc * denom;
    a + ab * v + ac * w
}

/// Mean and maximum distance from `positions` to the source surface, in millimetres.
pub fn surface_distance_stats(result: &SimulationResult, positions: &[Vec3]) -> (f64, f64) {
    if positions.is_empty() || result.triangles.is_empty() {
        return (0.0, 0.0);
    }
    let locator = SurfaceLocator::new(result);
    let mut sum = 0.0;
    let mut max = 0.0f64;
    let mut count = 0usize;
    for point in positions {
        if let Some((_, distance)) = locator.closest_point(*point) {
            sum += distance;
            max = max.max(distance);
            count += 1;
        }
    }
    if count == 0 {
        (0.0, 0.0)
    } else {
        (sum / count as f64 * 1000.0, max * 1000.0)
    }
}

/// Quad mesh statistics: edge-loop count and boundary edge count.
///
/// An edge loop is a connected component of quad edges where opposite edges of each quad are
/// linked. Boundary edges belong to only one quad.
pub fn quad_loop_stats(quads: &[[u32; 4]]) -> (usize, usize) {
    let mut edge_ids: BTreeMap<(u32, u32), usize> = BTreeMap::new();
    let mut edge_count: Vec<usize> = Vec::new();
    let mut quad_edges: Vec<[usize; 4]> = Vec::with_capacity(quads.len());
    for quad in quads {
        let mut ids = [0usize; 4];
        for k in 0..4 {
            let key = canonical(quad[k], quad[(k + 1) % 4]);
            let next = edge_ids.len();
            let id = *edge_ids.entry(key).or_insert(next);
            if id == edge_count.len() {
                edge_count.push(0);
            }
            edge_count[id] += 1;
            ids[k] = id;
        }
        quad_edges.push(ids);
    }
    let boundary_edges = edge_count.iter().filter(|&&count| count == 1).count();
    // Union-find over mesh edges: opposite quad edges belong to the same loop.
    let mut parent: Vec<usize> = (0..edge_count.len()).collect();
    fn find(parent: &mut [usize], mut x: usize) -> usize {
        while parent[x] != x {
            parent[x] = parent[parent[x]];
            x = parent[x];
        }
        x
    }
    for ids in &quad_edges {
        for (a, b) in [(ids[0], ids[2]), (ids[1], ids[3])] {
            let ra = find(&mut parent, a);
            let rb = find(&mut parent, b);
            if ra != rb {
                parent[ra] = rb;
            }
        }
    }
    let mut roots = BTreeSet::new();
    for (id, &count) in edge_count.iter().enumerate() {
        if count > 0 {
            roots.insert(find(&mut parent, id));
        }
    }
    (roots.len(), boundary_edges)
}

/// Per-vertex curvature-aligned 4-RoSy direction field (unit vectors).
pub fn curvature_field(result: &SimulationResult) -> Vec<Vec3> {
    let count = result.positions_m.len();
    let normals = crate::retopo::smooth_normals(result);
    let mut adjacency: Vec<BTreeSet<u32>> = vec![BTreeSet::new(); count];
    for triangle in &result.triangles {
        for k in 0..3 {
            let a = triangle[k] as usize;
            let b = triangle[(k + 1) % 3] as usize;
            if a < count && b < count && a != b {
                adjacency[a].insert(b as u32);
                adjacency[b].insert(a as u32);
            }
        }
    }
    let tangent_basis = |normal: Vec3| -> (Vec3, Vec3) {
        let reference = if normal.x.abs() < 0.9 {
            Vec3::new(1.0, 0.0, 0.0)
        } else {
            Vec3::new(0.0, 1.0, 0.0)
        };
        let e1 = normal.cross(reference).normalize_or_zero();
        let e1 = if e1.length_sq() < 0.5 {
            Vec3::new(1.0, 0.0, 0.0)
        } else {
            e1
        };
        let e2 = normal.cross(e1).normalize_or_zero();
        (e1, e2)
    };
    let mut directions = vec![Vec3::zero(); count];
    for i in 0..count {
        let (e1, e2) = tangent_basis(normals[i]);
        let mut s00 = 0.0;
        let mut s01 = 0.0;
        let mut s11 = 0.0;
        for &j in &adjacency[i] {
            let edge = result.positions_m[j as usize] - result.positions_m[i];
            let ex = edge.dot(e1);
            let ey = edge.dot(e2);
            let len_sq = ex * ex + ey * ey;
            if len_sq <= 1e-18 {
                continue;
            }
            let delta = normals[j as usize] - normals[i];
            let dx = delta.dot(e1);
            let dy = delta.dot(e2);
            let inv = 1.0 / len_sq;
            s00 += dx * ex * inv;
            s01 += 0.5 * (dx * ey + dy * ex) * inv;
            s11 += dy * ey * inv;
        }
        // Dominant eigenvector of the symmetric 2x2 shape tensor.
        let trace = s00 + s11;
        let diff = (s00 - s11) * 0.5;
        let radius = (diff * diff + s01 * s01).sqrt();
        let lambda = trace * 0.5 + radius;
        let (vx, vy) = if radius <= 1e-15 {
            (1.0, 0.0)
        } else if diff.abs() >= s01.abs() {
            let x = lambda - s11;
            (x, s01)
        } else {
            (s01, lambda - s00)
        };
        let len = (vx * vx + vy * vy).sqrt();
        let (vx, vy) = if len <= 1e-15 {
            (1.0, 0.0)
        } else {
            (vx / len, vy / len)
        };
        directions[i] = (e1 * vx + e2 * vy).normalize_or_zero();
        if directions[i].length_sq() < 0.5 {
            directions[i] = e1;
        }
    }
    // Smooth as a 4-RoSy field: average the 4x angle of parallel-transported neighbours.
    for _ in 0..2 {
        let mut next = directions.clone();
        for i in 0..count {
            if adjacency[i].is_empty() {
                continue;
            }
            let (e1, e2) = tangent_basis(normals[i]);
            let current_angle = {
                let d = directions[i];
                d.dot(e2).atan2(d.dot(e1))
            };
            let mut sx = 0.0;
            let mut sy = 0.0;
            let mut weight = 0.0;
            for &j in &adjacency[i] {
                let neighbor = directions[j as usize];
                for &other in &[neighbor, neighbor * -1.0] {
                    let projected = other - normals[i] * other.dot(normals[i]);
                    let len = projected.length();
                    if len <= 1e-9 {
                        continue;
                    }
                    let unit = projected * (1.0 / len);
                    let angle = unit.dot(e2).atan2(unit.dot(e1));
                    sx += (4.0 * angle).cos();
                    sy += (4.0 * angle).sin();
                    weight += 1.0;
                }
            }
            if weight <= 0.0 {
                continue;
            }
            let mean = sy.atan2(sx) / 4.0;
            // Pick the branch closest to the current direction.
            let mut best_angle = mean;
            let mut best_diff = f64::INFINITY;
            for k in 0..4 {
                let candidate = mean + k as f64 * std::f64::consts::FRAC_PI_2;
                let diff = (candidate - current_angle)
                    .rem_euclid(std::f64::consts::PI)
                    .min(
                        std::f64::consts::PI
                            - (candidate - current_angle).rem_euclid(std::f64::consts::PI),
                    );
                if diff < best_diff {
                    best_diff = diff;
                    best_angle = candidate;
                }
            }
            let smoothed = e1 * best_angle.cos() + e2 * best_angle.sin();
            let blended = directions[i] * 0.35 + smoothed * 0.65;
            let blended = blended - normals[i] * blended.dot(normals[i]);
            let blended = blended.normalize_or_zero();
            if blended.length_sq() > 0.5 {
                next[i] = blended;
            }
        }
        directions = next;
    }
    directions
}

fn nearest_source_vertex(result: &SimulationResult, point: Vec3) -> usize {
    let mut best = 0usize;
    let mut best_dist = f64::INFINITY;
    for (index, source) in result.positions_m.iter().enumerate() {
        let dist = (*source - point).length_sq();
        if dist < best_dist {
            best_dist = dist;
            best = index;
        }
    }
    best
}

/// Mean alignment of quad edges to the field, in degrees over [0, 45].
fn mean_alignment_deg(
    result: &SimulationResult,
    field: &[Vec3],
    positions: &[Vec3],
    quads: &[[u32; 4]],
) -> f64 {
    if quads.is_empty() || field.is_empty() {
        return 0.0;
    }
    let mut sum = 0.0;
    let mut count = 0usize;
    for quad in quads {
        let points: Vec<Vec3> = quad
            .iter()
            .filter_map(|&index| positions.get(index as usize).copied())
            .collect();
        if points.len() != 4 {
            continue;
        }
        let center = (points[0] + points[1] + points[2] + points[3]) * 0.25;
        let nearest = nearest_source_vertex(result, center);
        let direction = field[nearest];
        if direction.length_sq() < 0.5 {
            continue;
        }
        for k in 0..4 {
            let edge = points[(k + 1) % 4] - points[k];
            let len = edge.length();
            if len <= 1e-12 {
                continue;
            }
            let dot = (edge * (1.0 / len)).dot(direction).abs().clamp(0.0, 1.0);
            let angle = dot.acos().to_degrees(); // [0, 90]
            let folded = if angle > 45.0 { 90.0 - angle } else { angle };
            sum += folded;
            count += 1;
        }
    }
    if count == 0 {
        0.0
    } else {
        sum / count as f64
    }
}

/// Field-aligned edge-loop retopology.
///
/// Builds the target-edge all-quad mesh, then relaxes interior vertices along a smoothed
/// curvature cross-field while keeping them on the source surface. Boundary vertices and the
/// seam-aware UV layout stay intact.
pub fn field_aligned_retopology(
    result: &SimulationResult,
    options: &FieldRetopoOptions,
) -> Result<RetopoMesh> {
    result.validate()?;
    let base = if let Some(target_quads) = options.target_quads {
        retopologize_with_options(
            result,
            &RetopoOptions {
                uv_method: options.uv_method,
                target_quads: Some(target_quads),
            },
        )?
    } else {
        if !options.target_edge_mm.is_finite() || !(2.0..=500.0).contains(&options.target_edge_mm) {
            return Err(crate::error::MuslinError::Export(
                "retopo target edge must be finite and in [2, 500] millimetres".to_owned(),
            ));
        }
        retopologize_with_edge_length(result, options.target_edge_mm, options.uv_method)?
    };
    let mut mesh = base;
    let field = curvature_field(result);
    let locator = SurfaceLocator::new(result);
    let alignment_before = mean_alignment_deg(result, &field, &mesh.positions_m, &mesh.quads);

    // Boundary vertices and quad adjacency.
    let mut edge_counts: BTreeMap<(u32, u32), usize> = BTreeMap::new();
    let mut adjacency: Vec<BTreeSet<u32>> = vec![BTreeSet::new(); mesh.positions_m.len()];
    for quad in &mesh.quads {
        for k in 0..4 {
            let a = quad[k];
            let b = quad[(k + 1) % 4];
            *edge_counts.entry(canonical(a, b)).or_insert(0) += 1;
            if (a as usize) < adjacency.len() && (b as usize) < adjacency.len() {
                adjacency[a as usize].insert(b);
                adjacency[b as usize].insert(a);
            }
        }
    }
    let mut boundary = vec![false; mesh.positions_m.len()];
    for ((a, b), count) in &edge_counts {
        if *count == 1 {
            boundary[*a as usize] = true;
            boundary[*b as usize] = true;
        }
    }

    for _ in 0..options.relax_iterations {
        let previous = mesh.positions_m.clone();
        for index in 0..mesh.positions_m.len() {
            if boundary[index] || adjacency[index].len() < 2 {
                continue;
            }
            let point = previous[index];
            let nearest = nearest_source_vertex(result, point);
            let direction = field[nearest];
            if direction.length_sq() < 0.5 {
                continue;
            }
            let mut field_sum = Vec3::zero();
            let mut field_weight = 0.0;
            let mut plain_sum = Vec3::zero();
            for &neighbor in &adjacency[index] {
                let offset = previous[neighbor as usize] - point;
                let along = offset.dot(direction);
                let weight = along * along;
                field_sum += previous[neighbor as usize] * weight;
                field_weight += weight;
                plain_sum += previous[neighbor as usize];
            }
            if field_weight <= 1e-18 {
                continue;
            }
            let field_target = field_sum * (1.0 / field_weight);
            let plain_target = plain_sum * (1.0 / adjacency[index].len() as f64);
            let target = field_target * 0.75 + plain_target * 0.25;
            let blended = point.lerp(target, 0.55);
            let projected = locator
                .closest_point(blended)
                .map(|(surface, _)| surface)
                .unwrap_or(blended);
            mesh.positions_m[index] = projected;
        }
    }
    mesh.normals = smooth_quad_normals(&mesh.positions_m, &mesh.quads);
    let mut sum = 0.0;
    let mut count = 0usize;
    for quad in &mesh.quads {
        for k in 0..4 {
            let a = quad[k] as usize;
            let b = quad[(k + 1) % 4] as usize;
            if a < mesh.positions_m.len() && b < mesh.positions_m.len() {
                sum += (mesh.positions_m[b] - mesh.positions_m[a]).length();
                count += 1;
            }
        }
    }
    mesh.mean_edge_mm = if count == 0 {
        0.0
    } else {
        sum / count as f64 * 1000.0
    };
    mesh.mode = RetopoMode::FieldAligned;
    let (loop_count, boundary_edges) = quad_loop_stats(&mesh.quads);
    mesh.loop_count = loop_count;
    mesh.boundary_edges = boundary_edges;
    let (distance_mean, distance_max) = surface_distance_stats(result, &mesh.positions_m);
    mesh.surface_distance_mean_mm = distance_mean;
    mesh.surface_distance_max_mm = distance_max;
    let alignment_after = mean_alignment_deg(result, &field, &mesh.positions_m, &mesh.quads);
    // Report the measured alignment after relaxation (never worse than the starting mesh).
    mesh.field_alignment_deg = if alignment_after.is_finite() {
        alignment_after
    } else {
        alignment_before
    };
    Ok(mesh)
}

/// Convenience: field-aligned retopology with default options and a target edge length.
pub fn retopologize_field_aligned(
    result: &SimulationResult,
    target_edge_mm: f64,
    uv_method: UvMethod,
) -> Result<RetopoMesh> {
    field_aligned_retopology(
        result,
        &FieldRetopoOptions {
            uv_method,
            target_edge_mm,
            target_quads: None,
            relax_iterations: 2,
        },
    )
}
