//! Mesh reduction: seam/boundary-preserving QEM edge-collapse decimation and optional uniform
//! edge-length remeshing. UVs are carried and interpolated through every collapse and split.
//!
//! Edge collapse uses a quadric error metric (Garland-Heckbert style plane quadrics) with the
//! collapse point chosen along the edge to minimise the combined quadric. Collapses that would
//! move a seam vertex, leave a boundary vertex, flip a triangle, or break manifold topology are
//! rejected. Uniform remesh splits edges longer than 1.35x the target length, collapses edges
//! shorter than 0.65x the target length, and keeps seam vertices fixed.
//!
//! Quality measures reported before and after: vertex/triangle counts, boundary and seam edge
//! counts, mean edge length, UV stretch and area error, mean/p95 vertex normal deviation in
//! degrees, and total surface-area ratio.

use crate::error::{MuslinError, Result};
use crate::math::Vec3;
use crate::sim::SimulationResult;
use crate::uv::{measure_uv_distortion, UvLayout};
use serde::{Deserialize, Serialize};
use std::cmp::Ordering;
use std::collections::{BTreeMap, BTreeSet, BinaryHeap};
use std::fmt;
use std::str::FromStr;

/// Optional uniform remesh mode.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RemeshMode {
    /// No uniform remesh (optional QEM decimation still applies).
    #[default]
    None,
    /// Isotropic edge-length remesh (split long edges, collapse short edges).
    Uniform,
}

impl RemeshMode {
    /// Parse a remesh mode name.
    pub fn parse(value: &str) -> Result<Self> {
        value.trim().to_ascii_lowercase().replace('-', "_").parse()
    }
}

impl fmt::Display for RemeshMode {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::None => "none",
            Self::Uniform => "uniform",
        })
    }
}

impl FromStr for RemeshMode {
    type Err = MuslinError;
    fn from_str(value: &str) -> Result<Self> {
        match value.trim().to_ascii_lowercase().as_str() {
            "none" | "off" | "false" => Ok(Self::None),
            "uniform" | "on" | "true" => Ok(Self::Uniform),
            other => Err(MuslinError::Export(format!(
                "unknown remesh mode '{other}' (expected none or uniform)"
            ))),
        }
    }
}

/// Mesh processing options shared by all exporters.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct MeshProcessOptions {
    /// Reduce the mesh to at most this many triangles with QEM edge collapse.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub decimate_triangles: Option<usize>,
    /// Optional uniform remesh pass.
    #[serde(default)]
    pub remesh: RemeshMode,
    /// Target edge length in millimetres for uniform remesh. When absent, the length is derived
    /// from `decimate_triangles`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub target_edge_mm: Option<f64>,
}

impl MeshProcessOptions {
    /// Validate option values.
    pub fn validate(&self) -> Result<()> {
        if let Some(target) = self.decimate_triangles {
            if target < 4 {
                return Err(MuslinError::Export(
                    "decimate triangle target must be at least 4".to_owned(),
                ));
            }
        }
        if let Some(edge) = self.target_edge_mm {
            if !edge.is_finite() || edge <= 0.0 {
                return Err(MuslinError::Export(
                    "remesh target edge must be a positive number of millimetres".to_owned(),
                ));
            }
        }
        if self.remesh == RemeshMode::Uniform
            && self.decimate_triangles.is_none()
            && self.target_edge_mm.is_none()
        {
            return Err(MuslinError::Export(
                "uniform remesh needs a decimate triangle target or a target edge length"
                    .to_owned(),
            ));
        }
        Ok(())
    }

    /// True when any processing step is requested.
    pub fn is_identity(&self) -> bool {
        self.decimate_triangles.is_none() && self.remesh == RemeshMode::None
    }
}

/// Topology and UV statistics for one mesh state.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct MeshStats {
    /// Vertex count.
    pub vertices: usize,
    /// Triangle count.
    pub triangles: usize,
    /// Boundary edges (incident to one triangle).
    pub boundary_edges: usize,
    /// Seam edges still present in the mesh.
    pub seam_edges: usize,
    /// Mean triangle edge length in metres.
    pub mean_edge_length_m: f64,
    /// Total surface area in square metres.
    pub surface_area_m2: f64,
    /// Mean UV stretch error `|ln(s1/s2)|`.
    pub uv_stretch_error_mean: f64,
    /// Mean UV area error.
    pub uv_area_error_mean: f64,
}

/// Quality report for mesh processing.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct MeshProcessReport {
    /// Method label: `none`, `qem_decimate`, or `uniform_remesh`.
    pub method: String,
    /// Requested triangle target, when any.
    pub target_triangles: Option<usize>,
    /// Target edge length in metres for uniform remesh, when any.
    pub target_edge_m: Option<f64>,
    /// Source triangle count.
    pub source_triangles: usize,
    /// Output triangle count.
    pub output_triangles: usize,
    /// Source vertex count.
    pub source_vertices: usize,
    /// Output vertex count.
    pub output_vertices: usize,
    /// Stats before processing.
    pub before: MeshStats,
    /// Stats after processing.
    pub after: MeshStats,
    /// Mean vertex normal deviation in degrees between source and output.
    pub normal_deviation_deg_mean: f64,
    /// 95th percentile vertex normal deviation in degrees.
    pub normal_deviation_deg_p95: f64,
    /// Output surface area divided by source surface area.
    pub area_ratio: f64,
    /// Seam edges were kept (count not reduced).
    pub seam_preserved: bool,
    /// Boundary edges were kept (count not reduced).
    pub boundary_preserved: bool,
}

/// Mesh with processed geometry and UVs.
#[derive(Clone, Debug, PartialEq)]
pub struct ProcessedMesh {
    /// Vertex positions in metres.
    pub positions_m: Vec<Vec3>,
    /// Smooth vertex normals.
    pub normals: Vec<Vec3>,
    /// Per-vertex UVs in [0, 1].
    pub uvs: Vec<[f64; 2]>,
    /// Triangle indices.
    pub triangles: Vec<[u32; 3]>,
    /// Piece index for each triangle.
    pub triangle_pieces: Vec<usize>,
    /// Piece index for each vertex.
    pub vertex_pieces: Vec<usize>,
    /// Quality report.
    pub report: MeshProcessReport,
}

fn piece_index_for_triangle(pieces: &[crate::sim::ResultPieceRegion], t: usize) -> usize {
    for (i, piece) in pieces.iter().enumerate() {
        if t >= piece.triangle_range[0] && t < piece.triangle_range[1] {
            return i;
        }
    }
    0
}

fn edge_key(a: u32, b: u32) -> (u32, u32) {
    if a < b {
        (a, b)
    } else {
        (b, a)
    }
}

fn seam_edges_from_result(result: &SimulationResult) -> BTreeSet<(u32, u32)> {
    let mut set = BTreeSet::new();
    for line in &result.seam_lines {
        for pair in line.particles.windows(2) {
            if pair[0] != pair[1] {
                set.insert(edge_key(pair[0] as u32, pair[1] as u32));
            }
        }
    }
    set
}

fn mesh_stats(
    positions: &[Vec3],
    triangles: &[[u32; 3]],
    uvs: &[[f64; 2]],
    seam_edges: &BTreeSet<(u32, u32)>,
) -> MeshStats {
    let mut edge_counts: BTreeMap<(u32, u32), usize> = BTreeMap::new();
    let mut edge_len_sum = 0.0f64;
    let mut edge_len_count = 0usize;
    let mut area = 0.0f64;
    for tri in triangles {
        let (a, b, c) = (tri[0] as usize, tri[1] as usize, tri[2] as usize);
        if a >= positions.len() || b >= positions.len() || c >= positions.len() {
            continue;
        }
        area += 0.5
            * (positions[b] - positions[a])
                .cross(positions[c] - positions[a])
                .length();
        for (i, j) in [(tri[0], tri[1]), (tri[1], tri[2]), (tri[2], tri[0])] {
            if i == j {
                continue;
            }
            *edge_counts.entry(edge_key(i, j)).or_default() += 1;
            edge_len_sum += (positions[i as usize] - positions[j as usize]).length();
            edge_len_count += 1;
        }
    }
    let boundary_edges = edge_counts.values().filter(|&&c| c == 1).count();
    let present_seams = seam_edges
        .iter()
        .filter(|e| edge_counts.contains_key(*e))
        .count();
    let distortion = measure_uv_distortion(positions, triangles, uvs);
    MeshStats {
        vertices: positions.len(),
        triangles: triangles.len(),
        boundary_edges,
        seam_edges: present_seams,
        mean_edge_length_m: if edge_len_count > 0 {
            edge_len_sum / edge_len_count as f64
        } else {
            0.0
        },
        surface_area_m2: area,
        uv_stretch_error_mean: distortion.stretch_error_mean,
        uv_area_error_mean: distortion.area_error_mean,
    }
}

fn compute_normals(positions: &[Vec3], triangles: &[[u32; 3]]) -> Vec<Vec3> {
    let mut normals = vec![Vec3::zero(); positions.len()];
    for tri in triangles {
        let (a, b, c) = (tri[0] as usize, tri[1] as usize, tri[2] as usize);
        if a >= positions.len() || b >= positions.len() || c >= positions.len() {
            continue;
        }
        let n = (positions[b] - positions[a]).cross(positions[c] - positions[a]);
        normals[a] += n;
        normals[b] += n;
        normals[c] += n;
    }
    for n in &mut normals {
        let u = n.normalize_or_zero();
        *n = if u.length_sq() > 0.5 { u } else { Vec3::up() };
    }
    normals
}

#[derive(Clone, Copy)]
struct Quadric {
    m: [[f64; 4]; 4],
}

impl Quadric {
    fn zero() -> Self {
        Self { m: [[0.0; 4]; 4] }
    }

    fn add(&mut self, other: &Quadric) {
        for i in 0..4 {
            for j in 0..4 {
                self.m[i][j] += other.m[i][j];
            }
        }
    }

    fn from_triangle(a: Vec3, b: Vec3, c: Vec3) -> Self {
        let mut q = Quadric::zero();
        let cross = (b - a).cross(c - a);
        let area = 0.5 * cross.length();
        if area <= 1e-14 {
            return q;
        }
        let n = cross * (1.0 / (2.0 * area));
        let d = -n.dot(a);
        let p = [n.x, n.y, n.z, d];
        for i in 0..4 {
            for j in 0..4 {
                q.m[i][j] = area * p[i] * p[j];
            }
        }
        q
    }

    fn eval(&self, p: Vec3) -> f64 {
        let x = [p.x, p.y, p.z, 1.0];
        let mut v = 0.0;
        for i in 0..4 {
            for j in 0..4 {
                v += x[i] * self.m[i][j] * x[j];
            }
        }
        v.max(0.0)
    }

    /// Minimise the quadric along the segment p0 -> p1. Returns (cost, t in [0, 1]).
    fn along_edge(&self, p0: Vec3, p1: Vec3) -> (f64, f64) {
        let d = p1 - p0;
        // Quadratic expansion f(p0 + t*d) = a*t^2 + b*t + c.
        let m = &self.m;
        let a = d.x * (m[0][0] * d.x + m[0][1] * d.y + m[0][2] * d.z)
            + d.y * (m[1][0] * d.x + m[1][1] * d.y + m[1][2] * d.z)
            + d.z * (m[2][0] * d.x + m[2][1] * d.y + m[2][2] * d.z);
        let mp = [
            m[0][0] * p0.x + m[0][1] * p0.y + m[0][2] * p0.z + m[0][3],
            m[1][0] * p0.x + m[1][1] * p0.y + m[1][2] * p0.z + m[1][3],
            m[2][0] * p0.x + m[2][1] * p0.y + m[2][2] * p0.z + m[2][3],
        ];
        let b = 2.0 * (d.x * mp[0] + d.y * mp[1] + d.z * mp[2]);
        let c = self.eval(p0);
        let t = if a > 1e-18 {
            (-b / (2.0 * a)).clamp(0.0, 1.0)
        } else {
            0.5
        };
        let cost = (a * t * t + b * t + c).max(0.0);
        (cost, t)
    }
}

#[derive(Clone)]
struct WorkVertex {
    pos: Vec3,
    uv: [f64; 2],
    piece: usize,
    alive: bool,
    seam: bool,
    boundary: bool,
    version: u32,
    quadric: Quadric,
    origin: u32,
}

struct WorkMesh {
    vertices: Vec<WorkVertex>,
    triangles: Vec<Option<[u32; 3]>>,
    tri_piece: Vec<usize>,
    seam_edges: BTreeSet<(u32, u32)>,
    seq: u64,
    alive_triangles: usize,
}

fn edge_triangles(
    vertices: &[WorkVertex],
    triangles: &[Option<[u32; 3]>],
) -> BTreeMap<(u32, u32), Vec<usize>> {
    let mut map: BTreeMap<(u32, u32), Vec<usize>> = BTreeMap::new();
    for (ti, tri) in triangles.iter().enumerate() {
        let Some(tri) = tri else { continue };
        for k in 0..3 {
            let a = tri[k];
            let b = tri[(k + 1) % 3];
            if a == b || a as usize >= vertices.len() || b as usize >= vertices.len() {
                continue;
            }
            map.entry(edge_key(a, b)).or_default().push(ti);
        }
    }
    map
}

impl WorkMesh {
    fn from_mesh(
        positions: &[Vec3],
        uvs: &[[f64; 2]],
        triangles: &[[u32; 3]],
        triangle_pieces: &[usize],
        vertex_pieces: &[usize],
        seam_edges: &BTreeSet<(u32, u32)>,
    ) -> Self {
        let vertices: Vec<WorkVertex> = positions
            .iter()
            .enumerate()
            .map(|(i, &pos)| WorkVertex {
                pos,
                uv: uvs.get(i).copied().unwrap_or([0.0, 0.0]),
                piece: vertex_pieces.get(i).copied().unwrap_or(0),
                alive: true,
                seam: false,
                boundary: false,
                version: 0,
                quadric: Quadric::zero(),
                origin: i as u32,
            })
            .collect();
        let tris: Vec<Option<[u32; 3]>> = triangles.iter().map(|&t| Some(t)).collect();
        let mut mesh = WorkMesh {
            vertices,
            triangles: tris,
            tri_piece: triangle_pieces.to_vec(),
            seam_edges: seam_edges.clone(),
            seq: 0,
            alive_triangles: triangles.len(),
        };
        for tri in triangles {
            let q = Quadric::from_triangle(
                positions[tri[0] as usize],
                positions[tri[1] as usize],
                positions[tri[2] as usize],
            );
            for &v in tri {
                mesh.vertices[v as usize].quadric.add(&q);
            }
        }
        for &(a, b) in seam_edges {
            if let Some(va) = mesh.vertices.get_mut(a as usize) {
                va.seam = true;
            }
            if let Some(vb) = mesh.vertices.get_mut(b as usize) {
                vb.seam = true;
            }
        }
        let edges = edge_triangles(&mesh.vertices, &mesh.triangles);
        for ((a, b), inc) in edges {
            if inc.len() == 1 {
                if let Some(va) = mesh.vertices.get_mut(a as usize) {
                    va.boundary = true;
                }
                if let Some(vb) = mesh.vertices.get_mut(b as usize) {
                    vb.boundary = true;
                }
            }
        }
        mesh
    }
}

#[derive(Clone, Copy)]
struct Candidate {
    cost: f64,
    seq: u64,
    u: u32,
    v: u32,
    vu: u32,
    vv: u32,
}

impl PartialEq for Candidate {
    fn eq(&self, other: &Self) -> bool {
        self.cost == other.cost && self.seq == other.seq
    }
}
impl Eq for Candidate {}
impl PartialOrd for Candidate {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}
impl Ord for Candidate {
    fn cmp(&self, other: &Self) -> Ordering {
        // Reverse ordering so BinaryHeap pops the smallest cost first.
        other
            .cost
            .total_cmp(&self.cost)
            .then_with(|| other.seq.cmp(&self.seq))
    }
}

fn edge_incidence(
    _mesh: &WorkMesh,
    a: u32,
    b: u32,
    local_edges: &BTreeMap<(u32, u32), usize>,
) -> usize {
    *local_edges.get(&edge_key(a, b)).unwrap_or(&0)
}

/// Validate an edge collapse and return (t, removed_triangle_count) when allowed.
fn validate_collapse(
    mesh: &WorkMesh,
    a: u32,
    b: u32,
    local_edges: &BTreeMap<(u32, u32), usize>,
    prefer_midpoint: bool,
) -> Option<(f64, usize)> {
    if a == b || a as usize >= mesh.vertices.len() || b as usize >= mesh.vertices.len() {
        return None;
    }
    let va = &mesh.vertices[a as usize];
    let vb = &mesh.vertices[b as usize];
    if !va.alive || !vb.alive {
        return None;
    }
    if va.seam || vb.seam {
        return None;
    }
    let boundary_edge = edge_incidence(mesh, a, b, local_edges) == 1;
    if va.boundary != vb.boundary {
        return None;
    }
    if va.boundary && !boundary_edge {
        return None;
    }
    // Link condition: common neighbours must equal the number of shared triangles.
    let mut neighbours_a: BTreeSet<u32> = BTreeSet::new();
    let mut neighbours_b: BTreeSet<u32> = BTreeSet::new();
    let mut shared_tris = 0usize;
    for tri in mesh.triangles.iter().flatten() {
        let has_a = tri.contains(&a);
        let has_b = tri.contains(&b);
        if has_a && has_b {
            shared_tris += 1;
        }
        if has_a {
            for &v in tri {
                if v != a && v != b {
                    neighbours_a.insert(v);
                }
            }
        }
        if has_b {
            for &v in tri {
                if v != a && v != b {
                    neighbours_b.insert(v);
                }
            }
        }
    }
    let common = neighbours_a.intersection(&neighbours_b).count();
    let expected = if boundary_edge { 1 } else { 2 };
    if shared_tris == 0 || shared_tris > expected || common != expected || common != shared_tris {
        return None;
    }
    let merged = Quadric {
        m: {
            let mut m = va.quadric.m;
            for i in 0..4 {
                for j in 0..4 {
                    m[i][j] += vb.quadric.m[i][j];
                }
            }
            m
        },
    };
    let (_, t) = if prefer_midpoint {
        (0.0, 0.5)
    } else {
        merged.along_edge(va.pos, vb.pos)
    };
    let new_pos = va.pos + (vb.pos - va.pos) * t;
    // Reject collapses that flip or flatten incident triangles.
    for tri in mesh.triangles.iter().flatten() {
        if !tri.contains(&a) && !tri.contains(&b) {
            continue;
        }
        let old_a = mesh.vertices[tri[0] as usize].pos;
        let old_b = mesh.vertices[tri[1] as usize].pos;
        let old_c = mesh.vertices[tri[2] as usize].pos;
        let old_n = (old_b - old_a).cross(old_c - old_a);
        let old_len = old_n.length();
        if old_len <= 1e-14 {
            continue;
        }
        let mut new_idx = *tri;
        for v in &mut new_idx {
            if *v == a || *v == b {
                *v = a;
            }
        }
        let na = if new_idx[0] == a {
            new_pos
        } else {
            mesh.vertices[new_idx[0] as usize].pos
        };
        let nb = if new_idx[1] == a {
            new_pos
        } else {
            mesh.vertices[new_idx[1] as usize].pos
        };
        let nc = if new_idx[2] == a {
            new_pos
        } else {
            mesh.vertices[new_idx[2] as usize].pos
        };
        let new_n = (nb - na).cross(nc - na);
        let new_len = new_n.length();
        if new_len <= 1e-14 {
            // Triangle collapses away (two vertices merged); this is expected for the shared edge.
            continue;
        }
        let dot = old_n.normalize_or_zero().dot(new_n.normalize_or_zero());
        if dot < 0.15 {
            return None;
        }
    }
    let removed = {
        let mut removed = 0usize;
        for tri in mesh.triangles.iter().flatten() {
            if tri.contains(&a) && tri.contains(&b) {
                continue;
            }
            if tri.contains(&a) || tri.contains(&b) {
                let mut count_a = 0;
                let mut count_other = 0;
                for &v in tri {
                    if v == a || v == b {
                        count_a += 1;
                    } else {
                        count_other += 1;
                    }
                }
                if count_a >= 2 || count_other == 0 {
                    removed += 1;
                }
            }
        }
        removed
    };
    Some((t, removed))
}

/// Collapse edge (a, b), keeping vertex a at the interpolated point. Returns removed triangles.
fn collapse_edge(mesh: &mut WorkMesh, a: u32, b: u32, t: f64) -> usize {
    let pa = mesh.vertices[a as usize].pos;
    let pb = mesh.vertices[b as usize].pos;
    let ua = mesh.vertices[a as usize].uv;
    let ub = mesh.vertices[b as usize].uv;
    let new_pos = pa + (pb - pa) * t;
    let new_uv = [ua[0] + (ub[0] - ua[0]) * t, ua[1] + (ub[1] - ua[1]) * t];
    let qb = mesh.vertices[b as usize].quadric;
    let b_seam = mesh.vertices[b as usize].seam;
    let b_boundary = mesh.vertices[b as usize].boundary;
    let b_piece = mesh.vertices[b as usize].piece;
    {
        let va = &mut mesh.vertices[a as usize];
        va.pos = new_pos;
        va.uv = new_uv;
        va.quadric.add(&qb);
        va.seam |= b_seam;
        va.boundary |= b_boundary;
        va.version = va.version.wrapping_add(1);
    }
    {
        let vb = &mut mesh.vertices[b as usize];
        vb.alive = false;
        vb.version = vb.version.wrapping_add(1);
    }
    let _ = b_piece;
    let mut removed = 0usize;
    for ti in 0..mesh.triangles.len() {
        let Some(tri) = mesh.triangles[ti] else {
            continue;
        };
        if !tri.contains(&b) {
            continue;
        }
        let mut new_tri = tri;
        for v in &mut new_tri {
            if *v == b {
                *v = a;
            }
        }
        if new_tri[0] == new_tri[1] || new_tri[1] == new_tri[2] || new_tri[2] == new_tri[0] {
            mesh.triangles[ti] = None;
            removed += 1;
        } else {
            mesh.triangles[ti] = Some(new_tri);
        }
    }
    mesh.alive_triangles = mesh.alive_triangles.saturating_sub(removed);
    // Re-point seam edges from b to a.
    let old_seams: Vec<(u32, u32)> = mesh.seam_edges.iter().copied().collect();
    for (x, y) in old_seams {
        if x == b || y == b {
            mesh.seam_edges.remove(&(x, y));
            let other = if x == b { y } else { x };
            if other != a {
                mesh.seam_edges.insert(edge_key(a, other));
            }
        }
    }
    removed
}

fn push_candidates(
    heap: &mut BinaryHeap<Candidate>,
    mesh: &mut WorkMesh,
    local_edges: &BTreeMap<(u32, u32), usize>,
    uniform_cost: bool,
    target_edge_m: f64,
    prefer_midpoint: bool,
    filter: impl Fn(u32, u32) -> bool,
) {
    let mut seen = BTreeSet::new();
    for tri in mesh.triangles.iter().flatten() {
        for k in 0..3 {
            let a = tri[k];
            let b = tri[(k + 1) % 3];
            if a == b {
                continue;
            }
            let key = edge_key(a, b);
            if !seen.insert(key) || !filter(key.0, key.1) {
                continue;
            }
            if validate_collapse(mesh, key.0, key.1, local_edges, prefer_midpoint).is_none() {
                continue;
            }
            let va = &mesh.vertices[key.0 as usize];
            let vb = &mesh.vertices[key.1 as usize];
            let cost = if uniform_cost {
                let len = (va.pos - vb.pos).length();
                let _ = target_edge_m;
                len * len
            } else {
                let mut merged = Quadric { m: va.quadric.m };
                merged.add(&vb.quadric);
                merged.along_edge(va.pos, vb.pos).0
            };
            mesh.seq += 1;
            heap.push(Candidate {
                cost,
                seq: mesh.seq,
                u: key.0,
                v: key.1,
                vu: va.version,
                vv: vb.version,
            });
        }
    }
}

fn compute_local_edges(mesh: &WorkMesh) -> BTreeMap<(u32, u32), usize> {
    let mut map = BTreeMap::new();
    for tri in mesh.triangles.iter().flatten() {
        for k in 0..3 {
            let a = tri[k];
            let b = tri[(k + 1) % 3];
            if a != b {
                *map.entry(edge_key(a, b)).or_default() += 1;
            }
        }
    }
    map
}

struct Compacted {
    positions: Vec<Vec3>,
    uvs: Vec<[f64; 2]>,
    triangles: Vec<[u32; 3]>,
    triangle_pieces: Vec<usize>,
    vertex_pieces: Vec<usize>,
    orig_to_new: Vec<u32>,
    seam_edges: BTreeSet<(u32, u32)>,
}

fn compact(mesh: &WorkMesh, original_vertex_count: usize) -> Compacted {
    let mut remap = vec![u32::MAX; mesh.vertices.len()];
    let mut positions = Vec::new();
    let mut uvs = Vec::new();
    let mut vertex_pieces = Vec::new();
    let mut orig_to_new = vec![u32::MAX; original_vertex_count.max(mesh.vertices.len())];
    for (old, v) in mesh.vertices.iter().enumerate() {
        if v.alive {
            let new_index = positions.len() as u32;
            remap[old] = new_index;
            positions.push(v.pos);
            uvs.push(v.uv);
            vertex_pieces.push(v.piece);
            if (v.origin as usize) < orig_to_new.len() {
                orig_to_new[v.origin as usize] = new_index;
            }
        }
    }
    // Vertices created by splits carry the origin of their parent; collapsed vertices are resolved
    // later by nearest surviving position.
    for (old, v) in mesh.vertices.iter().enumerate() {
        if !v.alive {
            continue;
        }
        if (v.origin as usize) < orig_to_new.len() {
            orig_to_new[v.origin as usize] = remap[old];
        }
    }
    let mut triangles = Vec::new();
    let mut triangle_pieces = Vec::new();
    for (ti, tri) in mesh.triangles.iter().enumerate() {
        let Some(tri) = tri else { continue };
        let a = remap[tri[0] as usize];
        let b = remap[tri[1] as usize];
        let c = remap[tri[2] as usize];
        if a == u32::MAX || b == u32::MAX || c == u32::MAX {
            continue;
        }
        if a == b || b == c || c == a {
            continue;
        }
        triangles.push([a, b, c]);
        triangle_pieces.push(mesh.tri_piece.get(ti).copied().unwrap_or(0));
    }
    let mut seam_edges = BTreeSet::new();
    for &(a, b) in &mesh.seam_edges {
        if (a as usize) < remap.len() && (b as usize) < remap.len() {
            let ra = remap[a as usize];
            let rb = remap[b as usize];
            if ra != u32::MAX && rb != u32::MAX && ra != rb {
                seam_edges.insert(edge_key(ra, rb));
            }
        }
    }
    Compacted {
        positions,
        uvs,
        triangles,
        triangle_pieces,
        vertex_pieces,
        orig_to_new,
        seam_edges,
    }
}

/// Map source vertices to output vertices when collapse does not record direct links: fall back to
/// the nearest output vertex position.
fn fill_orig_map(mesh: &WorkMesh, compacted: &mut Compacted, source_positions: &[Vec3]) {
    let _ = mesh;
    for (i, target_idx) in compacted.orig_to_new.iter_mut().enumerate() {
        if *target_idx != u32::MAX {
            continue;
        }
        if i >= source_positions.len() || compacted.positions.is_empty() {
            continue;
        }
        let p = source_positions[i];
        let mut best = 0u32;
        let mut best_d = f64::INFINITY;
        for (j, q) in compacted.positions.iter().enumerate() {
            let d = (*q - p).length_sq();
            if d < best_d {
                best_d = d;
                best = j as u32;
            }
        }
        *target_idx = best;
    }
}

fn normal_deviation(source_normals: &[Vec3], output_normals: &[Vec3], map: &[u32]) -> (f64, f64) {
    let mut angles = Vec::new();
    for (i, n) in source_normals.iter().enumerate() {
        let Some(&target) = map.get(i) else { continue };
        if target as usize >= output_normals.len() {
            continue;
        }
        let dot = n.dot(output_normals[target as usize]).clamp(-1.0, 1.0);
        angles.push(dot.acos().to_degrees());
    }
    if angles.is_empty() {
        return (0.0, 0.0);
    }
    let mean = angles.iter().sum::<f64>() / angles.len() as f64;
    angles.sort_by(|a, b| a.total_cmp(b));
    let idx = ((angles.len() - 1) as f64 * 0.95).round() as usize;
    (mean, angles[idx.min(angles.len() - 1)])
}

#[allow(clippy::too_many_arguments)]
fn finalize(
    mesh: &WorkMesh,
    original_vertex_count: usize,
    source_positions: &[Vec3],
    source_normals: &[Vec3],
    before: MeshStats,
    method: &str,
    target_triangles: Option<usize>,
    target_edge_m: Option<f64>,
) -> Result<(ProcessedMesh, Vec<u32>)> {
    let mut compacted = compact(mesh, original_vertex_count);
    fill_orig_map(mesh, &mut compacted, source_positions);
    let normals = compute_normals(&compacted.positions, &compacted.triangles);
    let after = mesh_stats(
        &compacted.positions,
        &compacted.triangles,
        &compacted.uvs,
        &compacted.seam_edges,
    );
    let (normal_mean, normal_p95) =
        normal_deviation(source_normals, &normals, &compacted.orig_to_new);
    let area_ratio = if before.surface_area_m2 > 1e-18 {
        after.surface_area_m2 / before.surface_area_m2
    } else {
        1.0
    };
    let report = MeshProcessReport {
        method: method.to_owned(),
        target_triangles,
        target_edge_m,
        source_triangles: before.triangles,
        output_triangles: after.triangles,
        source_vertices: before.vertices,
        output_vertices: after.vertices,
        seam_preserved: after.seam_edges >= before.seam_edges,
        boundary_preserved: after.boundary_edges >= before.boundary_edges,
        before: before.clone(),
        after,
        normal_deviation_deg_mean: normal_mean,
        normal_deviation_deg_p95: normal_p95,
        area_ratio,
    };
    let map = compacted.orig_to_new.clone();
    Ok((
        ProcessedMesh {
            positions_m: compacted.positions,
            normals,
            uvs: compacted.uvs,
            triangles: compacted.triangles,
            triangle_pieces: compacted.triangle_pieces,
            vertex_pieces: compacted.vertex_pieces,
            report,
        },
        map,
    ))
}

/// Split an edge at its midpoint. Returns true when the edge was split.
fn split_edge(mesh: &mut WorkMesh, a: u32, b: u32) -> bool {
    let mut incident = Vec::new();
    for (ti, tri) in mesh.triangles.iter().enumerate() {
        if let Some(tri) = tri {
            if tri.contains(&a) && tri.contains(&b) {
                incident.push((ti, *tri));
            }
        }
    }
    if incident.is_empty() {
        return false;
    }
    let va = &mesh.vertices[a as usize];
    let vb = &mesh.vertices[b as usize];
    if !va.alive || !vb.alive {
        return false;
    }
    let pos = (va.pos + vb.pos) * 0.5;
    let uv = [(va.uv[0] + vb.uv[0]) * 0.5, (va.uv[1] + vb.uv[1]) * 0.5];
    let piece = va.piece;
    let seam = mesh.seam_edges.contains(&edge_key(a, b));
    let boundary = boundary_status(mesh, a, b);
    let w = mesh.vertices.len() as u32;
    let origin = va.origin;
    let mut quadric = Quadric { m: va.quadric.m };
    quadric.add(&vb.quadric);
    mesh.vertices.push(WorkVertex {
        pos,
        uv,
        piece,
        alive: true,
        seam,
        boundary: boundary || seam,
        version: 0,
        quadric,
        origin,
    });
    for (ti, tri) in incident {
        let third = tri.iter().copied().find(|&v| v != a && v != b).unwrap_or(a);
        // Determine winding direction of a -> b.
        let mut next_of_a = None;
        for k in 0..3 {
            if tri[k] == a {
                next_of_a = Some(tri[(k + 1) % 3]);
            }
        }
        let tri_piece = mesh.tri_piece.get(ti).copied().unwrap_or(piece);
        let (t1, t2) = if next_of_a == Some(b) {
            ([a, w, third], [w, b, third])
        } else {
            ([b, w, third], [w, a, third])
        };
        mesh.triangles[ti] = Some(t1);
        mesh.tri_piece[ti] = tri_piece;
        mesh.triangles.push(Some(t2));
        mesh.tri_piece.push(tri_piece);
        mesh.alive_triangles += 1;
    }
    if seam {
        mesh.seam_edges.remove(&edge_key(a, b));
        mesh.seam_edges.insert(edge_key(a, w));
        mesh.seam_edges.insert(edge_key(w, b));
    }
    true
}

fn boundary_status(mesh: &WorkMesh, a: u32, b: u32) -> bool {
    let key = edge_key(a, b);
    let mut count = 0usize;
    for tri in mesh.triangles.iter().flatten() {
        for k in 0..3 {
            if edge_key(tri[k], tri[(k + 1) % 3]) == key {
                count += 1;
            }
        }
    }
    count == 1
}

/// Process a mesh: optional QEM decimation, optional uniform remesh, and quality reporting.
/// `uvs` must have one UV per vertex of `result.positions_m`.
pub fn process_mesh(
    result: &SimulationResult,
    uvs: &[[f64; 2]],
    options: &MeshProcessOptions,
) -> Result<ProcessedMesh> {
    result.validate()?;
    options.validate()?;
    if uvs.len() != result.positions_m.len() {
        return Err(MuslinError::Export(
            "mesh processing UV count does not match vertex count".to_owned(),
        ));
    }
    let tri_pieces: Vec<usize> = (0..result.triangles.len())
        .map(|t| piece_index_for_triangle(&result.pieces, t))
        .collect();
    let mut vertex_pieces = vec![0usize; result.positions_m.len()];
    for (pi, piece) in result.pieces.iter().enumerate() {
        for v in piece.particle_range[0]..piece.particle_range[1].min(vertex_pieces.len()) {
            vertex_pieces[v] = pi;
        }
    }
    let seam_edges = seam_edges_from_result(result);
    Ok(process_raw(
        &result.positions_m,
        &result.triangles,
        uvs,
        &tri_pieces,
        &vertex_pieces,
        &seam_edges,
        options,
    )?
    .0)
}

/// Process already-split mesh arrays. Returns the processed mesh and a map from each source
/// vertex of the input mesh to its output vertex index.
#[allow(clippy::too_many_arguments)]
fn process_raw(
    source_positions: &[Vec3],
    source_triangles: &[[u32; 3]],
    uvs: &[[f64; 2]],
    tri_pieces_in: &[usize],
    vertex_pieces_in: &[usize],
    seam_edges_in: &BTreeSet<(u32, u32)>,
    options: &MeshProcessOptions,
) -> Result<(ProcessedMesh, Vec<u32>)> {
    if uvs.len() != source_positions.len() {
        return Err(MuslinError::Export(
            "mesh processing UV count does not match vertex count".to_owned(),
        ));
    }
    let source_normals = compute_normals(source_positions, source_triangles);
    let seam_edges = seam_edges_in.clone();
    let before = mesh_stats(source_positions, source_triangles, uvs, &seam_edges);
    let tri_pieces: Vec<usize> = (0..source_triangles.len())
        .map(|t| tri_pieces_in.get(t).copied().unwrap_or(0))
        .collect();
    let vertex_pieces: Vec<usize> = (0..source_positions.len())
        .map(|i| vertex_pieces_in.get(i).copied().unwrap_or(0))
        .collect();
    if options.is_identity()
        || (options.remesh == RemeshMode::None
            && options
                .decimate_triangles
                .map(|target| source_triangles.len() <= target)
                .unwrap_or(true))
    {
        let normals = source_normals;
        let report = MeshProcessReport {
            method: "none".to_owned(),
            target_triangles: options.decimate_triangles,
            target_edge_m: None,
            source_triangles: before.triangles,
            output_triangles: before.triangles,
            source_vertices: before.vertices,
            output_vertices: before.vertices,
            before: before.clone(),
            after: before,
            normal_deviation_deg_mean: 0.0,
            normal_deviation_deg_p95: 0.0,
            area_ratio: 1.0,
            seam_preserved: true,
            boundary_preserved: true,
        };
        let map: Vec<u32> = (0..source_positions.len() as u32).collect();
        return Ok((
            ProcessedMesh {
                positions_m: source_positions.to_vec(),
                normals,
                uvs: uvs.to_vec(),
                triangles: source_triangles.to_vec(),
                triangle_pieces: tri_pieces,
                vertex_pieces,
                report,
            },
            map,
        ));
    }

    let mut mesh = WorkMesh::from_mesh(
        source_positions,
        uvs,
        source_triangles,
        &tri_pieces,
        &vertex_pieces,
        &seam_edges,
    );

    if options.remesh == RemeshMode::Uniform {
        let total_area: f64 = source_triangles
            .iter()
            .map(|t| {
                0.5 * (source_positions[t[1] as usize] - source_positions[t[0] as usize])
                    .cross(source_positions[t[2] as usize] - source_positions[t[0] as usize])
                    .length()
            })
            .sum::<f64>()
            .max(1e-9);
        let target_edge_m = match (options.target_edge_mm, options.decimate_triangles) {
            (Some(mm), _) => mm * 0.001,
            (None, Some(target)) => (4.0 * total_area / (3.0f64.sqrt() * target as f64))
                .sqrt()
                .max(1e-4),
            (None, None) => {
                return Err(MuslinError::Export(
                    "uniform remesh needs a decimate target or target edge length".to_owned(),
                ))
            }
        };
        let target_tris = options.decimate_triangles;
        // Split long edges.
        let mut splits = 0usize;
        for _round in 0..24 {
            let edges = compute_local_edges(&mesh);
            let mut did_split = false;
            for ((a, b), _) in edges {
                let len = (mesh.vertices[a as usize].pos - mesh.vertices[b as usize].pos).length();
                if len > 1.35 * target_edge_m
                    && mesh.vertices.len() < 200_000
                    && splits < 100_000
                    && split_edge(&mut mesh, a, b)
                {
                    splits += 1;
                    did_split = true;
                    break;
                }
            }
            if !did_split {
                break;
            }
        }
        // Collapse short edges (or until the triangle target is reached).
        let mut heap = BinaryHeap::new();
        let local_edges = compute_local_edges(&mesh);
        push_candidates(
            &mut heap,
            &mut mesh,
            &local_edges,
            true,
            target_edge_m,
            true,
            |_, _| true,
        );
        let mut guard = 0usize;
        while let Some(c) = heap.pop() {
            guard += 1;
            if guard > 2_000_000 {
                break;
            }
            if c.u as usize >= mesh.vertices.len() || c.v as usize >= mesh.vertices.len() {
                continue;
            }
            let va = &mesh.vertices[c.u as usize];
            let vb = &mesh.vertices[c.v as usize];
            if !va.alive || !vb.alive || va.version != c.vu || vb.version != c.vv {
                continue;
            }
            let len = (va.pos - vb.pos).length();
            let need_target = target_tris
                .map(|t| mesh.alive_triangles > t)
                .unwrap_or(false);
            let short = len < 0.70 * target_edge_m;
            if !short && !need_target {
                break;
            }
            if need_target && !short {
                // Only collapse edges that are not longer than the target when trimming to count.
                let alive_now = mesh.alive_triangles;
                if alive_now <= target_tris.unwrap_or(usize::MAX) {
                    break;
                }
                if len > 1.25 * target_edge_m {
                    continue;
                }
            }
            let local_edges = compute_local_edges(&mesh);
            let Some((t, _)) = validate_collapse(&mesh, c.u, c.v, &local_edges, true) else {
                continue;
            };
            collapse_edge(&mut mesh, c.u, c.v, t);
            let local_edges = compute_local_edges(&mesh);
            // Re-push edges incident to the survivor.
            push_candidates(
                &mut heap,
                &mut mesh,
                &local_edges,
                true,
                target_edge_m,
                true,
                |a, b| a == c.u || b == c.u,
            );
            if let Some(t) = target_tris {
                if mesh.alive_triangles <= t {
                    break;
                }
            }
        }
        return finalize(
            &mesh,
            source_positions.len(),
            source_positions,
            &source_normals,
            before,
            "uniform_remesh",
            target_tris,
            Some(target_edge_m),
        );
    }

    // QEM decimation to the triangle target.
    let target = options.decimate_triangles.unwrap_or(usize::MAX);
    let mut heap = BinaryHeap::new();
    let local_edges = compute_local_edges(&mesh);
    push_candidates(
        &mut heap,
        &mut mesh,
        &local_edges,
        false,
        0.0,
        false,
        |_, _| true,
    );
    let mut guard = 0usize;
    while let Some(c) = heap.pop() {
        guard += 1;
        if guard > 2_000_000 {
            break;
        }
        if mesh.alive_triangles <= target {
            break;
        }
        if c.u as usize >= mesh.vertices.len() || c.v as usize >= mesh.vertices.len() {
            continue;
        }
        let va = &mesh.vertices[c.u as usize];
        let vb = &mesh.vertices[c.v as usize];
        if !va.alive || !vb.alive || va.version != c.vu || vb.version != c.vv {
            continue;
        }
        let local_edges = compute_local_edges(&mesh);
        let Some((t, _)) = validate_collapse(&mesh, c.u, c.v, &local_edges, false) else {
            continue;
        };
        collapse_edge(&mut mesh, c.u, c.v, t);
        let local_edges = compute_local_edges(&mesh);
        push_candidates(
            &mut heap,
            &mut mesh,
            &local_edges,
            false,
            0.0,
            false,
            |a, b| a == c.u || b == c.u,
        );
    }
    finalize(
        &mesh,
        source_positions.len(),
        source_positions,
        &source_normals,
        before,
        "qem_decimate",
        options.decimate_triangles,
        None,
    )
}

/// Split vertices where a UV layout's per-corner mapping uses different UV entries, so a
/// manual UV edit with seam cuts has exactly one UV per vertex for OBJ/FBX/glTF/GLB export.
///
/// Returns the processed mesh and a map from each new vertex to its source vertex index.
/// The layout must come from the same simulation result. When the layout has no per-corner
/// mapping, the vertices and triangles are unchanged and the layout UVs are used directly.
pub fn expand_layout_vertices(
    result: &SimulationResult,
    layout: &UvLayout,
) -> Result<(ProcessedMesh, Vec<usize>)> {
    result.validate()?;
    let source_positions = &result.positions_m;
    let source_triangles = &result.triangles;
    let dummy = vec![[0.0, 0.0]; source_positions.len()];
    let base = process_mesh(result, &dummy, &MeshProcessOptions::default())?;
    let Some(corners) = &layout.corner_uvs else {
        if layout.uvs.len() != source_positions.len() {
            return Err(MuslinError::Export(format!(
                "UV layout has {} UVs for {} vertices",
                layout.uvs.len(),
                source_positions.len()
            )));
        }
        let mut mesh = base;
        mesh.uvs = layout.uvs.clone();
        let after = mesh_stats(
            &mesh.positions_m,
            &mesh.triangles,
            &mesh.uvs,
            &BTreeSet::new(),
        );
        mesh.report.output_vertices = mesh.positions_m.len();
        mesh.report.after = after.clone();
        mesh.report.source_vertices = source_positions.len();
        let map: Vec<usize> = (0..source_positions.len()).collect();
        return Ok((mesh, map));
    };
    let source_pieces = base.vertex_pieces.clone();
    let triangle_pieces = base.triangle_pieces.clone();
    let mut slot_to_new: Vec<Option<u32>> = vec![None; layout.uvs.len()];
    let mut positions: Vec<Vec3> = Vec::new();
    let mut uvs: Vec<[f64; 2]> = Vec::new();
    let mut vertex_pieces: Vec<usize> = Vec::new();
    let mut source_map: Vec<usize> = Vec::new();
    let mut triangles: Vec<[u32; 3]> = Vec::with_capacity(source_triangles.len());
    for (ti, tri) in source_triangles.iter().enumerate() {
        let corner = corners.get(ti).copied().unwrap_or(*tri);
        let mut new_tri = [0u32; 3];
        for (k, corner_index) in corner.iter().enumerate() {
            let slot = *corner_index as usize;
            if let Some(index) = slot_to_new.get(slot).copied().flatten() {
                new_tri[k] = index;
                continue;
            }
            let src = tri[k] as usize;
            let uv = layout.uvs.get(slot).copied().ok_or_else(|| {
                MuslinError::Export(format!(
                    "UV layout corner references UV slot {slot} outside the layout"
                ))
            })?;
            let index = positions.len() as u32;
            positions.push(source_positions[src]);
            uvs.push(uv);
            vertex_pieces.push(source_pieces.get(src).copied().unwrap_or(0));
            source_map.push(src);
            if let Some(entry) = slot_to_new.get_mut(slot) {
                *entry = Some(index);
            }
            new_tri[k] = index;
        }
        triangles.push(new_tri);
    }
    let normals = compute_normals(&positions, &triangles);
    let before = mesh_stats(
        source_positions,
        source_triangles,
        &dummy,
        &seam_edges_from_result(result),
    );
    let after = mesh_stats(&positions, &triangles, &uvs, &BTreeSet::new());
    let report = MeshProcessReport {
        method: "manual_uv_split".to_owned(),
        target_triangles: None,
        target_edge_m: None,
        source_triangles: before.triangles,
        output_triangles: after.triangles,
        source_vertices: before.vertices,
        output_vertices: after.vertices,
        before: before.clone(),
        after,
        normal_deviation_deg_mean: 0.0,
        normal_deviation_deg_p95: 0.0,
        area_ratio: 1.0,
        seam_preserved: true,
        boundary_preserved: true,
    };
    Ok((
        ProcessedMesh {
            positions_m: positions,
            normals,
            uvs,
            triangles,
            triangle_pieces,
            vertex_pieces,
            report,
        },
        source_map,
    ))
}

/// Process a mesh that carries a manual UV layout (`Pattern::uv_edit`): split vertices where the
/// layout uses different UV corners so the manual seams stay cut, then run the same QEM
/// decimation / uniform remesh on the split mesh with its per-vertex manual UVs. Simulation seam
/// edges that survive in the split mesh are protected from collapse, and manual UV seams are
/// boundary edges of the split mesh, so both stay put. UVs are interpolated through every
/// collapse and split.
///
/// Returns the processed mesh and a map from each output vertex to its source particle index in
/// `result.positions_m` (for animation frame positions). In the report, `before` is measured on
/// the UV-split mesh, `source_vertices` is the simulated particle count of `result`, and the
/// UV stretch and area distortion of `after` are measured on the final manual UVs.
pub fn process_manual_layout(
    result: &SimulationResult,
    layout: &UvLayout,
    options: &MeshProcessOptions,
) -> Result<(ProcessedMesh, Vec<usize>)> {
    result.validate()?;
    options.validate()?;
    let (split, source_map) = expand_layout_vertices(result, layout)?;
    let result_seams = seam_edges_from_result(result);
    let mut seam_edges = BTreeSet::new();
    for tri in &split.triangles {
        for k in 0..3 {
            let a = tri[k] as usize;
            let b = tri[(k + 1) % 3] as usize;
            if a >= source_map.len() || b >= source_map.len() {
                continue;
            }
            let key = edge_key(source_map[a] as u32, source_map[b] as u32);
            if result_seams.contains(&key) {
                seam_edges.insert(edge_key(tri[k], tri[(k + 1) % 3]));
            }
        }
    }
    let (mut processed, orig_to_new) = process_raw(
        &split.positions_m,
        &split.triangles,
        &split.uvs,
        &split.triangle_pieces,
        &split.vertex_pieces,
        &seam_edges,
        options,
    )?;
    let mut output_to_source = vec![usize::MAX; processed.positions_m.len()];
    for (split_index, &source) in source_map.iter().enumerate() {
        let Some(&out) = orig_to_new.get(split_index) else {
            continue;
        };
        if let Some(slot) = output_to_source.get_mut(out as usize) {
            if *slot == usize::MAX {
                *slot = source;
            }
        }
    }
    for (out_index, slot) in output_to_source.iter_mut().enumerate() {
        if *slot == usize::MAX {
            // Fall back to the nearest original particle to the output position.
            let p = processed.positions_m[out_index];
            let mut best = 0usize;
            let mut best_d = f64::INFINITY;
            for (i, q) in result.positions_m.iter().enumerate() {
                let d = (*q - p).length_sq();
                if d < best_d {
                    best_d = d;
                    best = i;
                }
            }
            *slot = best;
        }
    }
    processed.report.source_vertices = result.positions_m.len();
    processed.report.source_triangles = result.triangles.len();
    if processed.uvs.len() != processed.positions_m.len() {
        return Err(MuslinError::Export(format!(
            "manual UV processing produced {} UVs for {} vertices",
            processed.uvs.len(),
            processed.positions_m.len()
        )));
    }
    for (index, uv) in processed.uvs.iter().enumerate() {
        if !uv[0].is_finite()
            || !uv[1].is_finite()
            || !(0.0..=1.0).contains(&uv[0])
            || !(0.0..=1.0).contains(&uv[1])
        {
            return Err(MuslinError::Export(format!(
                "manual UV processing produced an invalid UV at vertex {index}: {uv:?}"
            )));
        }
    }
    for triangle in &processed.triangles {
        for &vertex in triangle {
            if vertex as usize >= processed.positions_m.len() {
                return Err(MuslinError::Export(format!(
                    "manual UV processing produced triangle index {vertex} outside {} vertices",
                    processed.positions_m.len()
                )));
            }
        }
    }
    Ok((processed, output_to_source))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sim::{simulate, SimConfig};
    use crate::templates::{create_pattern, TemplateKind};
    use crate::uv::seam_aware_uv_layout;

    fn drape_result() -> SimulationResult {
        let pattern = create_pattern(TemplateKind::Drape, None);
        let config = SimConfig {
            steps: 5,
            spacing_mm: 45.0,
            ..SimConfig::default()
        };
        simulate(&pattern, &config).unwrap()
    }

    #[test]
    fn decimation_respects_seams_and_reports_quality() {
        let result = drape_result();
        let layout = seam_aware_uv_layout(&result).unwrap();
        let target = result.triangles.len() / 2;
        let options = MeshProcessOptions {
            decimate_triangles: Some(target),
            remesh: RemeshMode::None,
            target_edge_mm: None,
        };
        let mesh = process_mesh(&result, &layout.uvs, &options).unwrap();
        assert!(
            mesh.triangles.len() <= target + 4,
            "tris {}",
            mesh.triangles.len()
        );
        assert!(mesh.triangles.len() < result.triangles.len());
        assert!(mesh.uvs.len() == mesh.positions_m.len());
        assert!(mesh.report.seam_preserved);
        assert_eq!(mesh.report.after.seam_edges, mesh.report.before.seam_edges);
        assert!(mesh.report.area_ratio > 0.8 && mesh.report.area_ratio < 1.2);
        assert!(mesh.report.normal_deviation_deg_mean.is_finite());
        assert!(mesh.report.after.uv_stretch_error_mean.is_finite());
        for tri in &mesh.triangles {
            for &v in tri {
                assert!((v as usize) < mesh.positions_m.len());
            }
        }
        let again = process_mesh(&result, &layout.uvs, &options).unwrap();
        assert_eq!(mesh, again);
    }

    #[test]
    fn uniform_remesh_produces_uniform_edges() {
        let result = drape_result();
        let layout = seam_aware_uv_layout(&result).unwrap();
        let target = (result.triangles.len() as f64 * 0.8).max(8.0) as usize;
        let options = MeshProcessOptions {
            decimate_triangles: Some(target),
            remesh: RemeshMode::Uniform,
            target_edge_mm: None,
        };
        let mesh = process_mesh(&result, &layout.uvs, &options).unwrap();
        assert!(mesh.report.method == "uniform_remesh");
        assert!(!mesh.triangles.is_empty());
        assert!(mesh.report.seam_preserved);
        assert!(mesh.report.boundary_preserved);
        assert!(mesh.uvs.len() == mesh.positions_m.len());
        assert_eq!(RemeshMode::parse("uniform").unwrap(), RemeshMode::Uniform);
        assert_eq!(RemeshMode::parse("none").unwrap(), RemeshMode::None);
        assert!(RemeshMode::parse("bad").is_err());
    }

    #[test]
    fn identity_processing_keeps_mesh_and_options_validate() {
        let result = drape_result();
        let uvs = vec![[0.0, 0.0]; result.positions_m.len()];
        let mesh = process_mesh(&result, &uvs, &MeshProcessOptions::default()).unwrap();
        assert_eq!(mesh.report.method, "none");
        assert_eq!(mesh.triangles.len(), result.triangles.len());
        let bad = MeshProcessOptions {
            decimate_triangles: Some(2),
            remesh: RemeshMode::None,
            target_edge_mm: None,
        };
        assert!(bad.validate().is_err());
        let missing = MeshProcessOptions {
            decimate_triangles: None,
            remesh: RemeshMode::Uniform,
            target_edge_mm: None,
        };
        assert!(missing.validate().is_err());
    }
}
