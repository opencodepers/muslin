//! ASCII FBX 7.4 writer and reader for mesh documents.
//!
//! Supported subset: ASCII FBX 7.4 project text with `GlobalSettings`, one `Geometry` + `Model`
//! per piece (so each piece is a group/object), polygon vertex and index arrays, per-polygon-vertex
//! normals, UV coordinates with `IndexToDirect` (or direct) mapping, and Lambert material factors
//! (`DiffuseColor`). Coordinates are written in metres with `UnitScaleFactor = 100` (FBX default
//! unit is centimetres); the reader converts using `coordinate * UnitScaleFactor / 100`.
//!
//! Not supported: binary FBX, animation/takes, skinning/skeleton, blend shapes, cameras, lights,
//! textures/embedded media, constraints, n-gons with holes, or FBX 6.x/7.3 and older. The reader
//! targets the Muslin ASCII subset and common ASCII mesh blocks from the same layout; it is not a
//! general FBX SDK replacement.

use crate::error::{MuslinError, Result};
use crate::meshio::{MeshDocument, MeshMaterial};
use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;
use std::fs;
use std::path::Path;

/// Export a mesh document as an ASCII FBX 7.4 string. `muslin_version` is written into the
/// header creator field.
pub fn export_fbx_string(document: &MeshDocument, muslin_version: &str) -> Result<String> {
    document.validate()?;
    let mut out = String::new();
    let _ = writeln!(out, "; FBX 7.4.0 project file");
    let _ = writeln!(out, "; Created by Muslin {muslin_version}");
    let _ = writeln!(out, "FBXHeaderExtension:  {{");
    let _ = writeln!(out, "    FBXHeaderVersion: 1003");
    let _ = writeln!(out, "    FBXVersion: 7400");
    let _ = writeln!(
        out,
        "    Creator: \"Muslin {muslin_version} ASCII FBX exporter\""
    );
    let _ = writeln!(out, "}}");
    let _ = writeln!(out, "GlobalSettings:  {{");
    let _ = writeln!(out, "    Version: 1000");
    let _ = writeln!(out, "    Properties70:  {{");
    let _ = writeln!(out, "        P: \"UpAxis\", \"int\", \"Integer\", \"\",1");
    let _ = writeln!(
        out,
        "        P: \"UpAxisSign\", \"int\", \"Integer\", \"\",1"
    );
    let _ = writeln!(
        out,
        "        P: \"FrontAxis\", \"int\", \"Integer\", \"\",2"
    );
    let _ = writeln!(
        out,
        "        P: \"FrontAxisSign\", \"int\", \"Integer\", \"\",1"
    );
    let _ = writeln!(
        out,
        "        P: \"CoordAxis\", \"int\", \"Integer\", \"\",0"
    );
    let _ = writeln!(
        out,
        "        P: \"CoordAxisSign\", \"int\", \"Integer\", \"\",1"
    );
    let _ = writeln!(
        out,
        "        P: \"UnitScaleFactor\", \"double\", \"Number\", \"\",100"
    );
    let _ = writeln!(out, "    }}");
    let _ = writeln!(out, "}}");
    let _ = writeln!(out, "Objects:  {{");

    let group_count = document.groups.len().max(1);
    let mut written_models = 0usize;
    let mut model_connections: Vec<(usize, usize, usize)> = Vec::new(); // (geom_id, model_id, mat_idx)
    for g in 0..group_count {
        let tri_indices: Vec<usize> = (0..document.triangles.len())
            .filter(|&ti| document.triangle_groups.get(ti).copied().unwrap_or(0) == g)
            .collect();
        if tri_indices.is_empty() {
            continue;
        }
        written_models += 1;
        let geom_id = 1_000_000 + written_models;
        let model_id = 2_000_000 + written_models;
        let group_name = document
            .groups
            .get(g)
            .cloned()
            .unwrap_or_else(|| format!("piece_{g}"));
        // Local vertex table for this group.
        let mut used: BTreeSet<u32> = BTreeSet::new();
        for &ti in &tri_indices {
            for &v in &document.triangles[ti] {
                used.insert(v);
            }
        }
        let local_vertices: Vec<u32> = used.into_iter().collect();
        let mut local_map: BTreeMap<u32, u32> = BTreeMap::new();
        for (li, &gv) in local_vertices.iter().enumerate() {
            local_map.insert(gv, li as u32);
        }
        // Polygon vertex indices: triangles with the last index encoded as -(i+1).
        let mut polygon_indices: Vec<i64> = Vec::with_capacity(tri_indices.len() * 3);
        let mut polygon_normals: Vec<f64> = Vec::with_capacity(tri_indices.len() * 9);
        let mut polygon_uv_indices: Vec<i64> = Vec::with_capacity(tri_indices.len() * 3);
        for &ti in &tri_indices {
            let tri = document.triangles[ti];
            for (k, &gv) in tri.iter().enumerate() {
                let li = local_map[&gv];
                if k == 2 {
                    polygon_indices.push(-(li as i64) - 1);
                } else {
                    polygon_indices.push(li as i64);
                }
                let n = document
                    .normals
                    .get(gv as usize)
                    .copied()
                    .unwrap_or([0.0, 0.0, 1.0]);
                polygon_normals.extend_from_slice(&n);
                polygon_uv_indices.push(li as i64);
            }
        }
        let _ = writeln!(
            out,
            "    Geometry: {geom_id}, \"Geometry::{group_name}\", \"Mesh\" {{"
        );
        let _ = writeln!(out, "        GeometryVersion: 124");
        let _ = writeln!(out, "        Vertices: *{} {{", local_vertices.len() * 3);
        let _ = write!(out, "            a: ");
        for (i, &gv) in local_vertices.iter().enumerate() {
            let p = document.positions_m[gv as usize];
            if i > 0 {
                let _ = write!(out, ",");
            }
            let _ = write!(out, "{:.6},{:.6},{:.6}", p[0], p[1], p[2]);
        }
        let _ = writeln!(out, "\n        }}");
        let _ = writeln!(
            out,
            "        PolygonVertexIndex: *{} {{",
            polygon_indices.len()
        );
        let _ = write!(out, "            a: ");
        for (i, idx) in polygon_indices.iter().enumerate() {
            if i > 0 {
                let _ = write!(out, ",");
            }
            let _ = write!(out, "{idx}");
        }
        let _ = writeln!(out, "\n        }}");
        let _ = writeln!(out, "        LayerElementNormal: 0 {{");
        let _ = writeln!(out, "            Version: 101");
        let _ = writeln!(out, "            Name: \"Normals\"");
        let _ = writeln!(
            out,
            "            MappingInformationType: \"ByPolygonVertex\""
        );
        let _ = writeln!(out, "            ReferenceInformationType: \"Direct\"");
        let _ = writeln!(out, "            Normals: *{} {{", polygon_normals.len());
        let _ = write!(out, "                a: ");
        for (i, value) in polygon_normals.iter().enumerate() {
            if i > 0 {
                let _ = write!(out, ",");
            }
            let _ = write!(out, "{value:.6}");
        }
        let _ = writeln!(out, "\n            }}");
        let _ = writeln!(out, "        }}");
        let _ = writeln!(out, "        LayerElementUV: 0 {{");
        let _ = writeln!(out, "            Version: 101");
        let _ = writeln!(out, "            Name: \"UVMap\"");
        let _ = writeln!(
            out,
            "            MappingInformationType: \"ByPolygonVertex\""
        );
        let _ = writeln!(
            out,
            "            ReferenceInformationType: \"IndexToDirect\""
        );
        let _ = writeln!(out, "            UV: *{} {{", local_vertices.len() * 2);
        let _ = write!(out, "                a: ");
        for (i, &gv) in local_vertices.iter().enumerate() {
            let uv = document.uvs.get(gv as usize).copied().unwrap_or([0.0, 0.0]);
            if i > 0 {
                let _ = write!(out, ",");
            }
            let _ = write!(out, "{:.6},{:.6}", uv[0], uv[1]);
        }
        let _ = writeln!(out, "\n            }}");
        let _ = writeln!(out, "            UVIndex: *{} {{", polygon_uv_indices.len());
        let _ = write!(out, "                a: ");
        for (i, idx) in polygon_uv_indices.iter().enumerate() {
            if i > 0 {
                let _ = write!(out, ",");
            }
            let _ = write!(out, "{idx}");
        }
        let _ = writeln!(out, "\n            }}");
        let _ = writeln!(out, "        }}");
        let _ = writeln!(out, "        LayerElementMaterial: 0 {{");
        let _ = writeln!(out, "            Version: 101");
        let _ = writeln!(out, "            Name: \"Materials\"");
        let _ = writeln!(out, "            MappingInformationType: \"AllSame\"");
        let _ = writeln!(
            out,
            "            ReferenceInformationType: \"IndexToDirect\""
        );
        let _ = writeln!(out, "            Materials: *1 {{");
        let _ = writeln!(out, "                a: 0");
        let _ = writeln!(out, "            }}");
        let _ = writeln!(out, "        }}");
        let _ = writeln!(out, "        Layer: 0 {{");
        let _ = writeln!(out, "            Version: 100");
        let _ = writeln!(out, "            LayerElement:  {{");
        let _ = writeln!(out, "                Type: \"LayerElementNormal\"");
        let _ = writeln!(out, "                TypedIndex: 0");
        let _ = writeln!(out, "            }}");
        let _ = writeln!(out, "            LayerElement:  {{");
        let _ = writeln!(out, "                Type: \"LayerElementUV\"");
        let _ = writeln!(out, "                TypedIndex: 0");
        let _ = writeln!(out, "            }}");
        let _ = writeln!(out, "            LayerElement:  {{");
        let _ = writeln!(out, "                Type: \"LayerElementMaterial\"");
        let _ = writeln!(out, "                TypedIndex: 0");
        let _ = writeln!(out, "            }}");
        let _ = writeln!(out, "        }}");
        let _ = writeln!(out, "    }}");
        let _ = writeln!(
            out,
            "    Model: {model_id}, \"Model::{group_name}\", \"Mesh\" {{"
        );
        let _ = writeln!(out, "        Version: 232");
        let _ = writeln!(out, "        Properties70:  {{");
        let _ = writeln!(
            out,
            "            P: \"RotationActive\", \"bool\", \"\", \"\",1"
        );
        let _ = writeln!(
            out,
            "            P: \"InheritType\", \"enum\", \"\", \"\",1"
        );
        let _ = writeln!(
            out,
            "            P: \"ScalingMax\", \"Vector3D\", \"Vector\", \"\",0,0,0"
        );
        let _ = writeln!(
            out,
            "            P: \"DefaultAttributeIndex\", \"int\", \"Integer\", \"\",0"
        );
        let _ = writeln!(
            out,
            "            P: \"Lcl Translation\", \"Lcl Translation\", \"\", \"A\",0,0,0"
        );
        let _ = writeln!(
            out,
            "            P: \"Lcl Rotation\", \"Lcl Rotation\", \"\", \"A\",0,0,0"
        );
        let _ = writeln!(
            out,
            "            P: \"Lcl Scaling\", \"Lcl Scaling\", \"\", \"A\",1,1,1"
        );
        let _ = writeln!(out, "        }}");
        let _ = writeln!(out, "        Shading: T");
        let _ = writeln!(out, "        Culling: \"CullingOff\"");
        let _ = writeln!(out, "    }}");
        let material_index = document
            .triangle_materials
            .get(tri_indices[0])
            .copied()
            .unwrap_or(0)
            .min(document.materials.len().saturating_sub(1));
        model_connections.push((geom_id, model_id, material_index));
    }
    // Materials: one block per document material.
    let materials = if document.materials.is_empty() {
        vec![MeshMaterial::default_named("default")]
    } else {
        document.materials.clone()
    };
    for (mi, material) in materials.iter().enumerate() {
        let mat_id = 3_000_000 + mi;
        let _ = writeln!(
            out,
            "    Material: {mat_id}, \"Material::{}\", \"\" {{",
            material.name
        );
        let _ = writeln!(out, "        Version: 102");
        let _ = writeln!(out, "        ShadingModel: \"lambert\"");
        let _ = writeln!(out, "        MultiLayer: 0");
        let _ = writeln!(out, "        Properties70:  {{");
        let _ = writeln!(
            out,
            "            P: \"DiffuseColor\", \"Color\", \"\", \"A\",{:.4},{:.4},{:.4}",
            material.base_color[0], material.base_color[1], material.base_color[2]
        );
        let _ = writeln!(
            out,
            "            P: \"DiffuseFactor\", \"Number\", \"\", \"A\",1"
        );
        let _ = writeln!(
            out,
            "            P: \"SpecularColor\", \"Color\", \"\", \"A\",{:.4},{:.4},{:.4}",
            material.sheen_color.unwrap_or([0.2, 0.2, 0.2])[0],
            material.sheen_color.unwrap_or([0.2, 0.2, 0.2])[1],
            material.sheen_color.unwrap_or([0.2, 0.2, 0.2])[2]
        );
        let _ = writeln!(out, "        }}");
        let _ = writeln!(out, "    }}");
    }
    let _ = writeln!(out, "}}");
    let _ = writeln!(out, "Connections:  {{");
    let _ = writeln!(out, "    C: \"OO\",0,0");
    for (geom_id, model_id, material_index) in &model_connections {
        let _ = writeln!(out, "    C: \"OO\",{geom_id},{model_id}");
        let _ = writeln!(out, "    C: \"OO\",{model_id},0");
        let _ = writeln!(
            out,
            "    C: \"OO\",{},{}",
            3_000_000 + material_index,
            model_id
        );
    }
    let _ = writeln!(out, "}}");
    Ok(out)
}

/// Write an ASCII FBX file and return the number of bytes written.
pub fn write_fbx_document(
    document: &MeshDocument,
    muslin_version: &str,
    path: &Path,
) -> Result<usize> {
    let text = export_fbx_string(document, muslin_version)?;
    if let Some(parent) = path.parent() {
        if !parent.as_os_str().is_empty() {
            fs::create_dir_all(parent)?;
        }
    }
    fs::write(path, &text)?;
    Ok(text.len())
}

fn find_blocks(text: &str, prefix: &str) -> Vec<String> {
    let mut blocks = Vec::new();
    let mut current = String::new();
    let mut depth = 0i32;
    let mut capturing = false;
    for line in text.lines() {
        let trimmed = line.trim();
        if !capturing {
            if trimmed.starts_with(prefix) {
                let opens = line.matches('{').count() as i32;
                let closes = line.matches('}').count() as i32;
                if opens > 0 {
                    capturing = true;
                    depth = opens - closes;
                    current.clear();
                    current.push_str(line);
                    current.push('\n');
                    if depth <= 0 {
                        blocks.push(current.clone());
                        capturing = false;
                    }
                }
            }
        } else {
            current.push_str(line);
            current.push('\n');
            depth += line.matches('{').count() as i32 - line.matches('}').count() as i32;
            if depth <= 0 {
                blocks.push(current.clone());
                capturing = false;
            }
        }
    }
    blocks
}

fn parse_header(block: &str, prefix: &str) -> Option<(u64, String)> {
    let first = block.lines().next()?.trim();
    let rest = first.strip_prefix(prefix)?;
    let rest = rest.trim_start().strip_prefix(':')?.trim();
    let id_str = rest.split(',').next()?.trim();
    let id = id_str.parse::<u64>().ok()?;
    let start = rest.find('"')? + 1;
    let end = rest[start..].find('"')? + start;
    let raw_name = &rest[start..end];
    let name = raw_name.rsplit("::").next().unwrap_or(raw_name).to_owned();
    Some((id, name))
}

fn extract_array(block: &str, field: &str) -> Option<Vec<f64>> {
    let position = block.find(field)?;
    let after = &block[position + field.len()..];
    let a_pos = after.find("a:")?;
    let mut values = Vec::new();
    let mut token = String::new();
    for ch in after[a_pos + 2..].chars() {
        if ch.is_ascii_digit() || ch == '-' || ch == '+' || ch == '.' || ch == 'e' || ch == 'E' {
            token.push(ch);
        } else if ch == ',' || ch.is_whitespace() {
            if !token.is_empty() {
                values.push(token.parse::<f64>().ok()?);
                token.clear();
            }
        } else if ch == '}' {
            if !token.is_empty() {
                values.push(token.parse::<f64>().ok()?);
            }
            return Some(values);
        }
    }
    if token.is_empty() {
        None
    } else {
        Some(values)
    }
}

fn extract_property_color(block: &str, name: &str) -> Option<[f32; 3]> {
    for line in block.lines() {
        let trimmed = line.trim();
        if trimmed.starts_with("P:") && trimmed.contains(&format!("\"{name}\"")) {
            let parts: Vec<&str> = trimmed.split(',').collect();
            if parts.len() >= 3 {
                let r = parts[parts.len() - 3].trim().parse::<f32>().ok()?;
                let g = parts[parts.len() - 2].trim().parse::<f32>().ok()?;
                let b = parts[parts.len() - 1]
                    .trim()
                    .trim_end_matches('}')
                    .trim()
                    .parse::<f32>()
                    .ok()?;
                return Some([r, g, b]);
            }
        }
    }
    None
}

/// Import a Muslin ASCII FBX 7.4 mesh string into a mesh document.
pub fn import_fbx_string(text: &str) -> Result<MeshDocument> {
    if !text.contains("FBXHeaderExtension") && !text.contains("FBXVersion") {
        return Err(MuslinError::Export(
            "FBX import supports ASCII FBX only (missing FBXHeaderExtension)".to_owned(),
        ));
    }
    if !text.contains("Geometry:") {
        return Err(MuslinError::Export(
            "FBX import found no Geometry blocks".to_owned(),
        ));
    }
    let unit_scale = find_blocks(text, "GlobalSettings:")
        .first()
        .and_then(|block| {
            block.lines().find_map(|line| {
                let line = line.trim();
                if line.starts_with("P: \"UnitScaleFactor\"") {
                    line.rsplit(',').next()?.trim().parse::<f64>().ok()
                } else {
                    None
                }
            })
        })
        .unwrap_or(100.0);
    let scale_to_metres = unit_scale / 100.0;

    // Materials first.
    let material_blocks = find_blocks(text, "Material:");
    let mut materials: Vec<MeshMaterial> = Vec::new();
    let mut material_ids: BTreeMap<u64, usize> = BTreeMap::new();
    for block in &material_blocks {
        let Some((id, name)) = parse_header(block, "Material") else {
            continue;
        };
        let mut material = MeshMaterial::default_named(&name);
        if let Some(color) = extract_property_color(block, "DiffuseColor") {
            material.base_color = color;
        }
        let idx = materials.len();
        materials.push(material);
        material_ids.insert(id, idx);
    }
    // Geometry blocks.
    struct GeometryData {
        positions: Vec<[f64; 3]>,
        normals: Vec<[f64; 3]>,
        uvs: Vec<[f64; 2]>,
        normals_direct: bool,
        uvs_direct: bool,
        uv_indices: Option<Vec<i64>>,
        polygons: Vec<Vec<usize>>,
    }
    let mut geometries: BTreeMap<u64, GeometryData> = BTreeMap::new();
    for block in find_blocks(text, "Geometry:") {
        let Some((id, _name)) = parse_header(&block, "Geometry") else {
            continue;
        };
        let vertex_values = extract_array(&block, "Vertices:")
            .ok_or_else(|| MuslinError::Export("FBX Geometry is missing Vertices".to_owned()))?;
        if vertex_values.len() % 3 != 0 {
            return Err(MuslinError::Export(
                "FBX Geometry has a Vertices array that is not a multiple of 3".to_owned(),
            ));
        }
        let positions: Vec<[f64; 3]> = vertex_values
            .as_chunks::<3>()
            .0
            .iter()
            .map(|c| {
                [
                    c[0] * scale_to_metres,
                    c[1] * scale_to_metres,
                    c[2] * scale_to_metres,
                ]
            })
            .collect();
        let index_values = extract_array(&block, "PolygonVertexIndex:").ok_or_else(|| {
            MuslinError::Export("FBX Geometry is missing PolygonVertexIndex".to_owned())
        })?;
        let mut polygons: Vec<Vec<usize>> = Vec::new();
        let mut current_polygon: Vec<usize> = Vec::new();
        for value in index_values {
            let raw = value.round() as i64;
            if raw < 0 {
                let idx = (-raw - 1) as usize;
                if idx >= positions.len() {
                    return Err(MuslinError::Export(
                        "FBX polygon index is out of range".to_owned(),
                    ));
                }
                current_polygon.push(idx);
                polygons.push(std::mem::take(&mut current_polygon));
            } else {
                let idx = raw as usize;
                if idx >= positions.len() {
                    return Err(MuslinError::Export(
                        "FBX polygon index is out of range".to_owned(),
                    ));
                }
                current_polygon.push(idx);
            }
        }
        if !current_polygon.is_empty() {
            polygons.push(current_polygon);
        }
        // Normals.
        let mut normals: Vec<[f64; 3]> = Vec::new();
        let mut normals_direct = false;
        if let Some(normal_block) = find_blocks(&block, "LayerElementNormal:").first() {
            if let Some(values) = extract_array(normal_block, "Normals:") {
                if values.len() % 3 == 0 {
                    normals = values
                        .as_chunks::<3>()
                        .0
                        .iter()
                        .map(|c| [c[0], c[1], c[2]])
                        .collect();
                    let poly_corners: usize = polygons.iter().map(|p| p.len()).sum();
                    normals_direct = normals.len() == poly_corners;
                }
            }
        }
        // UVs.
        let mut uvs: Vec<[f64; 2]> = Vec::new();
        let mut uv_indices: Option<Vec<i64>> = None;
        let mut uvs_direct = false;
        if let Some(uv_block) = find_blocks(&block, "LayerElementUV:").first() {
            if let Some(values) = extract_array(uv_block, "UV:") {
                if values.len() % 2 == 0 {
                    uvs = values
                        .as_chunks::<2>()
                        .0
                        .iter()
                        .map(|c| [c[0], c[1]])
                        .collect();
                    let poly_corners: usize = polygons.iter().map(|p| p.len()).sum();
                    if let Some(indices) = extract_array(uv_block, "UVIndex:") {
                        uv_indices = Some(indices.into_iter().map(|v| v.round() as i64).collect());
                    } else {
                        uvs_direct = uvs.len() == poly_corners;
                    }
                }
            }
        }
        geometries.insert(
            id,
            GeometryData {
                positions,
                normals,
                uvs,
                normals_direct,
                uvs_direct,
                uv_indices,
                polygons,
            },
        );
    }
    if geometries.is_empty() {
        return Err(MuslinError::Export(
            "FBX import found no usable meshes".to_owned(),
        ));
    }
    // Connections: geometry -> model, model -> material.
    let mut model_geometry: BTreeMap<u64, u64> = BTreeMap::new();
    let mut model_material: BTreeMap<u64, u64> = BTreeMap::new();
    for line in text.lines() {
        let trimmed = line.trim();
        if !trimmed.starts_with("C:") {
            continue;
        }
        let Some(rest) = trimmed.strip_prefix("C:") else {
            continue;
        };
        let parts: Vec<&str> = rest.split(',').map(str::trim).collect();
        if parts.len() < 3 {
            continue;
        }
        let kind = parts[0].trim_matches('"');
        if kind != "OO" {
            continue;
        }
        let Ok(child) = parts[1].parse::<u64>() else {
            continue;
        };
        let Ok(parent) = parts[2].parse::<u64>() else {
            continue;
        };
        if geometries.contains_key(&child) && (2_000_000..3_000_000).contains(&parent) {
            model_geometry.insert(parent, child);
        } else if material_ids.contains_key(&child) && (2_000_000..3_000_000).contains(&parent) {
            model_material.insert(parent, child);
        }
    }
    // Model names.
    let mut model_names: BTreeMap<u64, String> = BTreeMap::new();
    for block in find_blocks(text, "Model:") {
        if let Some((id, name)) = parse_header(&block, "Model") {
            model_names.insert(id, name);
        }
    }
    // Build combined document, in sorted model id order for determinism.
    let mut out_positions: Vec<[f64; 3]> = Vec::new();
    let mut out_normals: Vec<[f64; 3]> = Vec::new();
    let mut out_uvs: Vec<[f64; 2]> = Vec::new();
    let mut triangles: Vec<[u32; 3]> = Vec::new();
    let mut triangle_groups: Vec<usize> = Vec::new();
    let mut triangle_materials: Vec<usize> = Vec::new();
    let mut groups: Vec<String> = Vec::new();
    let mut has_uvs = false;
    let mut has_normals = false;
    let mut model_ids: Vec<u64> = model_geometry.keys().copied().collect();
    model_ids.sort_unstable();
    for model_id in model_ids {
        let Some(geom_id) = model_geometry.get(&model_id) else {
            continue;
        };
        let Some(geom) = geometries.get(geom_id) else {
            continue;
        };
        let group_index = groups.len();
        let name = model_names
            .get(&model_id)
            .cloned()
            .unwrap_or_else(|| format!("piece_{group_index}"));
        groups.push(name.clone());
        let mat_index = model_material
            .get(&model_id)
            .and_then(|mid| material_ids.get(mid).copied())
            .unwrap_or(0);
        // Unified local vertices keyed by (position, uv index/value, normal vector bits).
        let mut local_unified: BTreeMap<(usize, i64, [u64; 3]), u32> = BTreeMap::new();
        let mut poly_vertex_counter = 0usize;
        if !geom.normals.is_empty() {
            has_normals = true;
        }
        if !geom.uvs.is_empty() {
            has_uvs = true;
        }
        let mut mapped_polys: Vec<Vec<u32>> = Vec::new();
        for polygon in &geom.polygons {
            let mut mapped = Vec::with_capacity(polygon.len());
            for &vi in polygon {
                let normal = if geom.normals_direct {
                    geom.normals
                        .get(poly_vertex_counter)
                        .copied()
                        .unwrap_or([0.0, 0.0, 1.0])
                } else {
                    geom.normals.get(vi).copied().unwrap_or([0.0, 0.0, 1.0])
                };
                if geom.normals_direct {
                    has_normals = true;
                }
                let (uv, uv_key) = if let Some(indices) = &geom.uv_indices {
                    let uv_index = indices
                        .get(poly_vertex_counter)
                        .copied()
                        .unwrap_or(0)
                        .max(0) as usize;
                    (
                        geom.uvs.get(uv_index).copied().unwrap_or([0.0, 0.0]),
                        uv_index as i64,
                    )
                } else if geom.uvs_direct {
                    (
                        geom.uvs
                            .get(poly_vertex_counter)
                            .copied()
                            .unwrap_or([0.0, 0.0]),
                        poly_vertex_counter as i64 + 1_000_000,
                    )
                } else {
                    (geom.uvs.get(vi).copied().unwrap_or([0.0, 0.0]), vi as i64)
                };
                if !geom.uvs.is_empty() {
                    has_uvs = true;
                }
                poly_vertex_counter += 1;
                let normal_key = if geom.normals_direct || !geom.normals.is_empty() {
                    [
                        normal[0].to_bits(),
                        normal[1].to_bits(),
                        normal[2].to_bits(),
                    ]
                } else {
                    [0, 0, 0]
                };
                let key = (vi, uv_key, normal_key);
                let idx = if let Some(&existing) = local_unified.get(&key) {
                    existing
                } else {
                    let new_index = out_positions.len() as u32;
                    out_positions.push(geom.positions[vi]);
                    out_normals.push(normal);
                    out_uvs.push(uv);
                    local_unified.insert(key, new_index);
                    new_index
                };
                mapped.push(idx);
            }
            if mapped.len() >= 3 {
                mapped_polys.push(mapped);
            }
        }
        for poly in mapped_polys {
            for k in 1..poly.len() - 1 {
                triangles.push([poly[0], poly[k], poly[k + 1]]);
                triangle_groups.push(group_index);
                triangle_materials.push(mat_index);
            }
        }
    }
    if out_positions.is_empty() || triangles.is_empty() {
        return Err(MuslinError::Export(
            "FBX import found no mesh triangles".to_owned(),
        ));
    }
    if materials.is_empty() {
        materials.push(MeshMaterial::default_named("default"));
    }
    if !has_normals {
        let positions: Vec<crate::math::Vec3> = out_positions
            .iter()
            .map(|p| crate::math::Vec3::new(p[0], p[1], p[2]))
            .collect();
        let mut normals = vec![crate::math::Vec3::zero(); positions.len()];
        for tri in &triangles {
            let a = tri[0] as usize;
            let b = tri[1] as usize;
            let c = tri[2] as usize;
            let n = (positions[b] - positions[a]).cross(positions[c] - positions[a]);
            normals[a] += n;
            normals[b] += n;
            normals[c] += n;
        }
        out_normals = normals
            .iter()
            .map(|n| {
                let u = n.normalize_or_zero();
                let u = if u.length_sq() > 0.5 {
                    u
                } else {
                    crate::math::Vec3::up()
                };
                [u.x, u.y, u.z]
            })
            .collect();
    }
    let doc = MeshDocument::new(
        "fbx_ascii",
        out_positions,
        out_normals,
        out_uvs,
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::decimate::{process_mesh, MeshProcessOptions};
    use crate::meshio::{export_obj_document, import_obj_string, mesh_document_from_processed};
    use crate::sim::{simulate, SimConfig};
    use crate::templates::{create_pattern, TemplateKind};
    use crate::uv::seam_aware_uv_layout;

    fn drape_doc() -> MeshDocument {
        let pattern = create_pattern(TemplateKind::Drape, None);
        let config = SimConfig {
            steps: 4,
            spacing_mm: 55.0,
            fabric: crate::fabric::FabricKind::Denim,
            ..SimConfig::default()
        };
        let result = simulate(&pattern, &config).unwrap();
        let layout = seam_aware_uv_layout(&result).unwrap();
        let mesh = process_mesh(&result, &layout.uvs, &MeshProcessOptions::default()).unwrap();
        mesh_document_from_processed(&result, &mesh, "muslin-simulation").unwrap()
    }

    #[test]
    fn fbx_ascii_round_trip_keeps_mesh_uvs_groups_and_material() {
        let doc = drape_doc();
        let text = export_fbx_string(&doc, "0.7.0").unwrap();
        assert!(text.starts_with("; FBX 7.4.0 project file"));
        assert!(text.contains("FBXVersion: 7400"));
        assert!(text.contains("Geometry::front"));
        assert!(text.contains("Geometry::back"));
        assert!(text.contains("Material::fabric_denim"));
        assert!(text.contains("UnitScaleFactor"));
        let back = import_fbx_string(&text).unwrap();
        assert_eq!(back.source_format, "fbx_ascii");
        assert_eq!(back.groups, doc.groups);
        assert_eq!(back.stats.triangles, doc.stats.triangles);
        assert_eq!(back.stats.vertices, doc.stats.vertices);
        assert_eq!(back.stats.materials, 1);
        assert_eq!(back.materials[0].name, "fabric_denim");
        assert!(back.stats.has_uvs && back.stats.has_normals);
        // Vertex order can differ after the per-piece re-indexing, so match each original
        // position to its nearest imported position instead of comparing index by index.
        let max_error = doc
            .positions_m
            .iter()
            .map(|p| {
                back.positions_m
                    .iter()
                    .map(|q| (0..3).map(|k| (p[k] - q[k]).abs()).fold(0.0f64, f64::max))
                    .fold(f64::INFINITY, f64::min)
            })
            .fold(0.0f64, f64::max);
        assert!(max_error < 1e-5, "position round-trip error {max_error}");
        let text2 = export_fbx_string(&back, "0.7.0").unwrap();
        let back2 = import_fbx_string(&text2).unwrap();
        assert_eq!(back2.stats.triangles, doc.stats.triangles);
        assert_eq!(back2.groups, doc.groups);
    }

    #[test]
    fn fbx_reader_rejects_non_fbx_and_binary_like_input() {
        assert!(import_fbx_string("not an fbx").is_err());
        assert!(import_fbx_string("; FBX 7.4.0\nFBXHeaderExtension: {\n}\n").is_err());
        let doc = drape_doc();
        let obj = export_obj_document(&doc).unwrap();
        let imported = import_obj_string(&obj).unwrap();
        assert_eq!(imported.stats.triangles, doc.stats.triangles);
    }
}
