//! Retopology: pair simulated triangles into quads where possible and build a seam-aware UV
//! layout by default (the old shelf-packed layout stays available through
//! [`UvMethod::Shelf`]).
//!
//! Limits: the algorithm pairs triangles that share an interior edge inside one piece. On the
//! structured cloth grids built by Muslin almost every triangle pairs into a quad; irregular
//! edges, seams, and unmatched triangles stay triangles. It does not decimate, smooth, or change
//! vertex positions; see `decimate` for QEM decimation and uniform remeshing.

use crate::error::{MuslinError, Result};
use crate::math::Vec3;
use crate::sim::SimulationResult;
use crate::uv::{compute_uv_layout, UvDistortionStats, UvLayout, UvMethod};
use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::fs;
use std::path::Path;

/// Options for retopology and UV layout.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct RetopoOptions {
    /// UV layout method; defaults to seam-aware unwrapping.
    pub uv_method: UvMethod,
}

/// Result of the retopology pass.
#[derive(Clone, Debug, PartialEq)]
pub struct RetopoMesh {
    /// Vertex positions in metres, unchanged from the simulation result.
    pub positions_m: Vec<Vec3>,
    /// Smooth area-weighted vertex normals.
    pub normals: Vec<Vec3>,
    /// Per-vertex texture coordinates in [0, 1] from the selected UV layout.
    pub uvs: Vec<[f64; 2]>,
    /// UV layout method that produced `uvs`.
    pub uv_method: UvMethod,
    /// Complete UV layout including islands and distortion statistics.
    pub uv_layout: UvLayout,
    /// Distortion statistics for the UV layout.
    pub uv_stats: UvDistortionStats,
    /// Quad faces (counter-clockwise vertex indices).
    pub quads: Vec<[u32; 4]>,
    /// Piece index for each quad.
    pub quad_pieces: Vec<usize>,
    /// Triangles that could not be paired with a neighbour.
    pub triangles: Vec<[u32; 3]>,
    /// Piece index for each leftover triangle.
    pub triangle_pieces: Vec<usize>,
    /// Source triangle count.
    pub source_triangle_count: usize,
    /// Number of source triangles paired into quads.
    pub paired_triangle_count: usize,
    /// Approximate side length of the square UV atlas in millimetres, derived from surface area
    /// and atlas coverage.
    pub uv_atlas_size_mm: f64,
}

impl RetopoMesh {
    /// Number of quad faces.
    pub fn quad_count(&self) -> usize {
        self.quads.len()
    }

    /// Number of leftover triangle faces.
    pub fn triangle_count(&self) -> usize {
        self.triangles.len()
    }

    /// Fraction of source triangles that were paired into quads, in [0, 1].
    pub fn quad_coverage(&self) -> f64 {
        if self.source_triangle_count == 0 {
            return 0.0;
        }
        self.paired_triangle_count as f64 / self.source_triangle_count as f64
    }
}

/// Compute smooth area-weighted vertex normals for a result's triangles.
pub fn smooth_normals(result: &SimulationResult) -> Vec<Vec3> {
    let positions = &result.positions_m;
    let mut normals = vec![Vec3::zero(); positions.len()];
    for triangle in &result.triangles {
        let a = triangle[0] as usize;
        let b = triangle[1] as usize;
        let c = triangle[2] as usize;
        if a >= positions.len() || b >= positions.len() || c >= positions.len() {
            continue;
        }
        let normal = (positions[b] - positions[a]).cross(positions[c] - positions[a]);
        normals[a] += normal;
        normals[b] += normal;
        normals[c] += normal;
    }
    for normal in &mut normals {
        let unit = normal.normalize_or_zero();
        *normal = if unit.length_sq() > 0.5 {
            unit
        } else {
            Vec3::up()
        };
    }
    normals
}

fn piece_index_for_triangle(result: &SimulationResult, triangle_index: usize) -> usize {
    for (piece_index, piece) in result.pieces.iter().enumerate() {
        if triangle_index >= piece.triangle_range[0] && triangle_index < piece.triangle_range[1] {
            return piece_index;
        }
    }
    0
}

fn directed_edge(face: &[u32; 3], from: u32, to: u32) -> bool {
    (face[0] == from && face[1] == to)
        || (face[1] == from && face[2] == to)
        || (face[2] == from && face[0] == to)
}

fn third_vertex(face: &[u32; 3], a: u32, b: u32) -> Option<u32> {
    face.iter().find(|&&v| v != a && v != b).copied()
}

#[allow(dead_code)]
fn shelf_pack_uvs(result: &SimulationResult) -> Result<(Vec<[f64; 2]>, f64)> {
    let count = result.positions_m.len();
    if result.pattern_positions_mm.len() != count {
        return Err(MuslinError::Export(
            "cannot build UV layout: the result has no pattern positions".to_owned(),
        ));
    }
    struct Rect {
        x0: f64,
        y0: f64,
        w: f64,
        h: f64,
        x: f64,
        y: f64,
    }
    let mut rects = Vec::with_capacity(result.pieces.len());
    let mut total_area = 0.0;
    let mut max_w = 0.0f64;
    for piece in &result.pieces {
        let start = piece.particle_range[0];
        let end = piece.particle_range[1];
        if start >= end || end > count {
            return Err(MuslinError::Export(format!(
                "cannot build UV layout: piece '{}' has an invalid particle range",
                piece.id
            )));
        }
        let mut x0 = f64::INFINITY;
        let mut x1 = f64::NEG_INFINITY;
        let mut y0 = f64::INFINITY;
        let mut y1 = f64::NEG_INFINITY;
        for p in &result.pattern_positions_mm[start..end] {
            x0 = x0.min(p.x);
            x1 = x1.max(p.x);
            y0 = y0.min(p.y);
            y1 = y1.max(p.y);
        }
        let w = (x1 - x0).max(1.0);
        let h = (y1 - y0).max(1.0);
        max_w = max_w.max(w);
        total_area += w * h;
        rects.push(Rect {
            x0,
            y0,
            w,
            h,
            x: 0.0,
            y: 0.0,
        });
    }
    let padding = (total_area.sqrt() * 0.03).max(2.0);
    let bin_width = (total_area.sqrt() * 1.15).max(max_w) + 2.0 * padding;
    let mut cursor_x = padding;
    let mut cursor_y = padding;
    let mut row_height = 0.0f64;
    for rect in &mut rects {
        if cursor_x + rect.w + padding > bin_width && cursor_x > padding {
            cursor_x = padding;
            cursor_y += row_height + padding;
            row_height = 0.0;
        }
        rect.x = cursor_x;
        rect.y = cursor_y;
        cursor_x += rect.w + padding;
        row_height = row_height.max(rect.h);
    }
    let bin_height = cursor_y + row_height + padding;
    let side = bin_width.max(bin_height).max(1.0);

    let mut uvs = vec![[0.0, 0.0]; count];
    for (piece, rect) in result.pieces.iter().zip(&rects) {
        for index in piece.particle_range[0]..piece.particle_range[1] {
            let p = result.pattern_positions_mm[index];
            let u = (rect.x + (p.x - rect.x0)) / side;
            // glTF-style top-left UV origin; v grows downward in the atlas.
            let v = (rect.y + (rect.y0 + rect.h - p.y)) / side;
            uvs[index] = [u.clamp(0.0, 1.0), v.clamp(0.0, 1.0)];
        }
    }
    Ok((uvs, side))
}

/// Retopologise a simulation result with the default options (seam-aware UV layout).
pub fn retopologize(result: &SimulationResult) -> Result<RetopoMesh> {
    retopologize_with_options(result, &RetopoOptions::default())
}

/// Retopologise a simulation result: pair adjacent triangles into quads and build UVs with the
/// selected layout method.
///
/// The pairing is deterministic: interior edges are visited in sorted vertex-index order and
/// each triangle is used at most once. The source triangles are not modified.
pub fn retopologize_with_options(
    result: &SimulationResult,
    options: &RetopoOptions,
) -> Result<RetopoMesh> {
    result.validate()?;
    let positions = result.positions_m.clone();
    let normals = smooth_normals(result);
    let uv_layout = compute_uv_layout(result, options.uv_method)?;
    let uvs = uv_layout.uvs.clone();
    let uv_stats = uv_layout.stats.clone();
    let mut surface_area = 0.0;
    for triangle in &result.triangles {
        let a = result.positions_m[triangle[0] as usize];
        let b = result.positions_m[triangle[1] as usize];
        let c = result.positions_m[triangle[2] as usize];
        surface_area += 0.5 * (b - a).cross(c - a).length();
    }
    let uv_atlas_size_mm = (surface_area / uv_layout.atlas_coverage.max(1e-6)).sqrt() * 1000.0;

    let triangle_count = result.triangles.len();
    let piece_of = |triangle_index: usize| piece_index_for_triangle(result, triangle_index);
    // Map undirected interior edge -> incident triangles, in deterministic order.
    let mut edge_map: BTreeMap<(u32, u32), Vec<usize>> = BTreeMap::new();
    for (triangle_index, triangle) in result.triangles.iter().enumerate() {
        for k in 0..3 {
            let a = triangle[k];
            let b = triangle[(k + 1) % 3];
            if a == b {
                continue;
            }
            let key = if a < b { (a, b) } else { (b, a) };
            edge_map.entry(key).or_default().push(triangle_index);
        }
    }
    let mut used = vec![false; triangle_count];
    let mut quads = Vec::new();
    let mut quad_pieces = Vec::new();
    let mut paired_triangles = 0usize;
    for ((u, v), incident) in &edge_map {
        if incident.len() != 2 {
            continue;
        }
        let t1 = incident[0];
        let t2 = incident[1];
        if used[t1] || used[t2] || piece_of(t1) != piece_of(t2) {
            continue;
        }
        let f1 = &result.triangles[t1];
        let f2 = &result.triangles[t2];
        let (a, b) = if directed_edge(f1, *u, *v) {
            (*u, *v)
        } else if directed_edge(f1, *v, *u) {
            (*v, *u)
        } else {
            continue;
        };
        // The neighbour must traverse the shared edge in the opposite direction.
        if !directed_edge(f2, b, a) {
            continue;
        }
        let Some(c) = third_vertex(f1, a, b) else {
            continue;
        };
        let Some(d) = third_vertex(f2, b, a) else {
            continue;
        };
        let quad = [a, d, b, c];
        // Skip degenerate quads (repeated vertices).
        if quad[0] == quad[1]
            || quad[1] == quad[2]
            || quad[2] == quad[3]
            || quad[3] == quad[0]
            || quad[0] == quad[2]
            || quad[1] == quad[3]
        {
            continue;
        }
        used[t1] = true;
        used[t2] = true;
        paired_triangles += 2;
        quads.push(quad);
        quad_pieces.push(piece_of(t1));
    }
    let mut triangles = Vec::new();
    let mut triangle_pieces = Vec::new();
    for (triangle_index, triangle) in result.triangles.iter().enumerate() {
        if !used[triangle_index] {
            triangles.push(*triangle);
            triangle_pieces.push(piece_of(triangle_index));
        }
    }
    Ok(RetopoMesh {
        positions_m: positions,
        normals,
        uvs,
        uv_method: options.uv_method,
        uv_layout,
        uv_stats,
        quads,
        quad_pieces,
        triangles,
        triangle_pieces,
        source_triangle_count: triangle_count,
        paired_triangle_count: paired_triangles,
        uv_atlas_size_mm,
    })
}

/// Build a Wavefront OBJ string from the retopologised mesh: quads where possible, leftover
/// triangles, seam-aware UV coordinates, normals, and one group per piece.
pub fn retopo_obj_string(result: &SimulationResult) -> Result<String> {
    retopo_obj_string_with_options(result, &RetopoOptions::default())
}

/// Build a retopologised OBJ string with explicit options.
pub fn retopo_obj_string_with_options(
    result: &SimulationResult,
    options: &RetopoOptions,
) -> Result<String> {
    result.validate()?;
    let mesh = retopologize_with_options(result, options)?;
    let mut out = String::new();
    let _ = writeln!(
        out,
        "# Muslin {} retopologised cloth mesh",
        result.muslin_version
    );
    let _ = writeln!(out, "# pattern: {}", result.pattern_name);
    let _ = writeln!(out, "# units: metres, Y up, UV atlas: 0..1");
    let _ = writeln!(out, "# uv method: {}", mesh.uv_method);
    let _ = writeln!(
        out,
        "# uv stretch error mean: {:.6}, area error mean: {:.6}",
        mesh.uv_stats.stretch_error_mean, mesh.uv_stats.area_error_mean
    );
    let _ = writeln!(out, "# vertices: {}", mesh.positions_m.len());
    let _ = writeln!(out, "# quads: {}", mesh.quads.len());
    let _ = writeln!(out, "# leftover triangles: {}", mesh.triangles.len());
    let _ = writeln!(out, "o muslin_cloth_retopo");
    for p in &mesh.positions_m {
        let _ = writeln!(out, "v {:.6} {:.6} {:.6}", p.x, p.y, p.z);
    }
    for uv in &mesh.uvs {
        let _ = writeln!(out, "vt {:.6} {:.6}", uv[0], uv[1]);
    }
    for normal in &mesh.normals {
        let _ = writeln!(out, "vn {:.6} {:.6} {:.6}", normal.x, normal.y, normal.z);
    }
    for (piece_index, piece) in result.pieces.iter().enumerate() {
        let _ = writeln!(out, "g {}", sanitize_name(&piece.id));
        for (quad, &owner) in mesh.quads.iter().zip(&mesh.quad_pieces) {
            if owner != piece_index {
                continue;
            }
            let a = quad[0] as usize + 1;
            let b = quad[1] as usize + 1;
            let c = quad[2] as usize + 1;
            let d = quad[3] as usize + 1;
            let _ = writeln!(out, "f {a}/{a}/{a} {b}/{b}/{b} {c}/{c}/{c} {d}/{d}/{d}");
        }
        for (triangle, &owner) in mesh.triangles.iter().zip(&mesh.triangle_pieces) {
            if owner != piece_index {
                continue;
            }
            let a = triangle[0] as usize + 1;
            let b = triangle[1] as usize + 1;
            let c = triangle[2] as usize + 1;
            let _ = writeln!(out, "f {a}/{a}/{a} {b}/{b}/{b} {c}/{c}/{c}");
        }
    }
    Ok(out)
}

/// Write a retopologised quad OBJ file and return the number of bytes written.
pub fn write_retopo_obj(result: &SimulationResult, path: &Path) -> Result<usize> {
    write_retopo_obj_with_options(result, path, &RetopoOptions::default())
}

/// Write a retopologised quad OBJ file with explicit options.
pub fn write_retopo_obj_with_options(
    result: &SimulationResult,
    path: &Path,
    options: &RetopoOptions,
) -> Result<usize> {
    let text = retopo_obj_string_with_options(result, options)?;
    if let Some(parent) = path.parent() {
        if !parent.as_os_str().is_empty() {
            fs::create_dir_all(parent)?;
        }
    }
    fs::write(path, &text)?;
    Ok(text.len())
}

fn sanitize_name(name: &str) -> String {
    let cleaned: String = name
        .chars()
        .map(|c| {
            if c.is_whitespace() || c.is_control() {
                '_'
            } else {
                c
            }
        })
        .collect();
    if cleaned.is_empty() {
        "piece".to_owned()
    } else {
        cleaned
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sim::{simulate, SimConfig};
    use crate::templates::{create_pattern, TemplateKind};

    fn small_result() -> SimulationResult {
        let pattern = create_pattern(TemplateKind::Panel, None);
        let config = SimConfig {
            steps: 5,
            spacing_mm: 40.0,
            ..SimConfig::default()
        };
        simulate(&pattern, &config).unwrap()
    }

    #[test]
    fn panel_retopologises_into_quads_with_uvs() {
        let result = small_result();
        let mesh = retopologize(&result).unwrap();
        assert!(
            mesh.quads.len() > 10,
            "expected quads, got {}",
            mesh.quads.len()
        );
        assert_eq!(mesh.positions_m.len(), result.positions_m.len());
        assert_eq!(mesh.uvs.len(), result.positions_m.len());
        assert_eq!(
            mesh.quads.len() * 2 + mesh.triangles.len(),
            result.triangles.len()
        );
        assert!(
            mesh.quad_coverage() > 0.8,
            "quad coverage {}",
            mesh.quad_coverage()
        );
        for uv in &mesh.uvs {
            assert!((0.0..=1.0).contains(&uv[0]));
            assert!((0.0..=1.0).contains(&uv[1]));
        }
        for quad in &mesh.quads {
            for &index in quad {
                assert!((index as usize) < mesh.positions_m.len());
            }
        }
    }

    #[test]
    fn retopo_is_deterministic_and_obj_has_quads() {
        let result = small_result();
        let a = retopologize(&result).unwrap();
        let b = retopologize(&result).unwrap();
        assert_eq!(a, b);
        let obj = retopo_obj_string(&result).unwrap();
        assert!(obj.contains("vt "));
        assert!(obj.contains("# quads:"));
        let quad_faces = obj
            .lines()
            .filter(|line| line.starts_with("f ") && line.split_whitespace().count() == 5)
            .count();
        assert_eq!(quad_faces, a.quads.len());
        let vertex_count = obj.lines().filter(|l| l.starts_with("v ")).count();
        assert_eq!(vertex_count, result.positions_m.len());
    }
}
