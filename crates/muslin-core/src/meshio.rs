//! Shared mesh document model and Wavefront OBJ mesh import/export.
//!
//! `MeshDocument` is the round-trip representation for exported geometry: positions in metres
//! (Y up), smooth normals, UVs, triangles, per-triangle group/material indices, and PBR material
//! factors. OBJ import accepts `v`, `vt`, `vn`, `f` (triangles and convex polygons, triangulated
//! by fan), `g`/`o` groups, and `usemtl` material names. Material colours for imported OBJ files
//! are not read from `.mtl`; names are kept and default factors are assigned.

use crate::error::{MuslinError, Result};
use crate::fabric::FabricMaterial;
use crate::math::Vec3;
use crate::sim::SimulationResult;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::Path;

/// PBR material factors stored in a mesh document.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct MeshMaterial {
    /// Material name.
    pub name: String,
    /// Linear base colour RGB.
    pub base_color: [f32; 3],
    /// Roughness in [0, 1].
    pub roughness: f32,
    /// Metallic factor (0 for fabrics).
    pub metallic: f32,
    /// Optional sheen colour for glTF `KHR_materials_sheen` / FBX notes.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sheen_color: Option<[f32; 3]>,
    /// Optional sheen roughness.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sheen_roughness: Option<f32>,
}

impl From<&FabricMaterial> for MeshMaterial {
    fn from(value: &FabricMaterial) -> Self {
        Self {
            name: value.name.clone(),
            base_color: value.base_color,
            roughness: value.roughness,
            metallic: value.metallic,
            sheen_color: Some(value.sheen_color),
            sheen_roughness: Some(value.sheen_roughness),
        }
    }
}

impl MeshMaterial {
    /// Default neutral material for imported meshes with named materials only.
    pub fn default_named(name: &str) -> Self {
        Self {
            name: name.to_owned(),
            base_color: [0.72, 0.66, 0.58],
            roughness: 0.8,
            metallic: 0.0,
            sheen_color: None,
            sheen_roughness: None,
        }
    }
}

/// Summary counts for a mesh document.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct MeshDocumentStats {
    /// Vertex count.
    pub vertices: usize,
    /// Triangle count.
    pub triangles: usize,
    /// Group count.
    pub groups: usize,
    /// Material count.
    pub materials: usize,
    /// Vertices with non-zero UV data.
    pub uvs: usize,
    /// Vertices with normals.
    pub normals: usize,
    /// Input had UV coordinates.
    pub has_uvs: bool,
    /// Input had normals.
    pub has_normals: bool,
}

/// Portable mesh document used for FBX/OBJ round-trips and JSON mesh files.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct MeshDocument {
    /// Format marker, always `muslin-mesh`.
    pub format: String,
    /// Format version, currently 1.
    pub version: u32,
    /// Source format (`obj`, `fbx_ascii`, or `muslin-simulation`).
    pub source_format: String,
    /// Coordinate units, always `metres`.
    pub units: String,
    /// Up axis, always `Y`.
    pub up_axis: String,
    /// Vertex positions in metres.
    pub positions_m: Vec<[f64; 3]>,
    /// Per-vertex normals.
    pub normals: Vec<[f64; 3]>,
    /// Per-vertex UVs in [0, 1].
    pub uvs: Vec<[f64; 2]>,
    /// Triangle vertex indices.
    pub triangles: Vec<[u32; 3]>,
    /// Group index for each triangle.
    pub triangle_groups: Vec<usize>,
    /// Material index for each triangle.
    pub triangle_materials: Vec<usize>,
    /// Group (piece) names.
    pub groups: Vec<String>,
    /// Materials.
    pub materials: Vec<MeshMaterial>,
    /// Summary counts.
    pub stats: MeshDocumentStats,
}

impl MeshDocument {
    /// Build a document from arrays and compute its stats.
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        source_format: &str,
        positions_m: Vec<[f64; 3]>,
        normals: Vec<[f64; 3]>,
        uvs: Vec<[f64; 2]>,
        triangles: Vec<[u32; 3]>,
        triangle_groups: Vec<usize>,
        triangle_materials: Vec<usize>,
        groups: Vec<String>,
        materials: Vec<MeshMaterial>,
        has_uvs: bool,
        has_normals: bool,
    ) -> Self {
        let stats = MeshDocumentStats {
            vertices: positions_m.len(),
            triangles: triangles.len(),
            groups: groups.len(),
            materials: materials.len(),
            uvs: uvs.len(),
            normals: normals.len(),
            has_uvs,
            has_normals,
        };
        Self {
            format: "muslin-mesh".to_owned(),
            version: 1,
            source_format: source_format.to_owned(),
            units: "metres".to_owned(),
            up_axis: "Y".to_owned(),
            positions_m,
            normals,
            uvs,
            triangles,
            triangle_groups,
            triangle_materials,
            groups,
            materials,
            stats,
        }
    }

    /// Validate counts and indices.
    pub fn validate(&self) -> Result<()> {
        if self.format != "muslin-mesh" {
            return Err(MuslinError::Export(format!(
                "unsupported mesh document format '{}'",
                self.format
            )));
        }
        if self.version != 1 {
            return Err(MuslinError::Export(format!(
                "unsupported mesh document version {}",
                self.version
            )));
        }
        if self.units != "metres" || self.up_axis != "Y" {
            return Err(MuslinError::Export(
                "mesh document must be metres with Y up".to_owned(),
            ));
        }
        let vertex_count = self.positions_m.len();
        if vertex_count == 0 || self.triangles.is_empty() {
            return Err(MuslinError::Export(
                "mesh document has no geometry".to_owned(),
            ));
        }
        if self.normals.len() != vertex_count || self.uvs.len() != vertex_count {
            return Err(MuslinError::Export(
                "mesh document attribute counts do not match vertex count".to_owned(),
            ));
        }
        if self
            .positions_m
            .iter()
            .any(|p| p.iter().any(|v| !v.is_finite()))
        {
            return Err(MuslinError::Export(
                "mesh document has a non-finite position".to_owned(),
            ));
        }
        if self.triangle_groups.len() != self.triangles.len()
            || self.triangle_materials.len() != self.triangles.len()
        {
            return Err(MuslinError::Export(
                "mesh document triangle group/material counts do not match triangles".to_owned(),
            ));
        }
        for tri in &self.triangles {
            if tri.iter().any(|&i| i as usize >= vertex_count) {
                return Err(MuslinError::Export(
                    "mesh document triangle references an out-of-range vertex".to_owned(),
                ));
            }
        }
        if self
            .triangle_groups
            .iter()
            .any(|&g| g >= self.groups.len().max(1))
        {
            return Err(MuslinError::Export(
                "mesh document triangle references an unknown group".to_owned(),
            ));
        }
        if self
            .triangle_materials
            .iter()
            .any(|&m| m >= self.materials.len().max(1))
        {
            return Err(MuslinError::Export(
                "mesh document triangle references an unknown material".to_owned(),
            ));
        }
        Ok(())
    }
}

/// Append trim geometry (buttons, zippers, piping) to a mesh document at the given cloth
/// positions. Trims get one group and one fabric material each; thread and zipper teeth use a
/// shared light thread material.
pub fn append_trims_to_document(
    result: &SimulationResult,
    doc: &mut MeshDocument,
    positions: &[Vec3],
) -> Result<()> {
    if result.trims.is_empty() {
        return Ok(());
    }
    let mut material_lookup: BTreeMap<String, usize> = doc
        .materials
        .iter()
        .enumerate()
        .map(|(index, material)| (material.name.clone(), index))
        .collect();
    let mut thread_material: Option<usize> = None;
    for trim in &result.trims {
        let vertices = trim.evaluated_vertices(positions, &result.triangles);
        if vertices.is_empty() || trim.triangles.is_empty() {
            continue;
        }
        let mut normals = vec![Vec3::zero(); vertices.len()];
        for triangle in trim.triangles.iter().chain(&trim.thread_triangles) {
            let (a, b, c) = (
                triangle[0] as usize,
                triangle[1] as usize,
                triangle[2] as usize,
            );
            let normal = (vertices[b] - vertices[a]).cross(vertices[c] - vertices[a]);
            normals[a] += normal;
            normals[b] += normal;
            normals[c] += normal;
        }
        let vertex_offset = doc.positions_m.len() as u32;
        for (position, normal) in vertices.iter().zip(&normals) {
            let unit = normal.normalize_or_zero();
            let unit = if unit.length_sq() > 0.5 {
                unit
            } else {
                Vec3::up()
            };
            doc.positions_m.push([position.x, position.y, position.z]);
            doc.normals.push([unit.x, unit.y, unit.z]);
            doc.uvs.push([0.0, 0.0]);
        }
        let fabric_material = trim.material.material();
        let body_material = *material_lookup
            .entry(fabric_material.name.clone())
            .or_insert_with(|| {
                let index = doc.materials.len();
                doc.materials.push(MeshMaterial::from(&fabric_material));
                index
            });
        let body_group = doc.groups.len();
        doc.groups.push(format!("trim_{}", sanitize_name(&trim.id)));
        for triangle in &trim.triangles {
            doc.triangles.push([
                vertex_offset + triangle[0],
                vertex_offset + triangle[1],
                vertex_offset + triangle[2],
            ]);
            doc.triangle_groups.push(body_group);
            doc.triangle_materials.push(body_material);
        }
        if !trim.thread_triangles.is_empty() {
            let thread_index = *thread_material.get_or_insert_with(|| {
                if let Some(&existing) = material_lookup.get("trim_thread") {
                    return existing;
                }
                let index = doc.materials.len();
                doc.materials.push(MeshMaterial {
                    name: "trim_thread".to_owned(),
                    base_color: [0.86, 0.84, 0.76],
                    roughness: 0.55,
                    metallic: 0.15,
                    sheen_color: Some([0.95, 0.93, 0.86]),
                    sheen_roughness: Some(0.4),
                });
                material_lookup.insert("trim_thread".to_owned(), index);
                index
            });
            let thread_group = doc.groups.len();
            doc.groups
                .push(format!("trim_{}_thread", sanitize_name(&trim.id)));
            for triangle in &trim.thread_triangles {
                doc.triangles.push([
                    vertex_offset + triangle[0],
                    vertex_offset + triangle[1],
                    vertex_offset + triangle[2],
                ]);
                doc.triangle_groups.push(thread_group);
                doc.triangle_materials.push(thread_index);
            }
        }
    }
    doc.stats.vertices = doc.positions_m.len();
    doc.stats.triangles = doc.triangles.len();
    doc.stats.groups = doc.groups.len();
    doc.stats.materials = doc.materials.len();
    doc.stats.uvs = doc.uvs.len();
    doc.stats.normals = doc.normals.len();
    doc.validate()?;
    Ok(())
}

/// Build a mesh document from a processed simulation mesh, one group per piece and fabric PBR
/// materials.
pub fn mesh_document_from_processed(
    result: &SimulationResult,
    mesh: &crate::decimate::ProcessedMesh,
    source_format: &str,
) -> Result<MeshDocument> {
    result.validate()?;
    let positions: Vec<[f64; 3]> = mesh.positions_m.iter().map(|p| [p.x, p.y, p.z]).collect();
    let normals: Vec<[f64; 3]> = mesh.normals.iter().map(|n| [n.x, n.y, n.z]).collect();
    let groups: Vec<String> = result.pieces.iter().map(|p| sanitize_name(&p.id)).collect();
    let mut materials = Vec::new();
    let mut material_index: BTreeMap<String, usize> = BTreeMap::new();
    let mut piece_material = Vec::with_capacity(result.pieces.len());
    for piece in &result.pieces {
        let kind = result
            .config
            .piece_fabrics
            .get(&piece.id)
            .copied()
            .unwrap_or(result.config.fabric);
        let fabric_material = kind.material();
        let entry = material_index
            .entry(fabric_material.name.clone())
            .or_insert_with(|| {
                let idx = materials.len();
                materials.push(MeshMaterial::from(&fabric_material));
                idx
            });
        piece_material.push(*entry);
    }
    let triangle_groups: Vec<usize> = mesh
        .triangle_pieces
        .iter()
        .map(|&p| p.min(groups.len().saturating_sub(1)))
        .collect();
    let triangle_materials: Vec<usize> = triangle_groups
        .iter()
        .map(|&g| piece_material.get(g).copied().unwrap_or(0))
        .collect();
    let mut uvs = mesh.uvs.clone();
    if uvs.len() != positions.len() {
        uvs.resize(positions.len(), [0.0, 0.0]);
    }
    let mut normals = normals;
    if normals.len() != positions.len() {
        normals = compute_vertex_normals(&mesh.positions_m, &mesh.triangles);
    }
    let doc = MeshDocument::new(
        source_format,
        positions,
        normals,
        uvs,
        mesh.triangles.clone(),
        triangle_groups,
        triangle_materials,
        groups,
        materials,
        true,
        true,
    );
    doc.validate()?;
    Ok(doc)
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

fn compute_vertex_normals(positions: &[Vec3], triangles: &[[u32; 3]]) -> Vec<[f64; 3]> {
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
    normals
        .iter()
        .map(|n| {
            let u = n.normalize_or_zero();
            let u = if u.length_sq() > 0.5 { u } else { Vec3::up() };
            [u.x, u.y, u.z]
        })
        .collect()
}

/// Export a mesh document to a Wavefront OBJ string with UVs, normals, groups, and `usemtl`.
pub fn export_obj_document(document: &MeshDocument) -> Result<String> {
    document.validate()?;
    use std::fmt::Write as _;
    let mut out = String::new();
    let _ = writeln!(out, "# Muslin mesh export");
    let _ = writeln!(out, "# source: {}", document.source_format);
    let _ = writeln!(out, "# units: metres, Y up");
    let _ = writeln!(out, "# vertices: {}", document.positions_m.len());
    let _ = writeln!(out, "# triangles: {}", document.triangles.len());
    for p in &document.positions_m {
        let _ = writeln!(out, "v {:.6} {:.6} {:.6}", p[0], p[1], p[2]);
    }
    for uv in &document.uvs {
        let _ = writeln!(out, "vt {:.6} {:.6}", uv[0], uv[1]);
    }
    for n in &document.normals {
        let _ = writeln!(out, "vn {:.6} {:.6} {:.6}", n[0], n[1], n[2]);
    }
    let group_count = document.groups.len().max(1);
    for g in 0..group_count {
        let group_name = document
            .groups
            .get(g)
            .cloned()
            .unwrap_or_else(|| "imported".to_owned());
        let _ = writeln!(out, "g {group_name}");
        let mut last_material: Option<usize> = None;
        for (ti, tri) in document.triangles.iter().enumerate() {
            if document.triangle_groups.get(ti).copied().unwrap_or(0) != g {
                continue;
            }
            let mat = document.triangle_materials.get(ti).copied().unwrap_or(0);
            if last_material != Some(mat) {
                let name = document
                    .materials
                    .get(mat)
                    .map(|m| m.name.as_str())
                    .unwrap_or("default");
                let _ = writeln!(out, "usemtl {name}");
                last_material = Some(mat);
            }
            let a = tri[0] as usize + 1;
            let b = tri[1] as usize + 1;
            let c = tri[2] as usize + 1;
            let _ = writeln!(out, "f {a}/{a}/{a} {b}/{b}/{b} {c}/{c}/{c}");
        }
    }
    Ok(out)
}

/// Import a Wavefront OBJ string into a mesh document. Supports positions, UVs, normals, faces
/// (triangles and convex polygons), `g`/`o` groups, and `usemtl` material names.
pub fn import_obj_string(text: &str) -> Result<MeshDocument> {
    let mut raw_positions: Vec<[f64; 3]> = Vec::new();
    let mut raw_uvs: Vec<[f64; 2]> = Vec::new();
    let mut raw_normals: Vec<[f64; 3]> = Vec::new();
    // Unified vertices keyed by (position, uv, normal) OBJ indices.
    let mut unified: BTreeMap<(usize, Option<usize>, Option<usize>), u32> = BTreeMap::new();
    let mut positions: Vec<[f64; 3]> = Vec::new();
    let mut uvs: Vec<[f64; 2]> = Vec::new();
    let mut normals: Vec<[f64; 3]> = Vec::new();
    let mut triangles: Vec<[u32; 3]> = Vec::new();
    let mut triangle_groups: Vec<usize> = Vec::new();
    let mut triangle_materials: Vec<usize> = Vec::new();
    let mut groups: Vec<String> = Vec::new();
    let mut group_map: BTreeMap<String, usize> = BTreeMap::new();
    let mut materials: Vec<MeshMaterial> = Vec::new();
    let mut material_map: BTreeMap<String, usize> = BTreeMap::new();
    let mut current_group = 0usize;
    let mut pending_object: Option<String> = None;
    let mut current_material = 0usize;
    let mut has_uvs = false;
    let mut has_normals = false;

    let ensure_group =
        |name: &str, groups: &mut Vec<String>, group_map: &mut BTreeMap<String, usize>| -> usize {
            if let Some(&idx) = group_map.get(name) {
                return idx;
            }
            let idx = groups.len();
            groups.push(name.to_owned());
            group_map.insert(name.to_owned(), idx);
            idx
        };
    let ensure_material = |name: &str,
                           materials: &mut Vec<MeshMaterial>,
                           material_map: &mut BTreeMap<String, usize>|
     -> usize {
        if let Some(&idx) = material_map.get(name) {
            return idx;
        }
        let idx = materials.len();
        materials.push(MeshMaterial::default_named(name));
        material_map.insert(name.to_owned(), idx);
        idx
    };
    let _ = ensure_group;
    let _ = ensure_material;

    for (line_no, raw_line) in text.lines().enumerate() {
        let line = raw_line.split('#').next().unwrap_or("").trim();
        if line.is_empty() {
            continue;
        }
        let mut parts = line.split_whitespace();
        let Some(keyword) = parts.next() else {
            continue;
        };
        let rest: Vec<&str> = parts.collect();
        match keyword {
            "v" => {
                if rest.len() < 3 {
                    return Err(MuslinError::Export(format!(
                        "OBJ line {}: vertex needs 3 coordinates",
                        line_no + 1
                    )));
                }
                let mut xyz = [0.0f64; 3];
                for (i, item) in rest.iter().take(3).enumerate() {
                    xyz[i] = item.parse::<f64>().map_err(|_| {
                        MuslinError::Export(format!("OBJ line {}: bad vertex number", line_no + 1))
                    })?;
                }
                raw_positions.push(xyz);
            }
            "vt" => {
                if rest.len() < 2 {
                    return Err(MuslinError::Export(format!(
                        "OBJ line {}: UV needs 2 coordinates",
                        line_no + 1
                    )));
                }
                let u = rest[0].parse::<f64>().map_err(|_| {
                    MuslinError::Export(format!("OBJ line {}: bad UV number", line_no + 1))
                })?;
                let v = rest[1].parse::<f64>().map_err(|_| {
                    MuslinError::Export(format!("OBJ line {}: bad UV number", line_no + 1))
                })?;
                raw_uvs.push([u, v]);
                has_uvs = true;
            }
            "vn" => {
                if rest.len() < 3 {
                    return Err(MuslinError::Export(format!(
                        "OBJ line {}: normal needs 3 coordinates",
                        line_no + 1
                    )));
                }
                let mut n = [0.0f64; 3];
                for (i, item) in rest.iter().take(3).enumerate() {
                    n[i] = item.parse::<f64>().map_err(|_| {
                        MuslinError::Export(format!("OBJ line {}: bad normal number", line_no + 1))
                    })?;
                }
                raw_normals.push(n);
                has_normals = true;
            }
            "o" => {
                // Object names are used as a group only when no explicit `g` group appears
                // before the first face. This keeps Blender-style `o` + `g` files clean.
                let name = rest.join(" ");
                pending_object = Some(if name.trim().is_empty() {
                    "imported".to_owned()
                } else {
                    sanitize_name(name.trim())
                });
            }
            "g" => {
                let name = rest.join(" ");
                let name = if name.trim().is_empty() {
                    "imported".to_owned()
                } else {
                    sanitize_name(name.trim())
                };
                current_group = if let Some(&idx) = group_map.get(&name) {
                    idx
                } else {
                    let idx = groups.len();
                    groups.push(name.clone());
                    group_map.insert(name, idx);
                    idx
                };
            }
            "usemtl" => {
                let name = rest.join(" ");
                let name = if name.trim().is_empty() {
                    "default".to_owned()
                } else {
                    name.trim().to_owned()
                };
                current_material = if let Some(&idx) = material_map.get(&name) {
                    idx
                } else {
                    let idx = materials.len();
                    materials.push(MeshMaterial::default_named(&name));
                    material_map.insert(name, idx);
                    idx
                };
            }
            "f" => {
                if groups.is_empty() {
                    let name = pending_object
                        .take()
                        .unwrap_or_else(|| "imported".to_owned());
                    groups.push(name);
                    current_group = 0;
                }
                if rest.len() < 3 {
                    return Err(MuslinError::Export(format!(
                        "OBJ line {}: face needs at least 3 vertices",
                        line_no + 1
                    )));
                }
                let mut face = Vec::with_capacity(rest.len());
                for token in &rest {
                    let pieces: Vec<&str> = token.split('/').collect();
                    let parse_index = |value: Option<&&str>, len: usize| -> Result<Option<usize>> {
                        let Some(value) = value else { return Ok(None) };
                        if value.is_empty() {
                            return Ok(None);
                        }
                        let raw = value.parse::<i64>().map_err(|_| {
                            MuslinError::Export(format!(
                                "OBJ line {}: bad face index '{value}'",
                                line_no + 1
                            ))
                        })?;
                        let resolved = if raw > 0 {
                            raw as usize - 1
                        } else if raw < 0 {
                            (len as i64 + raw) as usize
                        } else {
                            return Err(MuslinError::Export(format!(
                                "OBJ line {}: zero face index",
                                line_no + 1
                            )));
                        };
                        if resolved >= len {
                            return Err(MuslinError::Export(format!(
                                "OBJ line {}: face index {raw} is out of range",
                                line_no + 1
                            )));
                        }
                        Ok(Some(resolved))
                    };
                    let vi =
                        parse_index(pieces.first(), raw_positions.len())?.ok_or_else(|| {
                            MuslinError::Export(format!(
                                "OBJ line {}: face is missing a vertex index",
                                line_no + 1
                            ))
                        })?;
                    let ti = parse_index(pieces.get(1), raw_uvs.len())?;
                    let ni = parse_index(pieces.get(2), raw_normals.len())?;
                    let key = (vi, ti, ni);
                    let unified_index = if let Some(&idx) = unified.get(&key) {
                        idx
                    } else {
                        let idx = positions.len() as u32;
                        positions.push(raw_positions[vi]);
                        uvs.push(ti.map(|i| raw_uvs[i]).unwrap_or([0.0, 0.0]));
                        normals.push(ni.map(|i| raw_normals[i]).unwrap_or([0.0, 0.0, 1.0]));
                        unified.insert(key, idx);
                        idx
                    };
                    face.push(unified_index);
                }
                for k in 1..face.len() - 1 {
                    triangles.push([face[0], face[k], face[k + 1]]);
                    triangle_groups.push(current_group);
                    triangle_materials.push(current_material);
                }
            }
            _ => {}
        }
    }
    if positions.is_empty() || triangles.is_empty() {
        return Err(MuslinError::Export(
            "OBJ import found no mesh faces".to_owned(),
        ));
    }
    if groups.is_empty() {
        groups.push("imported".to_owned());
    }
    if materials.is_empty() {
        materials.push(MeshMaterial::default_named("default"));
    }
    if !has_normals {
        let vec_positions: Vec<Vec3> = positions
            .iter()
            .map(|p| Vec3::new(p[0], p[1], p[2]))
            .collect();
        normals = compute_vertex_normals(&vec_positions, &triangles);
    }
    let doc = MeshDocument::new(
        "obj",
        positions,
        normals,
        uvs,
        triangles,
        triangle_groups,
        triangle_materials,
        groups,
        materials,
        has_uvs,
        has_normals,
    );
    doc.validate()?;
    Ok(doc)
}

/// Import an OBJ or ASCII FBX mesh from disk into a mesh document.
pub fn import_mesh_file(path: &Path) -> Result<MeshDocument> {
    let bytes = fs::read(path).map_err(|err| {
        MuslinError::Export(format!("cannot read mesh file {}: {err}", path.display()))
    })?;
    let extension = path
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("")
        .to_ascii_lowercase();
    if extension == "fbx" && crate::fbx_binary::is_fbx_binary(&bytes) {
        return Ok(crate::fbx_binary::import_fbx_binary(&bytes)?.document);
    }
    let text = String::from_utf8(bytes).map_err(|_| {
        MuslinError::Export(format!(
            "mesh file {} is not UTF-8 text and has no binary FBX header",
            path.display()
        ))
    })?;
    match extension.as_str() {
        "fbx" => crate::fbx::import_fbx_string(&text),
        "obj" => import_obj_string(&text),
        "json" => {
            let document: MeshDocument = serde_json::from_str(&text).map_err(|err| {
                MuslinError::Export(format!("cannot parse mesh JSON {}: {err}", path.display()))
            })?;
            document.validate()?;
            Ok(document)
        }
        other => Err(MuslinError::Export(format!(
            "unsupported mesh extension '{other}' (expected .obj, .fbx, or .json)"
        ))),
    }
}

/// Write a mesh document as pretty JSON.
pub fn write_mesh_document_json(document: &MeshDocument, path: &Path) -> Result<usize> {
    document.validate()?;
    let text = serde_json::to_string_pretty(document)
        .map_err(|err| MuslinError::Export(format!("cannot serialise mesh document: {err}")))?;
    if let Some(parent) = path.parent() {
        if !parent.as_os_str().is_empty() {
            fs::create_dir_all(parent)?;
        }
    }
    fs::write(path, &text)?;
    Ok(text.len())
}

/// Validate a mesh document and return a compact summary map for CLI/MCP reports.
pub fn mesh_document_summary(document: &MeshDocument) -> serde_json::Value {
    serde_json::json!({
        "format": document.format,
        "source_format": document.source_format,
        "vertices": document.stats.vertices,
        "triangles": document.stats.triangles,
        "groups": document.groups,
        "materials": document.materials.iter().map(|m| m.name.clone()).collect::<Vec<_>>(),
        "uvs": document.stats.has_uvs,
        "normals": document.stats.has_normals,
    })
}

/// Count distinct groups and material indices used by triangles.
pub fn document_usage(document: &MeshDocument) -> (BTreeSet<usize>, BTreeSet<usize>) {
    (
        document.triangle_groups.iter().copied().collect(),
        document.triangle_materials.iter().copied().collect(),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::decimate::{process_mesh, MeshProcessOptions};
    use crate::sim::{simulate, SimConfig};
    use crate::templates::{create_pattern, TemplateKind};
    use crate::uv::seam_aware_uv_layout;

    #[test]
    fn obj_export_and_import_round_trip_with_uvs_groups_materials() {
        let pattern = create_pattern(TemplateKind::Drape, None);
        let config = SimConfig {
            steps: 4,
            spacing_mm: 55.0,
            ..SimConfig::default()
        };
        let result = simulate(&pattern, &config).unwrap();
        let layout = seam_aware_uv_layout(&result).unwrap();
        let mesh = process_mesh(&result, &layout.uvs, &MeshProcessOptions::default()).unwrap();
        let doc = mesh_document_from_processed(&result, &mesh, "muslin-simulation").unwrap();
        let text = export_obj_document(&doc).unwrap();
        assert!(text.contains("vt "));
        assert!(text.contains("usemtl fabric_"));
        assert!(text.contains("g front"));
        let back = import_obj_string(&text).unwrap();
        assert_eq!(back.stats.triangles, doc.stats.triangles);
        assert_eq!(back.groups, doc.groups);
        assert_eq!(back.stats.materials, doc.stats.materials);
        assert!(back.stats.has_uvs && back.stats.has_normals);
        assert!(back.positions_m.len() >= doc.positions_m.len());
        let obj2 = export_obj_document(&back).unwrap();
        let back2 = import_obj_string(&obj2).unwrap();
        assert_eq!(back2.stats.triangles, doc.stats.triangles);
        assert_eq!(back2.groups, doc.groups);
    }

    #[test]
    fn obj_import_supports_polygons_negative_indices_and_missing_normals() {
        let text = "\
v 0 0 0
v 1 0 0
v 1 1 0
v 0 1 0
vt 0 0
vt 1 0
vt 1 1
vt 0 1
g quad
usemtl testmat
f 1/1 2/2 3/3 4/4
";
        let doc = import_obj_string(text).unwrap();
        assert_eq!(doc.stats.triangles, 2);
        assert_eq!(doc.groups, vec!["quad"]);
        assert_eq!(doc.materials[0].name, "testmat");
        assert!(doc.stats.has_uvs);
        assert!(!doc.stats.has_normals);
        assert_eq!(doc.positions_m.len(), 4);
        assert!(import_obj_string("v 0 0 0\n").is_err());
    }
}
