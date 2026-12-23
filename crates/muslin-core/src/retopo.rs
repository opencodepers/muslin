//! Retopology: convert the simulated cloth triangles into an all-quad mesh and build a
//! seam-aware UV layout by default (the old shelf-packed layout stays available through
//! [`UvMethod::Shelf`]).
//!
//! The remesher is deterministic and works per piece so seams stay open boundaries:
//!
//! 1. With no target, every source triangle becomes three quads by one linear Catmull-Clark
//!    subdivision step: the three original corners plus one edge point per triangle edge
//!    (midpoint) and one face point per triangle (centroid). The output therefore has exactly
//!    `3 * source_triangles` quads and zero leftover triangles.
//! 2. With `target_quads: Some(n)`, the source mesh is first reduced with QEM decimation
//!    (`decimate::process_mesh`, seam vertices pinned) to at most `floor(n / 3)` triangles,
//!    then subdivided into quads. The result is an upper budget: seam or piece constraints can
//!    leave the actual count above the requested value, and the report always gives the real
//!    count.
//!
//! Vertex positions, UVs, and normals are computed directly on the quad mesh. UVs are taken
//! from the selected layout of the source surface and averaged onto edge and face points, so
//! existing UV islands are preserved. No smoothing pass is applied and the algorithm is not
//! field-aligned; it is a linear QEM + Catmull-Clark quad remesher.

use crate::decimate::{process_mesh, MeshProcessOptions, RemeshMode};
use crate::error::{MuslinError, Result};
use crate::math::Vec3;
use crate::sim::SimulationResult;
use crate::uv::{compute_uv_layout, UvDistortionStats, UvLayout, UvMethod};
use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::fs;
use std::path::Path;

/// Retopology mode.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RetopoMode {
    /// Existing target-edge (or target-quad) Catmull-Clark quad remesh.
    #[default]
    TargetEdge,
    /// Field-aligned edge-loop retopology that follows the curvature field.
    FieldAligned,
}

impl RetopoMode {
    /// Parse a retopology mode name.
    pub fn parse(value: &str) -> Result<Self> {
        value.trim().to_ascii_lowercase().replace('-', "_").parse()
    }
}

impl std::fmt::Display for RetopoMode {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            Self::TargetEdge => "target_edge",
            Self::FieldAligned => "field_aligned",
        })
    }
}

impl std::str::FromStr for RetopoMode {
    type Err = MuslinError;
    fn from_str(value: &str) -> Result<Self> {
        match value.trim().to_ascii_lowercase().replace('-', "_").as_str() {
            "target_edge" | "target" | "edge" | "existing" => Ok(Self::TargetEdge),
            "field_aligned" | "field" | "loops" | "edge_loop" | "edge_loops" => {
                Ok(Self::FieldAligned)
            }
            other => Err(MuslinError::Export(format!(
                "unknown retopo mode '{other}' (expected target_edge or field_aligned)"
            ))),
        }
    }
}

/// Options for retopology and UV layout.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct RetopoOptions {
    /// UV layout method; defaults to seam-aware unwrapping.
    pub uv_method: UvMethod,
    /// Optional upper budget for the number of output quads. When absent, the output has
    /// `3 * source_triangles` quads (one linear Catmull-Clark step on the source triangles).
    pub target_quads: Option<usize>,
}

/// Result of the all-quad retopology pass.
#[derive(Clone, Debug, PartialEq)]
pub struct RetopoMesh {
    /// Vertex positions in metres for the remeshed quad mesh.
    pub positions_m: Vec<Vec3>,
    /// Smooth area-weighted vertex normals for the quad mesh.
    pub normals: Vec<Vec3>,
    /// Per-vertex texture coordinates in [0, 1] interpolated from the source UV layout.
    pub uvs: Vec<[f64; 2]>,
    /// UV layout method that produced the source UVs.
    pub uv_method: UvMethod,
    /// Source UV layout including islands and distortion statistics.
    pub uv_layout: UvLayout,
    /// Distortion statistics for the source UV layout.
    pub uv_stats: UvDistortionStats,
    /// Quad faces (counter-clockwise vertex indices).
    pub quads: Vec<[u32; 4]>,
    /// Piece index for each quad.
    pub quad_pieces: Vec<usize>,
    /// Residual triangles. Always empty for this all-quad remesher; kept for compatibility.
    pub triangles: Vec<[u32; 3]>,
    /// Piece index for each residual triangle.
    pub triangle_pieces: Vec<usize>,
    /// Source triangle count before remeshing.
    pub source_triangle_count: usize,
    /// Source vertices represented in the output quads.
    pub paired_triangle_count: usize,
    /// Requested quad budget, when any.
    pub target_quads: Option<usize>,
    /// Requested output quad edge length in millimetres, when any.
    pub target_edge_mm: Option<f64>,
    /// Mean edge length of the output quads in millimetres.
    pub mean_edge_mm: f64,
    /// True when the output contains only quads (no residual triangles).
    pub quad_only: bool,
    /// Approximate side length of the square UV atlas in millimetres, derived from surface area
    /// and atlas coverage.
    pub uv_atlas_size_mm: f64,
    /// Retopology mode that produced this mesh.
    pub mode: RetopoMode,
    /// Number of edge loops (connected quad-edge strips along both directions).
    pub loop_count: usize,
    /// Number of quad boundary edges (edges that belong to one quad).
    pub boundary_edges: usize,
    /// Mean distance from output vertices to the source surface in millimetres.
    pub surface_distance_mean_mm: f64,
    /// Maximum distance from output vertices to the source surface in millimetres.
    pub surface_distance_max_mm: f64,
    /// Mean angle between quad edges and the curvature cross-field in degrees (0 is perfectly
    /// aligned; target-edge meshes report 0 and are not field-guided).
    pub field_alignment_deg: f64,
}

impl RetopoMesh {
    /// Number of quad faces.
    pub fn quad_count(&self) -> usize {
        self.quads.len()
    }

    /// Number of leftover triangle faces (always zero for the all-quad remesher).
    pub fn triangle_count(&self) -> usize {
        self.triangles.len()
    }

    /// Fraction of output faces that are quads, in [0, 1]. All-quad output returns 1.0.
    pub fn quad_coverage(&self) -> f64 {
        let faces = self.quads.len() + self.triangles.len();
        if faces == 0 {
            return 0.0;
        }
        self.quads.len() as f64 / faces as f64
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

pub(crate) fn smooth_quad_normals(positions: &[Vec3], quads: &[[u32; 4]]) -> Vec<Vec3> {
    let mut normals = vec![Vec3::zero(); positions.len()];
    for quad in quads {
        let a = quad[0] as usize;
        let b = quad[1] as usize;
        let c = quad[2] as usize;
        let d = quad[3] as usize;
        if a >= positions.len()
            || b >= positions.len()
            || c >= positions.len()
            || d >= positions.len()
        {
            continue;
        }
        let normal = (positions[b] - positions[a]).cross(positions[c] - positions[a])
            + (positions[c] - positions[a]).cross(positions[d] - positions[a]);
        for &index in &[a, b, c, d] {
            normals[index] += normal;
        }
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

struct QuadMeshData {
    positions: Vec<Vec3>,
    uvs: Vec<[f64; 2]>,
    quads: Vec<[u32; 4]>,
    quad_pieces: Vec<usize>,
}

/// Build an all-quad mesh by one linear Catmull-Clark step from the given triangle mesh data.
///
/// `triangles` and `triangle_pieces` must be parallel; positions and UVs are the source
/// surface. Source vertices are reused, and each source triangle adds one face point and each
/// source edge adds one edge point.
fn catmull_clark_quads(
    source_positions: &[Vec3],
    source_uvs: &[[f64; 2]],
    triangles: &[[u32; 3]],
    triangle_pieces: &[usize],
) -> QuadMeshData {
    let mut positions = source_positions.to_vec();
    let mut uvs = source_uvs.to_vec();
    for uv in &mut uvs {
        uv[0] = uv[0].clamp(0.0, 1.0);
        uv[1] = uv[1].clamp(0.0, 1.0);
    }
    let mut edge_points: BTreeMap<(usize, u32, u32), u32> = BTreeMap::new();
    let mut quads = Vec::with_capacity(triangles.len() * 3);
    let mut quad_pieces = Vec::with_capacity(triangles.len() * 3);

    let edge_point = |piece: usize,
                      a: u32,
                      b: u32,
                      positions: &mut Vec<Vec3>,
                      uvs: &mut Vec<[f64; 2]>,
                      edge_points: &mut BTreeMap<(usize, u32, u32), u32>|
     -> u32 {
        let key = if a < b { (piece, a, b) } else { (piece, b, a) };
        if let Some(&index) = edge_points.get(&key) {
            return index;
        }
        let index = positions.len() as u32;
        let pa = positions[a as usize];
        let pb = positions[b as usize];
        positions.push((pa + pb) * 0.5);
        let ua = uvs[a as usize];
        let ub = uvs[b as usize];
        uvs.push([
            ((ua[0] + ub[0]) * 0.5).clamp(0.0, 1.0),
            ((ua[1] + ub[1]) * 0.5).clamp(0.0, 1.0),
        ]);
        edge_points.insert(key, index);
        index
    };

    for (triangle_index, triangle) in triangles.iter().enumerate() {
        let [a, b, c] = *triangle;
        let piece = triangle_pieces.get(triangle_index).copied().unwrap_or(0);
        let face_point = positions.len() as u32;
        let pa = positions[a as usize];
        let pb = positions[b as usize];
        let pc = positions[c as usize];
        positions.push((pa + pb + pc) * (1.0 / 3.0));
        let ua = uvs[a as usize];
        let ub = uvs[b as usize];
        let uc = uvs[c as usize];
        uvs.push([
            ((ua[0] + ub[0] + uc[0]) / 3.0).clamp(0.0, 1.0),
            ((ua[1] + ub[1] + uc[1]) / 3.0).clamp(0.0, 1.0),
        ]);
        let e_ab = edge_point(piece, a, b, &mut positions, &mut uvs, &mut edge_points);
        let e_bc = edge_point(piece, b, c, &mut positions, &mut uvs, &mut edge_points);
        let e_ca = edge_point(piece, c, a, &mut positions, &mut uvs, &mut edge_points);
        // Three counter-clockwise quads around the source triangle's face point.
        for quad in [
            [a, e_ab, face_point, e_ca],
            [b, e_bc, face_point, e_ab],
            [c, e_ca, face_point, e_bc],
        ] {
            quads.push(quad);
            quad_pieces.push(piece);
        }
    }
    QuadMeshData {
        positions,
        uvs,
        quads,
        quad_pieces,
    }
}

/// Retopologise a simulation result with the default options (all quads, seam-aware UVs).
pub fn retopologize(result: &SimulationResult) -> Result<RetopoMesh> {
    retopologize_with_options(result, &RetopoOptions::default())
}

/// Retopologise a simulation result into an all-quad mesh.
///
/// Without a target, each source triangle is split into three quads (linear Catmull-Clark).
/// With `target_quads: Some(n)`, the mesh is QEM-decimated first to fit the quad budget and
/// then converted to quads. Seams and piece boundaries stay open boundaries.
pub fn retopologize_with_options(
    result: &SimulationResult,
    options: &RetopoOptions,
) -> Result<RetopoMesh> {
    result.validate()?;
    if let Some(target) = options.target_quads {
        if target < 4 {
            return Err(MuslinError::Export(
                "retopo quad target must be at least 4".to_owned(),
            ));
        }
    }
    let uv_layout = compute_uv_layout(result, options.uv_method)?;
    let source_uvs = uv_layout.uvs.clone();
    let uv_stats = uv_layout.stats.clone();
    let mut surface_area = 0.0;
    for triangle in &result.triangles {
        let a = result.positions_m[triangle[0] as usize];
        let b = result.positions_m[triangle[1] as usize];
        let c = result.positions_m[triangle[2] as usize];
        surface_area += 0.5 * (b - a).cross(c - a).length();
    }
    let uv_atlas_size_mm = (surface_area / uv_layout.atlas_coverage.max(1e-6)).sqrt() * 1000.0;
    let source_triangle_count = result.triangles.len();

    let (base_positions, base_uvs, base_triangles, base_triangle_pieces) =
        match options.target_quads {
            Some(target) if source_triangle_count * 3 > target => {
                // Each source triangle becomes three quads, so the triangle budget is floor(q/3).
                let triangle_budget = (target / 3).max(4);
                let processed = process_mesh(
                    result,
                    &source_uvs,
                    &MeshProcessOptions {
                        decimate_triangles: Some(triangle_budget),
                        ..MeshProcessOptions::default()
                    },
                )?;
                (
                    processed.positions_m,
                    processed.uvs,
                    processed.triangles,
                    processed.triangle_pieces,
                )
            }
            _ => {
                let triangle_pieces: Vec<usize> = (0..source_triangle_count)
                    .map(|triangle_index| piece_index_for_triangle(result, triangle_index))
                    .collect();
                (
                    result.positions_m.clone(),
                    source_uvs,
                    result.triangles.clone(),
                    triangle_pieces,
                )
            }
        };

    let data = catmull_clark_quads(
        &base_positions,
        &base_uvs,
        &base_triangles,
        &base_triangle_pieces,
    );
    let QuadMeshData {
        positions: positions_m,
        uvs,
        quads,
        quad_pieces,
    } = data;
    let normals = smooth_quad_normals(&positions_m, &quads);
    let quad_only = true;
    let mean_edge_mm = mean_quad_edge_mm(&positions_m, &quads);
    let (loop_count, boundary_edges) = crate::edge_loops::quad_loop_stats(&quads);
    let (surface_distance_mean_mm, surface_distance_max_mm) =
        crate::edge_loops::surface_distance_stats(result, &positions_m);
    Ok(RetopoMesh {
        positions_m,
        normals,
        uvs,
        uv_method: options.uv_method,
        uv_layout,
        uv_stats,
        quads,
        quad_pieces,
        triangles: Vec::new(),
        triangle_pieces: Vec::new(),
        source_triangle_count,
        paired_triangle_count: source_triangle_count,
        target_quads: options.target_quads,
        target_edge_mm: None,
        mean_edge_mm,
        quad_only,
        uv_atlas_size_mm,
        mode: RetopoMode::TargetEdge,
        loop_count,
        boundary_edges,
        surface_distance_mean_mm,
        surface_distance_max_mm,
        field_alignment_deg: 0.0,
    })
}

fn mean_quad_edge_mm(positions: &[Vec3], quads: &[[u32; 4]]) -> f64 {
    let mut sum = 0.0;
    let mut count = 0usize;
    for quad in quads {
        for k in 0..4 {
            let a = quad[k] as usize;
            let b = quad[(k + 1) % 4] as usize;
            if a < positions.len() && b < positions.len() {
                sum += (positions[b] - positions[a]).length();
                count += 1;
            }
        }
    }
    if count == 0 {
        0.0
    } else {
        sum / count as f64 * 1000.0
    }
}

/// Retopologise a simulation result with a target output quad edge length in millimetres.
///
/// The source mesh is first uniformly remeshed (edge splits and collapses, seam and boundary
/// vertices pinned), then converted to quads with one linear Catmull-Clark step. The remesh
/// target is set so the final quad edges land close to `target_edge_mm`; the actual mean edge
/// length is reported in [`RetopoMesh::mean_edge_mm`].
pub fn retopologize_with_edge_length(
    result: &SimulationResult,
    target_edge_mm: f64,
    uv_method: UvMethod,
) -> Result<RetopoMesh> {
    result.validate()?;
    if !target_edge_mm.is_finite() || !(2.0..=500.0).contains(&target_edge_mm) {
        return Err(MuslinError::Export(
            "retopo target edge must be finite and in [2, 500] millimetres".to_owned(),
        ));
    }
    let uv_layout = compute_uv_layout(result, uv_method)?;
    let source_uvs = uv_layout.uvs.clone();
    let uv_stats = uv_layout.stats.clone();
    let mut surface_area = 0.0;
    for triangle in &result.triangles {
        let a = result.positions_m[triangle[0] as usize];
        let b = result.positions_m[triangle[1] as usize];
        let c = result.positions_m[triangle[2] as usize];
        surface_area += 0.5 * (b - a).cross(c - a).length();
    }
    let uv_atlas_size_mm = (surface_area / uv_layout.atlas_coverage.max(1e-6)).sqrt() * 1000.0;
    let source_triangle_count = result.triangles.len();
    // One Catmull-Clark step halves triangle edges into quad edges, so remesh the source to
    // roughly twice the requested output edge length.
    let remesh = process_mesh(
        result,
        &source_uvs,
        &MeshProcessOptions {
            decimate_triangles: None,
            remesh: RemeshMode::Uniform,
            target_edge_mm: Some(target_edge_mm * 2.0),
        },
    )?;
    let data = catmull_clark_quads(
        &remesh.positions_m,
        &remesh.uvs,
        &remesh.triangles,
        &remesh.triangle_pieces,
    );
    let QuadMeshData {
        positions: positions_m,
        uvs,
        quads,
        quad_pieces,
    } = data;
    let normals = smooth_quad_normals(&positions_m, &quads);
    let mean_edge_mm = mean_quad_edge_mm(&positions_m, &quads);
    let (loop_count, boundary_edges) = crate::edge_loops::quad_loop_stats(&quads);
    let (surface_distance_mean_mm, surface_distance_max_mm) =
        crate::edge_loops::surface_distance_stats(result, &positions_m);
    Ok(RetopoMesh {
        positions_m,
        normals,
        uvs,
        uv_method,
        uv_layout,
        uv_stats,
        quads,
        quad_pieces,
        triangles: Vec::new(),
        triangle_pieces: Vec::new(),
        source_triangle_count,
        paired_triangle_count: source_triangle_count,
        target_quads: None,
        target_edge_mm: Some(target_edge_mm),
        mean_edge_mm,
        quad_only: true,
        uv_atlas_size_mm,
        mode: RetopoMode::TargetEdge,
        loop_count,
        boundary_edges,
        surface_distance_mean_mm,
        surface_distance_max_mm,
        field_alignment_deg: 0.0,
    })
}

/// Build a retopologised quad OBJ string with a target edge length.
pub fn retopo_obj_string_with_edge_length(
    result: &SimulationResult,
    target_edge_mm: f64,
    uv_method: UvMethod,
) -> Result<String> {
    let mesh = retopologize_with_edge_length(result, target_edge_mm, uv_method)?;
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
        "# target edge (mm): {:.3}, mean quad edge (mm): {:.3}",
        target_edge_mm, mesh.mean_edge_mm
    );
    let _ = writeln!(out, "# vertices: {}", mesh.positions_m.len());
    let _ = writeln!(out, "# quads: {}", mesh.quads.len());
    let _ = writeln!(out, "# leftover triangles: {}", mesh.triangles.len());
    let _ = writeln!(out, "# quad only: {}", mesh.quad_only);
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
    }
    Ok(out)
}

/// Write a retopologised quad OBJ with a target edge length and return bytes written.
pub fn write_retopo_obj_with_edge_length(
    result: &SimulationResult,
    path: &Path,
    target_edge_mm: f64,
    uv_method: UvMethod,
) -> Result<usize> {
    let text = retopo_obj_string_with_edge_length(result, target_edge_mm, uv_method)?;
    if let Some(parent) = path.parent() {
        if !parent.as_os_str().is_empty() {
            fs::create_dir_all(parent)?;
        }
    }
    fs::write(path, &text)?;
    Ok(text.len())
}

/// Build a Wavefront OBJ string from the all-quad retopologised mesh: quad faces, UV
/// coordinates, normals, and one group per piece.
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
    let _ = writeln!(out, "# quad only: {}", mesh.quad_only);
    if let Some(target) = mesh.target_quads {
        let _ = writeln!(out, "# target quads: {target}");
    }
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
    use std::collections::BTreeMap;

    fn small_result() -> SimulationResult {
        let pattern = create_pattern(TemplateKind::Panel, None);
        let config = SimConfig {
            steps: 5,
            spacing_mm: 40.0,
            ..SimConfig::default()
        };
        simulate(&pattern, &config).unwrap()
    }

    fn quad_edge_counts(quads: &[[u32; 4]]) -> BTreeMap<(u32, u32), usize> {
        let mut counts = BTreeMap::new();
        for quad in quads {
            for k in 0..4 {
                let a = quad[k];
                let b = quad[(k + 1) % 4];
                let key = if a < b { (a, b) } else { (b, a) };
                *counts.entry(key).or_insert(0) += 1;
            }
        }
        counts
    }

    fn triangle_boundary_edges(triangles: &[[u32; 3]]) -> usize {
        let mut counts: BTreeMap<(u32, u32), usize> = BTreeMap::new();
        for triangle in triangles {
            for k in 0..3 {
                let a = triangle[k];
                let b = triangle[(k + 1) % 3];
                let key = if a < b { (a, b) } else { (b, a) };
                *counts.entry(key).or_insert(0) += 1;
            }
        }
        counts.values().filter(|&&count| count == 1).count()
    }

    #[test]
    fn panel_retopologises_all_quads_with_uvs() {
        let result = small_result();
        let mesh = retopologize(&result).unwrap();
        assert_eq!(mesh.triangles.len(), 0);
        assert_eq!(mesh.triangle_count(), 0);
        assert!(mesh.quad_only);
        assert_eq!(mesh.quad_coverage(), 1.0);
        assert_eq!(mesh.quads.len(), result.triangles.len() * 3);
        assert_eq!(mesh.positions_m.len(), mesh.normals.len());
        assert_eq!(mesh.positions_m.len(), mesh.uvs.len());
        assert!(
            mesh.positions_m.len() > result.positions_m.len(),
            "edge and face points should be added"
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
        assert_eq!(
            mesh.quads.len(),
            mesh.quad_pieces.len(),
            "every quad needs a piece"
        );
        let _ = mesh.uv_atlas_size_mm;
    }

    #[test]
    fn boundary_edges_are_subdivided_not_removed() {
        let result = small_result();
        let mesh = retopologize(&result).unwrap();
        let source_boundary = triangle_boundary_edges(&result.triangles);
        let quad_edges = quad_edge_counts(&mesh.quads);
        let output_boundary = quad_edges.values().filter(|&&count| count == 1).count();
        assert_eq!(output_boundary, source_boundary * 2);
    }

    #[test]
    fn retopo_is_deterministic_and_obj_has_only_quads() {
        let result = small_result();
        let a = retopologize(&result).unwrap();
        let b = retopologize(&result).unwrap();
        assert_eq!(a, b);
        let obj = retopo_obj_string(&result).unwrap();
        assert!(obj.contains("vt "));
        assert!(obj.contains("# quads:"));
        assert!(obj.contains("# leftover triangles: 0"));
        assert!(obj.contains("# quad only: true"));
        assert!(!obj.contains("# target quads:"));
        let quad_faces = obj
            .lines()
            .filter(|line| line.starts_with("f ") && line.split_whitespace().count() == 5)
            .count();
        let tri_faces = obj
            .lines()
            .filter(|line| line.starts_with("f ") && line.split_whitespace().count() == 4)
            .count();
        assert_eq!(quad_faces, a.quads.len());
        assert_eq!(tri_faces, 0);
        let vertex_count = obj.lines().filter(|l| l.starts_with("v ")).count();
        assert_eq!(vertex_count, a.positions_m.len());
    }

    #[test]
    fn target_quads_limits_the_quad_budget() {
        // Panel template seams pin every boundary vertex; use a larger T-shirt mesh so the
        // interior can be decimated to the budget while seams stay pinned.
        let pattern = create_pattern(TemplateKind::Tshirt, None);
        let config = SimConfig {
            steps: 2,
            spacing_mm: 50.0,
            ..SimConfig::default()
        };
        let result = simulate(&pattern, &config).unwrap();
        let natural = retopologize(&result).unwrap();
        let target = (natural.quads.len() / 2).max(12);
        let mesh = retopologize_with_options(
            &result,
            &RetopoOptions {
                target_quads: Some(target),
                ..RetopoOptions::default()
            },
        )
        .unwrap();
        assert_eq!(mesh.triangles.len(), 0);
        assert_eq!(mesh.quads.len() % 3, 0);
        assert!(
            mesh.quads.len() < natural.quads.len(),
            "expected decimation below natural {} quads, got {}",
            natural.quads.len(),
            mesh.quads.len()
        );
        assert!(
            mesh.quads.len() <= target,
            "expected at most {target} quads, got {}",
            mesh.quads.len()
        );
        assert_eq!(mesh.target_quads, Some(target));
        let obj = retopo_obj_string_with_options(
            &result,
            &RetopoOptions {
                target_quads: Some(target),
                ..RetopoOptions::default()
            },
        )
        .unwrap();
        assert!(obj.contains(&format!("# target quads: {target}")));
        assert!(obj.contains("# leftover triangles: 0"));
    }

    #[test]
    fn tiny_target_is_rejected() {
        let result = small_result();
        let err = retopologize_with_options(
            &result,
            &RetopoOptions {
                target_quads: Some(3),
                ..RetopoOptions::default()
            },
        )
        .unwrap_err();
        assert!(err.to_string().contains("at least 4"));
    }

    #[test]
    fn multi_piece_pattern_keeps_all_pieces_as_quads() {
        let pattern = create_pattern(TemplateKind::Tshirt, None);
        let config = SimConfig {
            steps: 2,
            spacing_mm: 60.0,
            ..SimConfig::default()
        };
        let result = simulate(&pattern, &config).unwrap();
        let mesh = retopologize(&result).unwrap();
        assert_eq!(mesh.triangles.len(), 0);
        assert_eq!(mesh.quads.len(), result.triangles.len() * 3);
        for piece_index in 0..result.pieces.len() {
            assert!(
                mesh.quad_pieces.contains(&piece_index),
                "piece {piece_index} has no quads"
            );
        }
        let obj = retopo_obj_string(&result).unwrap();
        let groups = obj.lines().filter(|line| line.starts_with("g ")).count();
        assert_eq!(groups, result.pieces.len());
    }
}
