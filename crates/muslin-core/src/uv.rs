//! Seam-aware UV unwrap with distortion measurement and atlas packing.
//!
//! Islands are connected triangle components after cutting along seam lines, piece boundaries, and
//! mesh boundaries. Each island is flattened with an LSCM-style least-squares conformal map
//! (normal equations solved by conjugate gradient) initialised from the pattern-space layout. If
//! the conformal solve does not reduce distortion, the island falls back to the pattern-space
//! projection. Islands are packed into one square atlas with padding, allowing 90-degree rotation.
//! The old shelf-packed layout remains available through [`shelf_uv_layout`].
//!
//! Distortion is measured from every non-degenerate triangle: the 2x2 Jacobian from the triangle's
//! 3D plane to UV space gives singular values `s1 >= s2`. Stretch error is `|ln(s1 / s2)|` (zero for
//! a conformal map). Area error is `|ln(s1 * s2 / g)|`, where `g` is the global uniform texel scale
//! `sqrt(total UV area / total 3D area)`.

use crate::error::{MuslinError, Result};
use crate::math::{Vec2, Vec3};
use crate::sim::{ResultPieceRegion, SimulationResult};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use std::fmt;
use std::str::FromStr;

/// UV layout method.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum UvMethod {
    /// Cut along seams and boundaries, flatten islands, and pack into one atlas.
    #[default]
    SeamAware,
    /// Legacy shelf-packed per-piece atlas from pattern-space positions.
    Shelf,
}

impl UvMethod {
    /// Parse a UV method name.
    pub fn parse(value: &str) -> Result<Self> {
        value.trim().to_ascii_lowercase().replace('-', "_").parse()
    }
}

impl fmt::Display for UvMethod {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::SeamAware => "seam_aware",
            Self::Shelf => "shelf",
        })
    }
}

impl FromStr for UvMethod {
    type Err = MuslinError;
    fn from_str(value: &str) -> Result<Self> {
        match value.trim().to_ascii_lowercase().replace('-', "_").as_str() {
            "seam_aware" | "seam" | "unwrap" | "new" => Ok(Self::SeamAware),
            "shelf" | "legacy" | "old" => Ok(Self::Shelf),
            other => Err(MuslinError::Export(format!(
                "unknown UV method '{other}' (expected seam_aware or shelf)"
            ))),
        }
    }
}

/// Distortion statistics for one UV layout.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct UvDistortionStats {
    /// Number of non-degenerate triangles measured.
    pub triangle_count: usize,
    /// Mean stretch error `|ln(s1 / s2)|` over triangles.
    pub stretch_error_mean: f64,
    /// Maximum stretch error over triangles.
    pub stretch_error_max: f64,
    /// Mean area error `|ln(s1 * s2 / g)|` over triangles.
    pub area_error_mean: f64,
    /// Maximum area error over triangles.
    pub area_error_max: f64,
    /// Global texel scale `sqrt(UV area / 3D area)` in UV units per metre.
    pub texel_scale: f64,
}

/// How one island was flattened.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct UvIslandInfo {
    /// Piece index owning the island.
    pub piece: usize,
    /// Number of triangles in the island.
    pub triangle_count: usize,
    /// Number of vertices in the island.
    pub vertex_count: usize,
    /// Flattening method used (`lscm`, `pattern`, or `planar`).
    pub flatten: String,
    /// True when the pattern-space projection was used as the fallback.
    pub fallback: bool,
    /// Island stretch error mean.
    pub stretch_error_mean: f64,
    /// Island area error mean.
    pub area_error_mean: f64,
    /// Packed rectangle size in UV units.
    pub atlas_width: f64,
    /// Packed rectangle size in UV units.
    pub atlas_height: f64,
    /// True when the island was rotated 90 degrees for packing.
    pub rotated: bool,
}

/// Complete UV layout for a simulation result.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct UvLayout {
    /// Per-vertex UV coordinates in [0, 1].
    pub uvs: Vec<[f64; 2]>,
    /// Method that produced the layout.
    pub method: UvMethod,
    /// Number of UV islands.
    pub island_count: usize,
    /// Number of seam edges cut.
    pub seam_cut_edges: usize,
    /// Number of boundary edges cut.
    pub boundary_cut_edges: usize,
    /// Padding between islands, in UV units.
    pub atlas_padding: f64,
    /// Fraction of the square atlas covered by island rectangles.
    pub atlas_coverage: f64,
    /// Number of islands that used the fallback projection.
    pub fallback_count: usize,
    /// Per-island details.
    pub islands: Vec<UvIslandInfo>,
    /// Distortion statistics over the whole layout.
    pub stats: UvDistortionStats,
    /// Per-triangle UV corner indices into [`UvLayout::uvs`]. `None` means the triangle's
    /// vertex indices are used directly. Manual seam cuts append duplicated UV entries to
    /// `uvs` and set this mapping so both sides of a cut keep their own UVs.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub corner_uvs: Option<Vec<[u32; 3]>>,
}

/// UV coordinates for the three corners of one triangle in a layout.
pub fn triangle_uvs(
    layout: &UvLayout,
    triangle_index: usize,
    triangle: &[u32; 3],
) -> [[f64; 2]; 3] {
    match &layout.corner_uvs {
        Some(corners) => {
            let mapped = corners.get(triangle_index).copied().unwrap_or([0, 0, 0]);
            [
                layout
                    .uvs
                    .get(mapped[0] as usize)
                    .copied()
                    .unwrap_or_default(),
                layout
                    .uvs
                    .get(mapped[1] as usize)
                    .copied()
                    .unwrap_or_default(),
                layout
                    .uvs
                    .get(mapped[2] as usize)
                    .copied()
                    .unwrap_or_default(),
            ]
        }
        None => [
            layout
                .uvs
                .get(triangle[0] as usize)
                .copied()
                .unwrap_or_default(),
            layout
                .uvs
                .get(triangle[1] as usize)
                .copied()
                .unwrap_or_default(),
            layout
                .uvs
                .get(triangle[2] as usize)
                .copied()
                .unwrap_or_default(),
        ],
    }
}

/// Measure distortion for a layout, honouring per-triangle UV corner indices.
pub fn measure_layout_distortion(
    result: &SimulationResult,
    layout: &UvLayout,
) -> UvDistortionStats {
    if layout.corner_uvs.is_none() {
        return measure_uv_distortion(&result.positions_m, &result.triangles, &layout.uvs);
    }
    let mut count = 0usize;
    let mut stretch_sum = 0.0f64;
    let mut stretch_max = 0.0f64;
    let mut area_scales: Vec<f64> = Vec::with_capacity(result.triangles.len());
    let mut total_uv_area = 0.0f64;
    let mut total_3d_area = 0.0f64;
    for (triangle_index, triangle) in result.triangles.iter().enumerate() {
        let (a, b, c) = (
            triangle[0] as usize,
            triangle[1] as usize,
            triangle[2] as usize,
        );
        if a >= result.positions_m.len()
            || b >= result.positions_m.len()
            || c >= result.positions_m.len()
        {
            continue;
        }
        let uvs = triangle_uvs(layout, triangle_index, triangle);
        let Some((stretch, area_scale, uv_area)) = triangle_metrics(
            result.positions_m[a],
            result.positions_m[b],
            result.positions_m[c],
            uvs[0],
            uvs[1],
            uvs[2],
        ) else {
            continue;
        };
        count += 1;
        stretch_sum += stretch;
        stretch_max = stretch_max.max(stretch);
        area_scales.push(area_scale);
        total_uv_area += uv_area;
        total_3d_area += 0.5
            * (result.positions_m[b] - result.positions_m[a])
                .cross(result.positions_m[c] - result.positions_m[a])
                .length();
    }
    if count == 0 || total_3d_area <= 1e-18 {
        return UvDistortionStats::default();
    }
    let global_scale = (total_uv_area / total_3d_area).sqrt();
    if global_scale <= 1e-18 {
        return UvDistortionStats {
            triangle_count: count,
            stretch_error_mean: stretch_sum / count as f64,
            stretch_error_max: stretch_max,
            area_error_mean: 50.0,
            area_error_max: 50.0,
            texel_scale: 0.0,
        };
    }
    let mut area_error_sum = 0.0f64;
    let mut area_error_max = 0.0f64;
    let global_area_scale = global_scale * global_scale;
    for scale in &area_scales {
        let ratio = scale / global_area_scale;
        let err = if ratio <= 1e-15 {
            50.0
        } else {
            ratio.ln().abs()
        };
        area_error_sum += err;
        area_error_max = area_error_max.max(err);
    }
    UvDistortionStats {
        triangle_count: count,
        stretch_error_mean: stretch_sum / count as f64,
        stretch_error_max: stretch_max,
        area_error_mean: area_error_sum / count as f64,
        area_error_max,
        texel_scale: global_scale,
    }
}

/// Seam edge set derived from seam lines (unordered vertex pairs).
fn seam_edge_set(result: &SimulationResult) -> BTreeSet<(u32, u32)> {
    let mut seams = BTreeSet::new();
    for line in &result.seam_lines {
        for pair in line.particles.windows(2) {
            if pair[0] == pair[1] {
                continue;
            }
            let a = pair[0] as u32;
            let b = pair[1] as u32;
            seams.insert(if a < b { (a, b) } else { (b, a) });
        }
    }
    seams
}

fn piece_index_for_triangle(pieces: &[ResultPieceRegion], triangle_index: usize) -> usize {
    for (index, piece) in pieces.iter().enumerate() {
        if triangle_index >= piece.triangle_range[0] && triangle_index < piece.triangle_range[1] {
            return index;
        }
    }
    0
}

fn triangle_metrics(
    pa: Vec3,
    pb: Vec3,
    pc: Vec3,
    ua: [f64; 2],
    ub: [f64; 2],
    uc: [f64; 2],
) -> Option<(f64, f64, f64)> {
    let e1 = pb - pa;
    let len1 = e1.length();
    if len1 <= 1e-12 {
        return None;
    }
    let e1u = e1 * (1.0 / len1);
    let ac = pc - pa;
    let cross = e1.cross(ac);
    let area3 = 0.5 * cross.length();
    if area3 <= 1e-14 {
        return None;
    }
    let e2u = cross.normalize_or_zero().cross(e1u);
    let bx = len1;
    let cx = ac.dot(e1u);
    let cy = ac.dot(e2u);
    // Jacobian from local 3D plane coords to UV: inverse of P times U.
    let det_p = bx * cy;
    if det_p.abs() <= 1e-18 {
        return None;
    }
    let dux = ub[0] - ua[0];
    let duy = ub[1] - ua[1];
    let dvx = uc[0] - ua[0];
    let dvy = uc[1] - ua[1];
    // P = [[bx, cx], [0, cy]]; P^-1 = [[1/bx, -cx/(bx*cy)], [0, 1/cy]].
    // J = U * P^-1.
    let j00 = dux / bx;
    let j01 = (dvx - dux * cx / bx) / cy;
    let j10 = duy / bx;
    let j11 = (dvy - duy * cx / bx) / cy;
    let frob2 = j00 * j00 + j01 * j01 + j10 * j10 + j11 * j11;
    let det = j00 * j11 - j01 * j10;
    let disc = (frob2 * frob2 - 4.0 * det * det).max(0.0).sqrt();
    let s1 = ((frob2 + disc) * 0.5).max(0.0).sqrt();
    let s2 = ((frob2 - disc) * 0.5).max(0.0).sqrt();
    if !(s1.is_finite() && s2.is_finite()) {
        return None;
    }
    let stretch = if s1 <= 1e-15 || s2 <= 1e-15 {
        50.0
    } else {
        (s1 / s2).ln().abs()
    };
    let area_scale = s1 * s2;
    let uv_area =
        0.5 * ((ub[0] - ua[0]) * (uc[1] - ua[1]) - (ub[1] - ua[1]) * (uc[0] - ua[0])).abs();
    Some((stretch, area_scale, uv_area))
}

/// Measure stretch and area distortion for a triangle mesh with per-vertex UVs.
pub fn measure_uv_distortion(
    positions: &[Vec3],
    triangles: &[[u32; 3]],
    uvs: &[[f64; 2]],
) -> UvDistortionStats {
    let mut count = 0usize;
    let mut stretch_sum = 0.0f64;
    let mut stretch_max = 0.0f64;
    let mut area_scales: Vec<f64> = Vec::with_capacity(triangles.len());
    let mut total_uv_area = 0.0f64;
    let mut total_3d_area = 0.0f64;
    for triangle in triangles {
        let (a, b, c) = (
            triangle[0] as usize,
            triangle[1] as usize,
            triangle[2] as usize,
        );
        if a >= positions.len() || b >= positions.len() || c >= positions.len() {
            continue;
        }
        if a >= uvs.len() || b >= uvs.len() || c >= uvs.len() {
            continue;
        }
        let Some((stretch, area_scale, uv_area)) = triangle_metrics(
            positions[a],
            positions[b],
            positions[c],
            uvs[a],
            uvs[b],
            uvs[c],
        ) else {
            continue;
        };
        count += 1;
        stretch_sum += stretch;
        stretch_max = stretch_max.max(stretch);
        area_scales.push(area_scale);
        total_uv_area += uv_area;
        total_3d_area += 0.5
            * (positions[b] - positions[a])
                .cross(positions[c] - positions[a])
                .length();
    }
    if count == 0 || total_3d_area <= 1e-18 {
        return UvDistortionStats::default();
    }
    let global_scale = (total_uv_area / total_3d_area).sqrt();
    if global_scale <= 1e-18 {
        return UvDistortionStats {
            triangle_count: count,
            stretch_error_mean: stretch_sum / count as f64,
            stretch_error_max: stretch_max,
            area_error_mean: 50.0,
            area_error_max: 50.0,
            texel_scale: 0.0,
        };
    }
    let mut area_error_sum = 0.0f64;
    let mut area_error_max = 0.0f64;
    let global_area_scale = global_scale * global_scale;
    for scale in &area_scales {
        let ratio = scale / global_area_scale;
        let err = if ratio <= 1e-15 {
            50.0
        } else {
            ratio.ln().abs()
        };
        area_error_sum += err;
        area_error_max = area_error_max.max(err);
    }
    UvDistortionStats {
        triangle_count: count,
        stretch_error_mean: stretch_sum / count as f64,
        stretch_error_max: stretch_max,
        area_error_mean: area_error_sum / count as f64,
        area_error_max,
        texel_scale: global_scale,
    }
}

/// Legacy shelf-packed UV layout from pattern-space positions.
pub fn shelf_uv_layout(result: &SimulationResult) -> Result<UvLayout> {
    result.validate()?;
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
        piece: usize,
    }
    let mut rects = Vec::with_capacity(result.pieces.len());
    let mut total_area = 0.0;
    let mut max_w = 0.0f64;
    for (piece_index, piece) in result.pieces.iter().enumerate() {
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
            piece: piece_index,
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
    let stats = measure_uv_distortion(&result.positions_m, &result.triangles, &uvs);
    let islands = rects
        .iter()
        .map(|rect| {
            let triangle_range = result.pieces[rect.piece].triangle_range;
            let particle_range = result.pieces[rect.piece].particle_range;
            UvIslandInfo {
                piece: rect.piece,
                triangle_count: triangle_range[1].saturating_sub(triangle_range[0]),
                vertex_count: particle_range[1].saturating_sub(particle_range[0]),
                flatten: "pattern_shelf".to_owned(),
                fallback: true,
                stretch_error_mean: 0.0,
                area_error_mean: 0.0,
                atlas_width: rect.w / side,
                atlas_height: rect.h / side,
                rotated: false,
            }
        })
        .collect::<Vec<_>>();
    Ok(UvLayout {
        uvs,
        method: UvMethod::Shelf,
        island_count: rects.len(),
        seam_cut_edges: 0,
        boundary_cut_edges: 0,
        atlas_padding: padding / side,
        atlas_coverage: rects.iter().map(|r| r.w * r.h).sum::<f64>() / (side * side),
        fallback_count: rects.len(),
        islands,
        stats,
        corner_uvs: None,
    })
}

struct RawIsland {
    piece: usize,
    vertices: Vec<u32>,
    triangles: Vec<[usize; 3]>,
    global_triangles: Vec<usize>,
}

fn build_islands_with_seams(
    result: &SimulationResult,
    manual_seams: &BTreeSet<(u32, u32)>,
) -> (Vec<RawIsland>, usize, usize) {
    let mut seams = seam_edge_set(result);
    seams.extend(manual_seams.iter().copied());
    let vertex_count = result.positions_m.len();
    let mut edge_triangles: BTreeMap<(u32, u32), Vec<usize>> = BTreeMap::new();
    let tri_piece: Vec<usize> = (0..result.triangles.len())
        .map(|i| piece_index_for_triangle(&result.pieces, i))
        .collect();
    for (ti, triangle) in result.triangles.iter().enumerate() {
        for k in 0..3 {
            let a = triangle[k];
            let b = triangle[(k + 1) % 3];
            if a == b || a as usize >= vertex_count || b as usize >= vertex_count {
                continue;
            }
            let key = if a < b { (a, b) } else { (b, a) };
            edge_triangles.entry(key).or_default().push(ti);
        }
    }
    let mut seam_cut_edges = 0usize;
    let mut boundary_cut_edges = 0usize;
    let mut adjacency: Vec<Vec<usize>> = vec![Vec::new(); result.triangles.len()];
    for ((a, b), incident) in &edge_triangles {
        let is_seam = seams.contains(&(*a, *b));
        let is_boundary = incident.len() != 2;
        let cross_piece = incident.len() == 2 && tri_piece[incident[0]] != tri_piece[incident[1]];
        if is_seam {
            seam_cut_edges += 1;
        }
        if is_boundary {
            boundary_cut_edges += 1;
        }
        if is_seam || is_boundary || cross_piece {
            continue;
        }
        let (t0, t1) = (incident[0], incident[1]);
        adjacency[t0].push(t1);
        adjacency[t1].push(t0);
    }
    let mut visited = vec![false; result.triangles.len()];
    let mut islands = Vec::new();
    for start in 0..result.triangles.len() {
        if visited[start] {
            continue;
        }
        let mut stack = vec![start];
        visited[start] = true;
        let mut tri_indices = Vec::new();
        while let Some(t) = stack.pop() {
            tri_indices.push(t);
            for &next in &adjacency[t] {
                if !visited[next] {
                    visited[next] = true;
                    stack.push(next);
                }
            }
        }
        tri_indices.sort_unstable();
        let mut vertex_set: BTreeSet<u32> = BTreeSet::new();
        let mut piece_counts: BTreeMap<usize, usize> = BTreeMap::new();
        for &t in &tri_indices {
            *piece_counts.entry(tri_piece[t]).or_default() += 1;
            for &v in &result.triangles[t] {
                vertex_set.insert(v);
            }
        }
        let piece = piece_counts
            .into_iter()
            .max_by(|a, b| a.1.cmp(&b.1).then_with(|| b.0.cmp(&a.0)))
            .map(|(p, _)| p)
            .unwrap_or(0);
        let vertices: Vec<u32> = vertex_set.into_iter().collect();
        let mut local: BTreeMap<u32, usize> = BTreeMap::new();
        for (i, &v) in vertices.iter().enumerate() {
            local.insert(v, i);
        }
        let triangles = tri_indices
            .iter()
            .map(|&t| {
                let tri = result.triangles[t];
                [local[&tri[0]], local[&tri[1]], local[&tri[2]]]
            })
            .collect();
        islands.push(RawIsland {
            piece,
            vertices,
            triangles,
            global_triangles: tri_indices,
        });
    }
    (islands, seam_cut_edges, boundary_cut_edges)
}

/// Align the island's pattern-space coordinates (mm) to metres so `a` maps to (0, 0) and `b` to
/// (distance(a, b), 0). This is a similarity transform and does not change distortion.
fn aligned_pattern_uvs(
    global_vertices: &[u32],
    pattern_positions_mm: &[Vec2],
    a_global: u32,
    b_global: u32,
    distance_m: f64,
) -> Option<Vec<[f64; 2]>> {
    if pattern_positions_mm.len() < global_vertices.len() {
        return None;
    }
    let pa = pattern_positions_mm[a_global as usize];
    let pb = pattern_positions_mm[b_global as usize];
    let dx = (pb.x - pa.x) * 0.001;
    let dy = (pb.y - pa.y) * 0.001;
    let source_len = (dx * dx + dy * dy).sqrt();
    if !source_len.is_finite() || source_len <= 1e-12 {
        return None;
    }
    let angle = -dy.atan2(dx);
    let (sin_a, cos_a) = angle.sin_cos();
    let scale = distance_m / source_len;
    let mut out = Vec::with_capacity(global_vertices.len());
    for &g in global_vertices {
        if g as usize >= pattern_positions_mm.len() {
            return None;
        }
        let p = pattern_positions_mm[g as usize];
        let x = (p.x - pa.x) * 0.001;
        let y = (p.y - pa.y) * 0.001;
        let rx = (x * cos_a - y * sin_a) * scale;
        let ry = (x * sin_a + y * cos_a) * scale;
        out.push([rx, ry]);
    }
    Some(out)
}

fn local_distortion(positions: &[Vec3], triangles: &[[usize; 3]], uvs: &[[f64; 2]]) -> (f64, f64) {
    let mut count = 0usize;
    let mut stretch_sum = 0.0;
    let mut scales = Vec::new();
    let mut total_uv = 0.0;
    let mut total_3d = 0.0;
    for tri in triangles {
        let (ia, ib, ic) = (tri[0], tri[1], tri[2]);
        let Some((stretch, scale, uv_area)) = triangle_metrics(
            positions[ia],
            positions[ib],
            positions[ic],
            uvs[ia],
            uvs[ib],
            uvs[ic],
        ) else {
            continue;
        };
        count += 1;
        stretch_sum += stretch;
        scales.push(scale);
        total_uv += uv_area;
        total_3d += 0.5
            * (positions[ib] - positions[ia])
                .cross(positions[ic] - positions[ia])
                .length();
    }
    if count == 0 || total_3d <= 1e-18 {
        return (50.0, 50.0);
    }
    let global_scale = (total_uv / total_3d).sqrt();
    let global_area = global_scale * global_scale;
    let area_err = if global_area <= 1e-18 {
        50.0
    } else {
        scales
            .iter()
            .map(|s| {
                let r = s / global_area;
                if r <= 1e-15 {
                    50.0
                } else {
                    r.ln().abs()
                }
            })
            .sum::<f64>()
            / count as f64
    };
    (stretch_sum / count as f64, area_err)
}

/// LSCM-style least-squares conformal flattening with two pinned vertices.
struct LscmRow {
    coeffs: Vec<(usize, f64)>,
    rhs: f64,
}

fn lscm_flatten(
    positions: &[Vec3],
    triangles: &[[usize; 3]],
    a_local: usize,
    b_local: usize,
    distance: f64,
    initial: Option<&[[f64; 2]]>,
) -> Option<Vec<[f64; 2]>> {
    let n = positions.len();
    if n < 3 || triangles.is_empty() || a_local == b_local {
        return None;
    }
    // Variable layout: free local vertex i -> unknown u index map_u[i], v index map_v[i].
    let mut free_index = vec![usize::MAX; n];
    let mut free_count = 0usize;
    for (i, slot) in free_index.iter_mut().enumerate().take(n) {
        if i != a_local && i != b_local {
            *slot = free_count;
            free_count += 1;
        }
    }
    if free_count == 0 {
        return None;
    }
    let pinned = |v: usize| -> Option<[f64; 2]> {
        if v == a_local {
            Some([0.0, 0.0])
        } else if v == b_local {
            Some([distance, 0.0])
        } else {
            None
        }
    };
    let unknowns = free_count * 2;
    let mut rows: Vec<LscmRow> = Vec::with_capacity(triangles.len() * 2);
    for tri in triangles {
        let (ia, ib, ic) = (tri[0], tri[1], tri[2]);
        let pa = positions[ia];
        let pb = positions[ib];
        let pc = positions[ic];
        let e1 = pb - pa;
        let len1 = e1.length();
        if len1 <= 1e-12 {
            continue;
        }
        let e1u = e1 * (1.0 / len1);
        let ac = pc - pa;
        let cross = e1.cross(ac);
        let area = 0.5 * cross.length();
        if area <= 1e-14 {
            continue;
        }
        let e2u = cross.normalize_or_zero().cross(e1u);
        let x = [0.0, len1, ac.dot(e1u)];
        let y = [0.0, 0.0, ac.dot(e2u)];
        let area2 = (x[1] - x[0]) * (y[2] - y[0]) - (x[2] - x[0]) * (y[1] - y[0]);
        if area2.abs() <= 1e-18 {
            continue;
        }
        let weight = area.sqrt();
        let mut gx = [0.0f64; 3];
        let mut gy = [0.0f64; 3];
        let idx = [ia, ib, ic];
        for k in 0..3 {
            let j = (k + 1) % 3;
            let l = (k + 2) % 3;
            gx[k] = (y[j] - y[l]) / area2 * weight;
            gy[k] = (x[l] - x[j]) / area2 * weight;
        }
        for equation in 0..2 {
            let mut coeffs = Vec::with_capacity(6);
            let mut rhs = 0.0;
            for k in 0..3 {
                let v = idx[k];
                let (cu, cv) = if equation == 0 {
                    (gx[k], -gy[k])
                } else {
                    (gy[k], gx[k])
                };
                if let Some(pin) = pinned(v) {
                    rhs -= cu * pin[0] + cv * pin[1];
                } else {
                    let base = free_index[v] * 2;
                    coeffs.push((base, cu));
                    coeffs.push((base + 1, cv));
                }
            }
            rows.push(LscmRow { coeffs, rhs });
        }
    }
    if rows.is_empty() {
        return None;
    }
    // Normal equations A^T A x = A^T b, solved with Jacobi-preconditioned CG.
    let mut diag = vec![0.0f64; unknowns];
    let mut atb = vec![0.0f64; unknowns];
    for row in &rows {
        for &(j, c) in &row.coeffs {
            diag[j] += c * c;
            atb[j] += c * row.rhs;
        }
    }
    for d in &mut diag {
        if *d <= 1e-30 {
            *d = 1.0;
        }
    }
    let mut x = vec![0.0f64; unknowns];
    if let Some(init) = initial {
        for i in 0..n {
            if free_index[i] != usize::MAX && i < init.len() {
                x[free_index[i] * 2] = init[i][0];
                x[free_index[i] * 2 + 1] = init[i][1];
            }
        }
    }
    let apply_ata = |input: &[f64], out: &mut [f64]| {
        out.fill(0.0);
        let mut residual = vec![0.0f64; rows.len()];
        for (r, row) in rows.iter().enumerate() {
            let mut val = -row.rhs;
            for &(j, c) in &row.coeffs {
                val += c * input[j];
            }
            residual[r] = val;
        }
        for (r, row) in rows.iter().enumerate() {
            let res = residual[r];
            if res == 0.0 {
                continue;
            }
            for &(j, c) in &row.coeffs {
                out[j] += c * res;
            }
        }
    };
    let mut ax = vec![0.0f64; unknowns];
    apply_ata(&x, &mut ax);
    let mut r: Vec<f64> = atb.iter().zip(&ax).map(|(b, a)| b - a).collect();
    let mut z: Vec<f64> = r.iter().zip(&diag).map(|(rv, d)| rv / d).collect();
    let mut p = z.clone();
    let mut rz: f64 = r.iter().zip(&z).map(|(a, b)| a * b).sum();
    let b_norm = atb.iter().map(|v| v * v).sum::<f64>().sqrt().max(1e-15);
    let tol = 1e-10 * b_norm;
    let mut ap = vec![0.0f64; unknowns];
    for _ in 0..600 {
        apply_ata(&p, &mut ap);
        let pap: f64 = p.iter().zip(&ap).map(|(a, b)| a * b).sum();
        if pap <= 1e-30 {
            break;
        }
        let alpha = rz / pap;
        for i in 0..unknowns {
            x[i] += alpha * p[i];
            r[i] -= alpha * ap[i];
        }
        let r_norm = r.iter().map(|v| v * v).sum::<f64>().sqrt();
        if r_norm <= tol {
            break;
        }
        for i in 0..unknowns {
            z[i] = r[i] / diag[i];
        }
        let rz_new: f64 = r.iter().zip(&z).map(|(a, b)| a * b).sum();
        if rz.abs() <= 1e-30 {
            break;
        }
        let beta = rz_new / rz;
        for i in 0..unknowns {
            p[i] = z[i] + beta * p[i];
        }
        rz = rz_new;
    }
    if x.iter().any(|v| !v.is_finite()) {
        return None;
    }
    let mut uvs = vec![[0.0f64; 2]; n];
    for i in 0..n {
        if i == a_local {
            uvs[i] = [0.0, 0.0];
        } else if i == b_local {
            uvs[i] = [distance, 0.0];
        } else {
            let base = free_index[i] * 2;
            uvs[i] = [x[base], x[base + 1]];
        }
    }
    if uvs
        .iter()
        .any(|uv| !uv[0].is_finite() || !uv[1].is_finite())
    {
        return None;
    }
    Some(uvs)
}

struct FlattenedIsland {
    piece: usize,
    global_vertices: Vec<u32>,
    uvs: Vec<[f64; 2]>,
    flatten: &'static str,
    fallback: bool,
    stretch_error_mean: f64,
    area_error_mean: f64,
}

fn has_flipped_triangle(uvs: &[[f64; 2]], triangles: &[[usize; 3]]) -> bool {
    let mut total = 0.0f64;
    let mut areas = Vec::with_capacity(triangles.len());
    for tri in triangles {
        let (a, b, c) = (tri[0], tri[1], tri[2]);
        let area = (uvs[b][0] - uvs[a][0]) * (uvs[c][1] - uvs[a][1])
            - (uvs[b][1] - uvs[a][1]) * (uvs[c][0] - uvs[a][0]);
        total += area.abs();
        areas.push(area);
    }
    let tolerance = total.max(1e-18) * 1e-6;
    areas.iter().any(|&area| area < -tolerance)
}

/// Pull isolated UV spike vertices (far outside their 1-ring) back to their neighbour average.
/// A tiny number of poorly conditioned LSCM vertices can otherwise stretch a few triangles
/// across the whole atlas. Normal layouts are untouched because the threshold is six times the
/// island's median UV edge length.
fn clamp_uv_spikes(uvs: &mut [[f64; 2]], triangles: &[[usize; 3]]) {
    let n = uvs.len();
    if n < 4 || triangles.is_empty() {
        return;
    }
    let mut adjacency: Vec<Vec<usize>> = vec![Vec::new(); n];
    let mut lengths: Vec<f64> = Vec::new();
    for tri in triangles {
        for k in 0..3 {
            let a = tri[k];
            let b = tri[(k + 1) % 3];
            if a >= n || b >= n || a == b {
                continue;
            }
            if !adjacency[a].contains(&b) {
                adjacency[a].push(b);
            }
            if !adjacency[b].contains(&a) {
                adjacency[b].push(a);
            }
            let dx = uvs[b][0] - uvs[a][0];
            let dy = uvs[b][1] - uvs[a][1];
            lengths.push((dx * dx + dy * dy).sqrt());
        }
    }
    if lengths.is_empty() {
        return;
    }
    lengths.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
    let median = lengths[lengths.len() / 2].max(1e-9);
    let threshold = median * 6.0;
    for _ in 0..8 {
        let mut moved = 0usize;
        for vertex in 0..n {
            let neighbors = &adjacency[vertex];
            if neighbors.len() < 2 {
                continue;
            }
            let count = neighbors.len() as f64;
            let mean_x = neighbors.iter().map(|&j| uvs[j][0]).sum::<f64>() / count;
            let mean_y = neighbors.iter().map(|&j| uvs[j][1]).sum::<f64>() / count;
            let dx = uvs[vertex][0] - mean_x;
            let dy = uvs[vertex][1] - mean_y;
            if (dx * dx + dy * dy).sqrt() > threshold {
                uvs[vertex] = [mean_x, mean_y];
                moved += 1;
            }
        }
        if moved == 0 {
            break;
        }
    }
}

fn flatten_island(result: &SimulationResult, island: &RawIsland) -> Option<FlattenedIsland> {
    let n = island.vertices.len();
    if n < 3 || island.triangles.is_empty() {
        return None;
    }
    let positions: Vec<Vec3> = island
        .vertices
        .iter()
        .map(|&v| result.positions_m[v as usize])
        .collect();
    // Pick the farthest pair of vertices as LSCM pins (prefer boundary vertices when available).
    let mut edge_count: BTreeMap<(usize, usize), usize> = BTreeMap::new();
    for tri in &island.triangles {
        for k in 0..3 {
            let a = tri[k];
            let b = tri[(k + 1) % 3];
            let key = if a < b { (a, b) } else { (b, a) };
            *edge_count.entry(key).or_default() += 1;
        }
    }
    let mut boundary_local = vec![false; n];
    for ((a, b), count) in &edge_count {
        if *count == 1 {
            boundary_local[*a] = true;
            boundary_local[*b] = true;
        }
    }
    let candidates: Vec<usize> = if boundary_local.iter().any(|&b| b) {
        (0..n).filter(|&i| boundary_local[i]).collect()
    } else {
        (0..n).collect()
    };
    let mut best_a = candidates[0];
    let mut best_b = candidates.get(1).copied().unwrap_or(candidates[0]);
    let mut best_dist2 = -1.0f64;
    for (ci, &a) in candidates.iter().enumerate() {
        for &b in &candidates[ci + 1..] {
            let d2 = (positions[a] - positions[b]).length_sq();
            if d2 > best_dist2 {
                best_dist2 = d2;
                best_a = a;
                best_b = b;
            }
        }
    }
    let distance = best_dist2.max(0.0).sqrt().max(1e-6);
    let a_global = island.vertices[best_a];
    let b_global = island.vertices[best_b];

    let pattern_uvs = if result.pattern_positions_mm.len() == result.positions_m.len() {
        aligned_pattern_uvs(
            &island.vertices,
            &result.pattern_positions_mm,
            a_global,
            b_global,
            distance,
        )
    } else {
        None
    };
    let pattern_metrics = pattern_uvs
        .as_ref()
        .map(|uvs| local_distortion(&positions, &island.triangles, uvs));

    // Start the conformal solve from the aligned pattern layout when available.
    let mut lscm = lscm_flatten(
        &positions,
        &island.triangles,
        best_a,
        best_b,
        distance,
        pattern_uvs.as_deref(),
    );
    if let Some(uvs) = &mut lscm {
        // Enforce consistent UV orientation with the local 3D triangle winding.
        let mut signed = 0.0;
        for tri in &island.triangles {
            let (a, b, c) = (tri[0], tri[1], tri[2]);
            signed += (uvs[b][0] - uvs[a][0]) * (uvs[c][1] - uvs[a][1])
                - (uvs[b][1] - uvs[a][1]) * (uvs[c][0] - uvs[a][0]);
        }
        if signed < 0.0 {
            for uv in uvs.iter_mut() {
                uv[1] = -uv[1];
            }
        }
    }
    // A folded LSCM solution (any flipped triangle) is rejected in favour of the pattern
    // projection so the atlas stays readable and the texture bake has no overlapping triangles.
    let lscm = lscm.filter(|uvs| !has_flipped_triangle(uvs, &island.triangles));
    let lscm_metrics = lscm
        .as_ref()
        .map(|uvs| local_distortion(&positions, &island.triangles, uvs));

    let (mut chosen_uvs, flatten, fallback, metrics) =
        match (lscm, lscm_metrics, pattern_uvs, pattern_metrics) {
            (Some(uvs), Some(m), Some(pat), Some(pm)) => {
                // Keep LSCM only when it improves (or matches) both stretch and area error.
                if !(m.0.is_finite() && m.1.is_finite()) || m.0 > pm.0 + 1e-9 || m.1 > pm.1 + 1e-9 {
                    (pat, "pattern", true, pm)
                } else {
                    (uvs, "lscm", false, m)
                }
            }
            (Some(uvs), Some(m), None, _) => (uvs, "lscm", false, m),
            (_, _, Some(pat), Some(pm)) => (pat, "pattern", true, pm),
            _ => return None,
        };
    // Give every island the same texel density: scale it so UV area equals 3D area on average.
    let mut island_uv_area = 0.0f64;
    let mut island_3d_area = 0.0f64;
    for tri in &island.triangles {
        let (a, b, c) = (tri[0], tri[1], tri[2]);
        island_3d_area += 0.5
            * (positions[b] - positions[a])
                .cross(positions[c] - positions[a])
                .length();
        island_uv_area += 0.5
            * ((chosen_uvs[b][0] - chosen_uvs[a][0]) * (chosen_uvs[c][1] - chosen_uvs[a][1])
                - (chosen_uvs[b][1] - chosen_uvs[a][1]) * (chosen_uvs[c][0] - chosen_uvs[a][0]))
                .abs();
    }
    if island_uv_area > 1e-18 && island_3d_area > 1e-18 {
        let factor = (island_3d_area / island_uv_area).sqrt();
        for uv in &mut chosen_uvs {
            uv[0] *= factor;
            uv[1] *= factor;
        }
    }
    clamp_uv_spikes(&mut chosen_uvs, &island.triangles);
    Some(FlattenedIsland {
        piece: island.piece,
        global_vertices: island.vertices.clone(),
        uvs: chosen_uvs,
        flatten,
        fallback,
        stretch_error_mean: metrics.0,
        area_error_mean: metrics.1,
    })
}

struct PackedRect {
    index: usize,
    x: f64,
    y: f64,
    w: f64,
    h: f64,
    rotated: bool,
}

/// Deterministic shelf packer with 90-degree rotation. Returns (side, rects).
fn pack_rects(rects: &[(f64, f64)], padding: f64) -> (f64, Vec<PackedRect>) {
    let mut order: Vec<(usize, f64, f64, bool)> = rects
        .iter()
        .enumerate()
        .map(|(i, &(w, h))| {
            let rotate = h > w;
            let (rw, rh) = if rotate { (h, w) } else { (w, h) };
            (i, rw, rh, rotate)
        })
        .collect();
    order.sort_by(|a, b| {
        b.2.total_cmp(&a.2)
            .then_with(|| b.1.total_cmp(&a.1))
            .then_with(|| a.0.cmp(&b.0))
    });
    let total_area: f64 = order
        .iter()
        .map(|(_, w, h, _)| (w + padding) * (h + padding))
        .sum();
    let max_dim = order
        .iter()
        .map(|(_, w, h, _)| w.max(*h))
        .fold(0.0f64, f64::max);
    let mut side = (total_area.sqrt() * 1.08)
        .max(max_dim + 2.0 * padding)
        .max(1e-6);
    let mut placed = Vec::new();
    for _attempt in 0..80 {
        placed.clear();
        let mut cursor_x = padding;
        let mut cursor_y = padding;
        let mut row_height = 0.0f64;
        let mut fits = true;
        for &(index, w, h, rotated) in &order {
            if w + 2.0 * padding > side {
                fits = false;
                break;
            }
            if cursor_x + w + padding > side && cursor_x > padding {
                cursor_x = padding;
                cursor_y += row_height + padding;
                row_height = 0.0;
            }
            placed.push(PackedRect {
                index,
                x: cursor_x,
                y: cursor_y,
                w,
                h,
                rotated,
            });
            cursor_x += w + padding;
            row_height = row_height.max(h);
        }
        let used_height = cursor_y + row_height + padding;
        if fits && used_height <= side + 1e-12 {
            // Center the packed content vertically in the square atlas.
            let offset = ((side - used_height) * 0.5).max(0.0);
            for rect in &mut placed {
                rect.y += offset;
            }
            return (side, placed);
        }
        side *= 1.1;
    }
    // Final guaranteed placement in a very large atlas.
    let mut cursor_x = padding;
    let mut cursor_y = padding;
    let mut row_height = 0.0f64;
    placed.clear();
    for &(index, w, h, rotated) in &order {
        if cursor_x + w + padding > side && cursor_x > padding {
            cursor_x = padding;
            cursor_y += row_height + padding;
            row_height = 0.0;
        }
        placed.push(PackedRect {
            index,
            x: cursor_x,
            y: cursor_y,
            w,
            h,
            rotated,
        });
        cursor_x += w + padding;
        row_height = row_height.max(h);
    }
    let used = cursor_y + row_height + padding;
    if used > side {
        side = used;
    }
    (side, placed)
}

/// Seam-aware UV unwrap: cut along seams and boundaries, flatten each island, and pack one atlas.
pub fn seam_aware_uv_layout(result: &SimulationResult) -> Result<UvLayout> {
    seam_aware_uv_layout_with_seams(result, &BTreeSet::new())
}

/// Seam-aware UV unwrap with extra per-edge manual seams cut before flattening.
pub fn seam_aware_uv_layout_with_seams(
    result: &SimulationResult,
    manual_seams: &BTreeSet<(u32, u32)>,
) -> Result<UvLayout> {
    result.validate()?;
    let vertex_count = result.positions_m.len();
    let (raw_islands, seam_cut_edges, boundary_cut_edges) =
        build_islands_with_seams(result, manual_seams);
    let mut flattened = Vec::new();
    for island in &raw_islands {
        match flatten_island(result, island) {
            Some(flat) => flattened.push(flat),
            None => {
                // Guaranteed fallback: constant planar projection of the island vertices.
                let mut uvs = Vec::with_capacity(island.vertices.len());
                for &v in &island.vertices {
                    let p = result.positions_m[v as usize];
                    uvs.push([p.x, p.y]);
                }
                flattened.push(FlattenedIsland {
                    piece: island.piece,
                    global_vertices: island.vertices.clone(),
                    uvs,
                    flatten: "planar",
                    fallback: true,
                    stretch_error_mean: 50.0,
                    area_error_mean: 50.0,
                });
            }
        }
    }
    // Normalise each island's local coordinates to start at (0, 0).
    let mut local_norm: Vec<(f64, f64, f64, f64)> = Vec::with_capacity(flattened.len());
    for island in &mut flattened {
        let mut min_x = f64::INFINITY;
        let mut max_x = f64::NEG_INFINITY;
        let mut min_y = f64::INFINITY;
        let mut max_y = f64::NEG_INFINITY;
        for uv in &island.uvs {
            min_x = min_x.min(uv[0]);
            max_x = max_x.max(uv[0]);
            min_y = min_y.min(uv[1]);
            max_y = max_y.max(uv[1]);
        }
        let w = (max_x - min_x).max(1e-6);
        let h = (max_y - min_y).max(1e-6);
        for uv in &mut island.uvs {
            uv[0] -= min_x;
            uv[1] = max_y - uv[1]; // flip to atlas top-left origin
        }
        local_norm.push((w, h, min_x, max_y));
    }
    let total_area: f64 = local_norm.iter().map(|(w, h, _, _)| w * h).sum();
    let padding_m = (total_area.sqrt() * 0.03).max(1e-5);
    let sizes: Vec<(f64, f64)> = local_norm.iter().map(|(w, h, _, _)| (*w, *h)).collect();
    let (side, placed) = pack_rects(&sizes, padding_m);
    let mut uvs = vec![[0.0f64; 2]; vertex_count];
    let split_vertices = !manual_seams.is_empty();
    let mut corner_uvs: Option<Vec<[u32; 3]>> = if split_vertices {
        Some(vec![[0; 3]; result.triangles.len()])
    } else {
        None
    };
    let mut extra_uvs: Vec<[f64; 2]> = Vec::new();
    let mut uvs_filled = vec![false; vertex_count];
    let mut islands_info = Vec::with_capacity(flattened.len());
    let mut fallback_count = 0usize;
    let mut rect_by_index: Vec<Option<&PackedRect>> = vec![None; flattened.len()];
    for rect in &placed {
        rect_by_index[rect.index] = Some(rect);
    }
    for (index, island) in flattened.iter().enumerate() {
        let Some(rect) = rect_by_index[index] else {
            continue;
        };
        if island.fallback {
            fallback_count += 1;
        }
        let (w, _, _, _) = local_norm[index];
        let packed_uv = |local: usize| -> [f64; 2] {
            let uv = island.uvs[local];
            let (lx, ly) = if rect.rotated {
                // Rotate 90 degrees inside the island bounding box.
                (uv[1], w - uv[0])
            } else {
                (uv[0], uv[1])
            };
            [
                ((rect.x + lx) / side).clamp(0.0, 1.0),
                ((rect.y + ly) / side).clamp(0.0, 1.0),
            ]
        };
        if split_vertices {
            let base_slot = (vertex_count + extra_uvs.len()) as u32;
            let mut slots = Vec::with_capacity(island.global_vertices.len());
            for (local, &g) in island.global_vertices.iter().enumerate() {
                let uv = packed_uv(local);
                extra_uvs.push(uv);
                slots.push(base_slot + local as u32);
                let g = g as usize;
                if g < vertex_count && !uvs_filled[g] {
                    uvs[g] = uv;
                    uvs_filled[g] = true;
                }
            }
            if let Some(corners) = corner_uvs.as_mut() {
                for (local_tri_index, tri) in raw_islands[index].triangles.iter().enumerate() {
                    let global_tri = raw_islands[index].global_triangles[local_tri_index];
                    if let Some(slot) = corners.get_mut(global_tri) {
                        *slot = [slots[tri[0]], slots[tri[1]], slots[tri[2]]];
                    }
                }
            }
        } else {
            for (local, &g) in island.global_vertices.iter().enumerate() {
                if g as usize >= vertex_count {
                    continue;
                }
                uvs[g as usize] = packed_uv(local);
            }
        }
        islands_info.push(UvIslandInfo {
            piece: island.piece,
            triangle_count: raw_islands[index].triangles.len(),
            vertex_count: island.global_vertices.len(),
            flatten: island.flatten.to_owned(),
            fallback: island.fallback,
            stretch_error_mean: island.stretch_error_mean,
            area_error_mean: island.area_error_mean,
            atlas_width: rect.w / side,
            atlas_height: rect.h / side,
            rotated: rect.rotated,
        });
    }
    if split_vertices {
        uvs.extend_from_slice(&extra_uvs);
    }
    let coverage = flattened
        .iter()
        .zip(&local_norm)
        .map(|(_, (w, h, _, _))| w * h)
        .sum::<f64>()
        / (side * side);
    let mut layout = UvLayout {
        uvs,
        method: UvMethod::SeamAware,
        island_count: flattened.len(),
        seam_cut_edges,
        boundary_cut_edges,
        atlas_padding: padding_m / side,
        atlas_coverage: coverage,
        fallback_count,
        islands: islands_info,
        stats: UvDistortionStats::default(),
        corner_uvs,
    };
    layout.stats = measure_layout_distortion(result, &layout);
    Ok(layout)
}

/// Result of checking a UV layout for overlapping islands.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct UvOverlapReport {
    /// True when no two islands overlap in UV space.
    pub overlap_free: bool,
    /// Number of overlapping island pairs.
    pub overlapping_pairs: usize,
    /// Number of distinct islands that take part in at least one overlap.
    pub overlapping_islands: usize,
    /// Number of islands checked.
    pub checked_islands: usize,
}

fn uv_triangle_overlap(a: [Vec2; 3], b: [Vec2; 3]) -> bool {
    let edges = [
        (a[0], a[1]),
        (a[1], a[2]),
        (a[2], a[0]),
        (b[0], b[1]),
        (b[1], b[2]),
        (b[2], b[0]),
    ];
    for (p, q) in edges {
        let ex = q.x - p.x;
        let ey = q.y - p.y;
        if ex * ex + ey * ey <= 1e-24 {
            continue;
        }
        let nx = -ey;
        let ny = ex;
        let project = |tri: [Vec2; 3]| {
            let mut lo = f64::INFINITY;
            let mut hi = f64::NEG_INFINITY;
            for v in tri {
                let d = v.x * nx + v.y * ny;
                lo = lo.min(d);
                hi = hi.max(d);
            }
            (lo, hi)
        };
        let (a_lo, a_hi) = project(a);
        let (b_lo, b_hi) = project(b);
        // Strictly separated or touching only along an edge/vertex is not an overlap.
        if a_hi <= b_lo + 1e-9 || b_hi <= a_lo + 1e-9 {
            return false;
        }
    }
    true
}

/// Detect real 2D island overlap in a UV layout: islands are connected triangle components
/// after seam/boundary cuts, and each island pair is tested triangle-by-triangle with a
/// separating-axis test. Touching at an edge or vertex is not counted as overlap.
pub fn uv_overlap_report(result: &SimulationResult, layout: &UvLayout) -> Result<UvOverlapReport> {
    uv_overlap_report_with_seams(result, layout, &BTreeSet::new())
}

/// Detect island overlap using extra manual seam cuts for the island decomposition.
pub fn uv_overlap_report_with_seams(
    result: &SimulationResult,
    layout: &UvLayout,
    manual_seams: &BTreeSet<(u32, u32)>,
) -> Result<UvOverlapReport> {
    result.validate()?;
    if layout.corner_uvs.is_none() && layout.uvs.len() != result.positions_m.len() {
        return Err(MuslinError::Export(
            "cannot check UV overlap: layout UV count does not match vertex count".to_owned(),
        ));
    }
    let (islands, _, _) = build_islands_with_seams(result, manual_seams);
    struct IslandData {
        bbox: (f64, f64, f64, f64),
        triangles: Vec<[Vec2; 3]>,
    }
    let mut data = Vec::with_capacity(islands.len());
    for island in &islands {
        let mut min_x = f64::INFINITY;
        let mut max_x = f64::NEG_INFINITY;
        let mut min_y = f64::INFINITY;
        let mut max_y = f64::NEG_INFINITY;
        let mut triangles = Vec::with_capacity(island.triangles.len());
        for (local_tri_index, tri) in island.triangles.iter().enumerate() {
            let global_tri = island.global_triangles[local_tri_index];
            let global_triangle = result.triangles[global_tri];
            let corner_uvs = triangle_uvs(layout, global_tri, &global_triangle);
            let mut points = [Vec2::zero(); 3];
            let mut valid = true;
            let _ = tri;
            for (k, uv) in corner_uvs.iter().enumerate() {
                if !uv[0].is_finite() || !uv[1].is_finite() {
                    valid = false;
                    break;
                }
                min_x = min_x.min(uv[0]);
                max_x = max_x.max(uv[0]);
                min_y = min_y.min(uv[1]);
                max_y = max_y.max(uv[1]);
                points[k] = Vec2::new(uv[0], uv[1]);
            }
            if valid {
                let area2 = (points[1].x - points[0].x) * (points[2].y - points[0].y)
                    - (points[1].y - points[0].y) * (points[2].x - points[0].x);
                if area2.abs() > 1e-16 {
                    triangles.push(points);
                }
            }
        }
        if triangles.is_empty() {
            continue;
        }
        data.push(IslandData {
            bbox: (min_x, min_y, max_x, max_y),
            triangles,
        });
    }
    let mut overlapping_pairs = 0usize;
    let mut involved = vec![false; data.len()];
    for i in 0..data.len() {
        for j in (i + 1)..data.len() {
            let a = &data[i];
            let b = &data[j];
            if a.bbox.2 <= b.bbox.0 + 1e-9
                || b.bbox.2 <= a.bbox.0 + 1e-9
                || a.bbox.3 <= b.bbox.1 + 1e-9
                || b.bbox.3 <= a.bbox.1 + 1e-9
            {
                continue;
            }
            let mut overlaps = false;
            'pair: for ta in &a.triangles {
                for tb in &b.triangles {
                    if uv_triangle_overlap(*ta, *tb) {
                        overlaps = true;
                        break 'pair;
                    }
                }
            }
            if overlaps {
                overlapping_pairs += 1;
                involved[i] = true;
                involved[j] = true;
            }
        }
    }
    let overlapping_islands = involved.iter().filter(|&&v| v).count();
    Ok(UvOverlapReport {
        overlap_free: overlapping_pairs == 0,
        overlapping_pairs,
        overlapping_islands,
        checked_islands: data.len(),
    })
}

/// Globe vertex lists of the UV islands produced by the seam-aware unwrap, in layout order.
pub fn uv_island_vertex_sets(
    result: &SimulationResult,
    manual_seams: &BTreeSet<(u32, u32)>,
) -> Vec<Vec<u32>> {
    let (islands, _, _) = build_islands_with_seams(result, manual_seams);
    islands.into_iter().map(|island| island.vertices).collect()
}

/// UV slot indices owned by each island of a layout, in island order. When the layout uses
/// split seam vertices, the slots are the per-triangle corner indices; otherwise they are the
/// island vertex indices.
pub fn uv_island_uv_slots(
    result: &SimulationResult,
    layout: &UvLayout,
    manual_seams: &BTreeSet<(u32, u32)>,
) -> Vec<Vec<u32>> {
    let (islands, _, _) = build_islands_with_seams(result, manual_seams);
    if let Some(corners) = &layout.corner_uvs {
        islands
            .iter()
            .map(|island| {
                let mut set = BTreeSet::new();
                for &global_tri in &island.global_triangles {
                    if let Some(tri_corners) = corners.get(global_tri) {
                        set.extend(tri_corners.iter().copied());
                    }
                }
                set.into_iter().collect()
            })
            .collect()
    } else {
        islands.into_iter().map(|island| island.vertices).collect()
    }
}

/// Build a UV layout with the requested method.
pub fn compute_uv_layout(result: &SimulationResult, method: UvMethod) -> Result<UvLayout> {
    match method {
        UvMethod::SeamAware => seam_aware_uv_layout(result),
        UvMethod::Shelf => shelf_uv_layout(result),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sim::{simulate, SimConfig};
    use crate::templates::{create_pattern, TemplateKind};

    fn tshirt_result() -> SimulationResult {
        let pattern = create_pattern(TemplateKind::Tshirt, None);
        let config = SimConfig {
            steps: 8,
            spacing_mm: 70.0,
            avatar: true,
            ..SimConfig::default()
        };
        simulate(&pattern, &config).unwrap()
    }

    #[test]
    fn seam_aware_layout_is_valid_and_never_worse_than_shelf() {
        let result = tshirt_result();
        let seam = seam_aware_uv_layout(&result).unwrap();
        let shelf = shelf_uv_layout(&result).unwrap();
        assert_eq!(seam.uvs.len(), result.positions_m.len());
        assert!(seam.island_count >= result.pieces.len());
        assert!(seam.stats.triangle_count > 0);
        assert!(seam.atlas_padding > 0.0);
        assert!(seam.atlas_coverage > 0.1 && seam.atlas_coverage <= 1.0);
        for uv in &seam.uvs {
            assert!(uv[0].is_finite() && uv[1].is_finite());
            assert!((0.0..=1.0).contains(&uv[0]) && (0.0..=1.0).contains(&uv[1]));
        }
        assert!(
            seam.stats.stretch_error_mean <= shelf.stats.stretch_error_mean + 1e-9,
            "seam stretch {} vs shelf {}",
            seam.stats.stretch_error_mean,
            shelf.stats.stretch_error_mean
        );
        assert!(
            seam.stats.area_error_mean <= shelf.stats.area_error_mean + 1e-9,
            "seam area {} vs shelf {}",
            seam.stats.area_error_mean,
            shelf.stats.area_error_mean
        );
        assert!(seam.stats.stretch_error_mean < 0.35);
        assert_eq!(seam.method, UvMethod::SeamAware);
        assert_eq!(shelf.method, UvMethod::Shelf);
    }

    #[test]
    fn seam_aware_layout_is_deterministic_and_parses_methods() {
        let result = tshirt_result();
        let a = seam_aware_uv_layout(&result).unwrap();
        let b = seam_aware_uv_layout(&result).unwrap();
        assert_eq!(a, b);
        assert_eq!(UvMethod::parse("seam-aware").unwrap(), UvMethod::SeamAware);
        assert_eq!("shelf".parse::<UvMethod>().unwrap(), UvMethod::Shelf);
        assert!(UvMethod::parse("bogus").is_err());
        let shelf = shelf_uv_layout(&result).unwrap();
        assert!(shelf.island_count >= 1);
    }

    #[test]
    fn distortion_measure_is_zero_for_isometric_flat_layout() {
        let positions = vec![
            Vec3::new(0.0, 0.0, 0.0),
            Vec3::new(1.0, 0.0, 0.0),
            Vec3::new(0.0, 1.0, 0.0),
        ];
        let triangles = vec![[0u32, 1, 2]];
        let uvs = vec![[0.0, 0.0], [1.0, 0.0], [0.0, 1.0]];
        let stats = measure_uv_distortion(&positions, &triangles, &uvs);
        assert_eq!(stats.triangle_count, 1);
        assert!(stats.stretch_error_mean < 1e-9);
        assert!(stats.area_error_mean < 1e-9);
        // Stretch one axis 2x: s1/s2 = 2, stretch = ln 2.
        let stretched = vec![[0.0, 0.0], [2.0, 0.0], [0.0, 1.0]];
        let stats = measure_uv_distortion(&positions, &triangles, &stretched);
        assert!((stats.stretch_error_mean - 2.0f64.ln()).abs() < 1e-9);
    }
}
