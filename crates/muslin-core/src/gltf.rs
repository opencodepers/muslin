//! glTF 2.0 and GLB exporter with seam-aware UVs, per-piece primitives with fabric PBR
//! materials (`KHR_materials_sheen`), optional decimation/remesh, and baked morph-target
//! animation from captured simulation frames.
//!
//! The writer is dependency-free apart from `serde_json` for the JSON document. `.gltf` files
//! embed their binary buffer as a base64 data URI so they are a single portable file. `.glb`
//! files store the same JSON and binary buffer in a standard binary container. Animation is
//! baked as one morph target per captured frame with STEP weight keys, so no runtime solver or
//! skinning rig is required in the viewer. When decimation or remeshing changes topology, the
//! export is static (no morph animation) because the source frames no longer map to the output
//! vertices; use the JSON animation cache or per-frame OBJ for motion in that case.
//!
//! Materials are artist-facing PBR factors, not measured BRDFs: base colour, roughness, metallic
//! 0, and sheen colour/roughness. No texture images are embedded.

use crate::decimate::{process_mesh, MeshProcessOptions};
use crate::error::{MuslinError, Result};
use crate::export::MeshState;
use crate::math::Vec3;
use crate::sim::ResultTrim;
use crate::sim::SimulationResult;
use crate::uv::{compute_uv_layout, UvMethod};
use serde_json::{json, Value};
use std::collections::BTreeMap;
use std::fs;
use std::path::Path;

/// Options for glTF/GLB export.
#[derive(Clone, Debug, PartialEq)]
pub struct GltfOptions {
    /// Include the UV layout when pattern positions are available.
    pub include_uvs: bool,
    /// Include baked morph-target animation when the result has captured frames and the mesh is
    /// not decimated/remeshed.
    pub include_animation: bool,
    /// Include per-piece vertex colours (`COLOR_0`).
    pub include_colors: bool,
    /// Include per-fabric PBR materials with `KHR_materials_sheen`.
    pub include_materials: bool,
    /// UV layout method; defaults to seam-aware unwrapping.
    pub uv_method: UvMethod,
    /// Optional decimation and uniform remesh applied to the exported mesh.
    pub process: MeshProcessOptions,
    /// Optional manual UV edit (`Pattern::uv_edit`). When set, exports use the edited layout.
    pub uv_edit: Option<crate::uv_edit::UvEditDocument>,
    /// Vertex positions to write: the 3D drape (default) or the flat pattern layout. With
    /// `Flat`, the mesh lies in the pattern plane (Z = 0) and baked animation is omitted.
    pub mesh_state: MeshState,
}

impl Default for GltfOptions {
    fn default() -> Self {
        Self {
            include_uvs: true,
            include_animation: true,
            include_colors: true,
            include_materials: true,
            uv_method: UvMethod::SeamAware,
            process: MeshProcessOptions::default(),
            uv_edit: None,
            mesh_state: MeshState::Draped,
        }
    }
}

const PIECE_COLORS: [[f32; 4]; 8] = [
    [0.72, 0.26, 0.20, 1.0],
    [0.20, 0.46, 0.70, 1.0],
    [0.82, 0.62, 0.22, 1.0],
    [0.24, 0.58, 0.42, 1.0],
    [0.55, 0.33, 0.68, 1.0],
    [0.70, 0.42, 0.24, 1.0],
    [0.35, 0.62, 0.72, 1.0],
    [0.75, 0.72, 0.68, 1.0],
];

struct GltfBuilder {
    bin: Vec<u8>,
    views: Vec<Value>,
    accessors: Vec<Value>,
}

impl GltfBuilder {
    fn new() -> Self {
        Self {
            bin: Vec::new(),
            views: Vec::new(),
            accessors: Vec::new(),
        }
    }

    fn align4(&mut self) {
        while !self.bin.len().is_multiple_of(4) {
            self.bin.push(0);
        }
    }

    fn push_view(&mut self, data: &[u8], target: Option<u32>) -> usize {
        self.align4();
        let offset = self.bin.len();
        self.bin.extend_from_slice(data);
        let mut view = json!({
            "buffer": 0,
            "byteOffset": offset,
            "byteLength": data.len(),
        });
        if let Some(target) = target {
            view["target"] = json!(target);
        }
        self.views.push(view);
        self.views.len() - 1
    }

    fn push_accessor(
        &mut self,
        view: usize,
        component_type: u32,
        count: usize,
        kind: &str,
        min: Option<Vec<f32>>,
        max: Option<Vec<f32>>,
    ) -> usize {
        let mut accessor = json!({
            "bufferView": view,
            "componentType": component_type,
            "count": count,
            "type": kind,
        });
        if let Some(min) = min {
            accessor["min"] = json!(min);
        }
        if let Some(max) = max {
            accessor["max"] = json!(max);
        }
        self.accessors.push(accessor);
        self.accessors.len() - 1
    }

    fn push_vec3(&mut self, values: &[Vec3], target: Option<u32>) -> usize {
        let mut data = Vec::with_capacity(values.len() * 12);
        let mut min = [f32::INFINITY; 3];
        let mut max = [f32::NEG_INFINITY; 3];
        for p in values {
            for (axis, value) in [p.x, p.y, p.z].into_iter().enumerate() {
                let v = value as f32;
                min[axis] = min[axis].min(v);
                max[axis] = max[axis].max(v);
                data.extend_from_slice(&v.to_le_bytes());
            }
        }
        let view = self.push_view(&data, target);
        self.push_accessor(
            view,
            5126,
            values.len(),
            "VEC3",
            Some(min.to_vec()),
            Some(max.to_vec()),
        )
    }
}

fn trim_vertex_normals(trim: &ResultTrim, vertices: &[Vec3]) -> Vec<Vec3> {
    let mut normals = vec![Vec3::zero(); vertices.len()];
    for triangle in trim.triangles.iter().chain(&trim.thread_triangles) {
        let (a, b, c) = (
            triangle[0] as usize,
            triangle[1] as usize,
            triangle[2] as usize,
        );
        if a >= vertices.len() || b >= vertices.len() || c >= vertices.len() {
            continue;
        }
        let normal = (vertices[b] - vertices[a]).cross(vertices[c] - vertices[a]);
        normals[a] += normal;
        normals[b] += normal;
        normals[c] += normal;
    }
    normals
        .into_iter()
        .map(|normal| {
            let unit = normal.normalize_or_zero();
            if unit.length_sq() > 0.5 {
                unit
            } else {
                Vec3::up()
            }
        })
        .collect()
}

fn trim_vertex_normals_empty(vertices: &[Vec3], triangles: &[[u32; 3]]) -> Vec<Vec3> {
    let mut normals = vec![Vec3::zero(); vertices.len()];
    for tri in triangles {
        let (a, b, c) = (tri[0] as usize, tri[1] as usize, tri[2] as usize);
        if a >= vertices.len() || b >= vertices.len() || c >= vertices.len() {
            continue;
        }
        let normal = (vertices[b] - vertices[a]).cross(vertices[c] - vertices[a]);
        normals[a] += normal;
        normals[b] += normal;
        normals[c] += normal;
    }
    for normal in &mut normals {
        let unit = normal.normalize_or_zero();
        if unit.length_sq() > 0.5 {
            *normal = unit;
        } else {
            *normal = Vec3::up();
        }
    }
    normals
}

fn build_material_json(material: &crate::fabric::FabricMaterial) -> Value {
    json!({
        "name": material.name,
        "doubleSided": true,
        "pbrMetallicRoughness": {
            "baseColorFactor": [
                material.base_color[0],
                material.base_color[1],
                material.base_color[2],
                1.0
            ],
            "metallicFactor": material.metallic,
            "roughnessFactor": material.roughness,
        },
        "extensions": {
            "KHR_materials_sheen": {
                "sheenColorFactor": material.sheen_color,
                "sheenRoughnessFactor": material.sheen_roughness,
            }
        }
    })
}

fn build_document(result: &SimulationResult, options: &GltfOptions) -> Result<(Value, Vec<u8>)> {
    build_document_with_texture(result, options, None)
}

fn build_document_with_texture(
    result: &SimulationResult,
    options: &GltfOptions,
    texture_paint: Option<&crate::texture::FabricPaint>,
) -> Result<(Value, Vec<u8>)> {
    let positioned = crate::export::positioned_result(result, options.mesh_state)?;
    let result = positioned.as_ref();
    result.validate()?;
    options.process.validate()?;
    let source_vertex_count = result.positions_m.len();
    let layout = if options.include_uvs || texture_paint.is_some() {
        match &options.uv_edit {
            Some(edit) => Some(edit.exported_layout(result)?),
            None if !result.pattern_positions_mm.is_empty() => {
                Some(compute_uv_layout(result, options.uv_method)?)
            }
            None => None,
        }
    } else {
        None
    };
    let baked_texture = match (texture_paint, layout.as_ref()) {
        (Some(paint), Some(layout)) => {
            Some(crate::texture::bake_fabric_texture(result, layout, paint)?)
        }
        (Some(_), None) => {
            return Err(MuslinError::Export(
                "cannot export textured glTF: result has no pattern positions for UVs".to_owned(),
            ))
        }
        (None, _) => None,
    };
    let manual = options.uv_edit.is_some() && layout.is_some();
    let (processed, source_map) = if manual {
        let layout_ref = layout.as_ref().expect("layout");
        let (mesh, map) = if options.process.is_identity() {
            crate::decimate::expand_layout_vertices(result, layout_ref)?
        } else {
            crate::decimate::process_manual_layout(result, layout_ref, &options.process)?
        };
        (mesh, Some(map))
    } else {
        let process_uvs = layout
            .as_ref()
            .map(|layout| layout.uvs.clone())
            .unwrap_or_else(|| vec![[0.0, 0.0]; source_vertex_count]);
        (process_mesh(result, &process_uvs, &options.process)?, None)
    };
    let positions = processed.positions_m;
    let normals = processed.normals;
    let triangles = processed.triangles;
    let triangle_pieces = processed.triangle_pieces;
    let vertex_pieces = processed.vertex_pieces;
    let uvs = layout.as_ref().map(|_| processed.uvs);
    let vertex_count = positions.len();
    let base_positions = positions.clone();
    let usage = u32::try_from(vertex_count)
        .map_err(|_| MuslinError::Export("too many vertices for glTF indices".to_owned()))?;

    // Decimation/remesh changes vertex positions and topology, so baked frame deltas no longer
    // match; automatic processed exports are static. A manual UV edit with seam cuts duplicates
    // vertices (and may decimate them): animation frames are remapped through the source-vertex
    // map.
    let frames: Vec<(f64, Vec<crate::math::Vec3>)> =
        if options.include_animation && (options.process.is_identity() || manual) {
            result
                .frames
                .iter()
                .map(|frame| {
                    let positions = if let Some(map) = &source_map {
                        if frame.positions_m.len() < result.positions_m.len() {
                            return Err(MuslinError::Export(
                            "cannot export animation: frame vertex count does not match the mesh"
                                .to_owned(),
                        ));
                        }
                        map.iter()
                            .map(|&src| frame.positions_m[src])
                            .collect::<Vec<_>>()
                    } else {
                        if frame.positions_m.len() != vertex_count {
                            return Err(MuslinError::Export(
                            "cannot export animation: frame vertex count does not match the mesh"
                                .to_owned(),
                        ));
                        }
                        frame.positions_m.clone()
                    };
                    Ok((frame.simulated_time_s, positions))
                })
                .collect::<Result<Vec<_>>>()?
        } else {
            Vec::new()
        };

    // Fabric materials, one per fabric kind used by the pieces.
    let mut materials: Vec<Value> = Vec::new();
    let mut material_lookup: BTreeMap<String, usize> = BTreeMap::new();
    let mut piece_materials = Vec::with_capacity(result.pieces.len());
    let mut sheen_used = false;
    if let Some(texture) = &baked_texture {
        materials.push(json!({
            "name": "muslin_fabric_paint",
            "doubleSided": true,
            "pbrMetallicRoughness": {
                "baseColorTexture": {"index": 0},
                "metallicFactor": 0.0,
                "roughnessFactor": 0.85,
            }
        }));
        material_lookup.insert("muslin_fabric_paint".to_owned(), 0);
        piece_materials.resize(result.pieces.len(), 0);
        let _ = texture;
    } else if options.include_materials {
        for piece in &result.pieces {
            let kind = result
                .config
                .piece_fabrics
                .get(&piece.id)
                .copied()
                .unwrap_or(result.config.fabric);
            let fabric_material = kind.material();
            let index = if let Some(&existing) = material_lookup.get(&fabric_material.name) {
                existing
            } else {
                let idx = materials.len();
                materials.push(build_material_json(&fabric_material));
                material_lookup.insert(fabric_material.name.clone(), idx);
                sheen_used = true;
                idx
            };
            piece_materials.push(index);
        }
    } else {
        materials.push(json!({
            "name": "muslin_cloth",
            "doubleSided": true,
            "pbrMetallicRoughness": {
                "baseColorFactor": [1.0, 1.0, 1.0, 1.0],
                "metallicFactor": 0.0,
                "roughnessFactor": 0.85,
            }
        }));
        piece_materials.resize(result.pieces.len(), 0);
    }
    if materials.is_empty() {
        materials.push(json!({
            "name": "default",
            "doubleSided": true,
            "pbrMetallicRoughness": {
                "baseColorFactor": [0.72, 0.66, 0.58, 1.0],
                "metallicFactor": 0.0,
                "roughnessFactor": 0.8,
            }
        }));
    }

    let mut builder = GltfBuilder::new();
    let texture_image_view = baked_texture
        .as_ref()
        .map(|texture| builder.push_view(&texture.png_rgb, None));
    let position_accessor = builder.push_vec3(&positions, Some(34962));
    let normal_accessor = builder.push_vec3(&normals, Some(34962));

    let mut attributes = json!({
        "POSITION": position_accessor,
        "NORMAL": normal_accessor,
    });

    if let Some(uvs) = &uvs {
        let mut data = Vec::with_capacity(uvs.len() * 8);
        let mut min = [f32::INFINITY; 2];
        let mut max = [f32::NEG_INFINITY; 2];
        for uv in uvs {
            for (axis, value) in [uv[0], uv[1]].into_iter().enumerate() {
                let v = value as f32;
                min[axis] = min[axis].min(v);
                max[axis] = max[axis].max(v);
                data.extend_from_slice(&v.to_le_bytes());
            }
        }
        let view = builder.push_view(&data, Some(34962));
        let accessor = builder.push_accessor(
            view,
            5126,
            uvs.len(),
            "VEC2",
            Some(min.to_vec()),
            Some(max.to_vec()),
        );
        attributes["TEXCOORD_0"] = json!(accessor);
    }

    if options.include_colors {
        let colors: Vec<[f32; 4]> = vertex_pieces
            .iter()
            .map(|&p| PIECE_COLORS[p % PIECE_COLORS.len()])
            .collect();
        let mut data = Vec::with_capacity(vertex_count * 16);
        for color in &colors {
            for &value in color {
                data.extend_from_slice(&value.to_le_bytes());
            }
        }
        let view = builder.push_view(&data, Some(34962));
        let accessor = builder.push_accessor(view, 5126, vertex_count, "VEC4", None, None);
        attributes["COLOR_0"] = json!(accessor);
    }

    // Rig skinning follows the source vertex order, so it is only attached to unprocessed meshes.
    let rig_data = if options.include_animation && options.process.is_identity() {
        result.rig.as_ref().filter(|rig| {
            rig.vertex_joints.len() == vertex_count
                && rig.vertex_weights.len() == vertex_count
                && rig.validate(source_vertex_count).is_ok()
        })
    } else {
        None
    };
    if let Some(rig) = rig_data {
        let mut joints_data = Vec::with_capacity(vertex_count * 8);
        for joints in &rig.vertex_joints {
            for &joint in joints {
                joints_data.extend_from_slice(&joint.to_le_bytes());
            }
        }
        let joints_view = builder.push_view(&joints_data, Some(34962));
        let joints_accessor =
            builder.push_accessor(joints_view, 5123, vertex_count, "VEC4", None, None);
        let mut weights_data = Vec::with_capacity(vertex_count * 16);
        for weights in &rig.vertex_weights {
            for &weight in weights {
                weights_data.extend_from_slice(&weight.to_le_bytes());
            }
        }
        let weights_view = builder.push_view(&weights_data, Some(34962));
        let weights_accessor =
            builder.push_accessor(weights_view, 5126, vertex_count, "VEC4", None, None);
        attributes["JOINTS_0"] = json!(joints_accessor);
        attributes["WEIGHTS_0"] = json!(weights_accessor);
    }

    let target_count = frames.len();
    let mut target_accessors: Vec<usize> = Vec::with_capacity(target_count);
    if target_count > 0 {
        for (_, frame_positions) in &frames {
            let displacement: Vec<Vec3> = frame_positions
                .iter()
                .zip(&base_positions)
                .map(|(p, base)| *p - *base)
                .collect();
            target_accessors.push(builder.push_vec3(&displacement, None));
        }
    }

    // One primitive per piece, each with its own index buffer and fabric material.
    let piece_count = result.pieces.len().max(1);
    let mut primitives: Vec<Value> = Vec::new();
    for piece_index in 0..piece_count {
        let mut indices: Vec<u32> = Vec::new();
        for (ti, tri) in triangles.iter().enumerate() {
            if triangle_pieces.get(ti).copied().unwrap_or(0) != piece_index {
                continue;
            }
            for &index in tri {
                if index >= usage {
                    return Err(MuslinError::Export(
                        "cannot export glTF: triangle index is out of range".to_owned(),
                    ));
                }
                indices.push(index);
            }
        }
        if indices.is_empty() {
            continue;
        }
        let mut index_data = Vec::with_capacity(indices.len() * 4);
        for index in &indices {
            index_data.extend_from_slice(&index.to_le_bytes());
        }
        let index_view = builder.push_view(&index_data, Some(34963));
        let index_accessor =
            builder.push_accessor(index_view, 5125, indices.len(), "SCALAR", None, None);
        let material = piece_materials
            .get(piece_index)
            .copied()
            .unwrap_or(0)
            .min(materials.len().saturating_sub(1));
        let mut primitive = json!({
            "attributes": attributes,
            "indices": index_accessor,
            "material": material,
            "mode": 4,
        });
        if target_count > 0 {
            let targets: Vec<Value> = target_accessors
                .iter()
                .map(|&accessor| json!({ "POSITION": accessor }))
                .collect();
            primitive["targets"] = json!(targets);
        }
        primitives.push(primitive);
    }
    if primitives.is_empty() {
        return Err(MuslinError::Export(
            "cannot export glTF: no triangles for any piece".to_owned(),
        ));
    }

    let mut mesh = json!({
        "name": "muslin_cloth",
        "primitives": primitives,
    });
    if target_count > 0 {
        mesh["weights"] = json!(vec![0.0f32; target_count]);
    }

    let mut root = json!({
        "asset": {
            "version": "2.0",
            "generator": format!("Muslin {}", result.muslin_version),
            "extras": {"meshState": options.mesh_state.as_str()},
        },
        "scene": 0,
        "scenes": [{"name": "Muslin", "nodes": [0]}],
        "nodes": [{"name": "muslin_cloth", "mesh": 0}],
        "meshes": [mesh],
        "materials": materials,
        "accessors": builder.accessors,
        "bufferViews": builder.views,
        "buffers": [{
            "byteLength": builder.bin.len(),
        }],
    });
    if sheen_used {
        root["extensionsUsed"] = json!(["KHR_materials_sheen"]);
    }
    if let Some(image_view) = texture_image_view {
        root["images"] = json!([{
            "name": "muslin_fabric_paint",
            "mimeType": "image/png",
            "bufferView": image_view,
        }]);
        root["textures"] = json!([{
            "name": "muslin_fabric_paint",
            "sampler": 0,
            "source": 0,
        }]);
        root["samplers"] = json!([{
            "magFilter": 9729,
            "minFilter": 9987,
            "wrapS": 10497,
            "wrapT": 10497,
        }]);
    }

    // Trims are separate nodes at the final pose. Thread and zipper teeth use a light accent
    // material. Trims follow the cloth in the app and renders; glTF exports their final pose.
    let mut trim_thread_material: Option<usize> = None;
    for trim in &result.trims {
        let vertices = trim.vertices.clone();
        if vertices.len() < 3 || trim.triangles.is_empty() {
            continue;
        }
        let normals = trim_vertex_normals(trim, &vertices);
        let position_accessor = builder.push_vec3(&vertices, Some(34962));
        let normal_accessor = builder.push_vec3(&normals, Some(34962));
        let attributes = json!({
            "POSITION": position_accessor,
            "NORMAL": normal_accessor,
        });
        let mut primitives = Vec::new();
        let body_material = if options.include_materials {
            let fabric_material = trim.material.material();
            let index = if let Some(&existing) = material_lookup.get(&fabric_material.name) {
                existing
            } else {
                let idx = materials.len();
                materials.push(build_material_json(&fabric_material));
                material_lookup.insert(fabric_material.name.clone(), idx);
                sheen_used = true;
                idx
            };
            index
        } else {
            0
        };
        for (is_thread, triangles) in [(false, &trim.triangles), (true, &trim.thread_triangles)] {
            if triangles.is_empty() {
                continue;
            }
            let mut indices: Vec<u32> = Vec::with_capacity(triangles.len() * 3);
            for tri in triangles.iter() {
                indices.extend_from_slice(tri);
            }
            let mut index_data = Vec::with_capacity(indices.len() * 4);
            for index in &indices {
                index_data.extend_from_slice(&index.to_le_bytes());
            }
            let view = builder.push_view(&index_data, Some(34963));
            let accessor = builder.push_accessor(view, 5125, indices.len(), "SCALAR", None, None);
            let material = if is_thread {
                *trim_thread_material.get_or_insert_with(|| {
                    if let Some(&existing) = material_lookup.get("trim_thread") {
                        return existing;
                    }
                    let idx = materials.len();
                    materials.push(json!({
                        "name": "trim_thread",
                        "doubleSided": true,
                        "pbrMetallicRoughness": {
                            "baseColorFactor": [0.86, 0.84, 0.76, 1.0],
                            "metallicFactor": 0.15,
                            "roughnessFactor": 0.55,
                        }
                    }));
                    material_lookup.insert("trim_thread".to_owned(), idx);
                    idx
                })
            } else {
                body_material
            };
            primitives.push(json!({
                "attributes": attributes,
                "indices": accessor,
                "material": material,
                "mode": 4,
            }));
        }
        if primitives.is_empty() {
            continue;
        }
        let mesh_index = root["meshes"].as_array().map(|a| a.len()).unwrap_or(1);
        let node_index = root["nodes"].as_array().map(|a| a.len()).unwrap_or(1);
        let mesh = json!({
            "name": format!("trim_{}", trim.id),
            "primitives": primitives,
        });
        root["meshes"].as_array_mut().unwrap().push(mesh);
        root["nodes"]
            .as_array_mut()
            .unwrap()
            .push(json!({"name": format!("trim_{}", trim.id), "mesh": mesh_index}));
        root["scenes"][0]["nodes"]
            .as_array_mut()
            .unwrap()
            .push(json!(node_index));
    }
    if !result.trims.is_empty() {
        root["meshes"] = json!(root["meshes"]);
        root["nodes"] = json!(root["nodes"]);
        root["materials"] = json!(materials);
        if sheen_used {
            root["extensionsUsed"] = json!(["KHR_materials_sheen"]);
        }
    }

    // Buttonholes are stitched frames at the final pose, in the thread accent material.
    for hole in &result.buttonholes {
        let vertices = &hole.vertices;
        if vertices.len() < 3 || hole.triangles.is_empty() {
            continue;
        }
        let normals = trim_vertex_normals_empty(vertices, &hole.triangles);
        let position_accessor = builder.push_vec3(vertices, Some(34962));
        let normal_accessor = builder.push_vec3(&normals, Some(34962));
        let mut indices: Vec<u32> = Vec::with_capacity(hole.triangles.len() * 3);
        for tri in &hole.triangles {
            indices.extend_from_slice(tri);
        }
        let mut index_data = Vec::with_capacity(indices.len() * 4);
        for index in &indices {
            index_data.extend_from_slice(&index.to_le_bytes());
        }
        let view = builder.push_view(&index_data, Some(34963));
        let accessor = builder.push_accessor(view, 5125, indices.len(), "SCALAR", None, None);
        let material = *trim_thread_material.get_or_insert_with(|| {
            if let Some(&existing) = material_lookup.get("trim_thread") {
                return existing;
            }
            let idx = materials.len();
            materials.push(json!({
                "name": "trim_thread",
                "doubleSided": true,
                "pbrMetallicRoughness": {
                    "baseColorFactor": [0.86, 0.84, 0.76, 1.0],
                    "metallicFactor": 0.15,
                    "roughnessFactor": 0.55,
                }
            }));
            material_lookup.insert("trim_thread".to_owned(), idx);
            idx
        });
        let mesh_index = root["meshes"].as_array().map(|a| a.len()).unwrap_or(1);
        let node_index = root["nodes"].as_array().map(|a| a.len()).unwrap_or(1);
        let mesh = json!({
            "name": format!("buttonhole_{}", hole.id),
            "primitives": [{
                "attributes": {
                    "POSITION": position_accessor,
                    "NORMAL": normal_accessor,
                },
                "indices": accessor,
                "material": material,
                "mode": 4,
            }],
        });
        root["meshes"].as_array_mut().unwrap().push(mesh);
        root["nodes"]
            .as_array_mut()
            .unwrap()
            .push(json!({"name": format!("buttonhole_{}", hole.id), "mesh": mesh_index}));
        root["scenes"][0]["nodes"]
            .as_array_mut()
            .unwrap()
            .push(json!(node_index));
    }
    if !result.buttonholes.is_empty() {
        root["materials"] = json!(materials);
    }

    // Skeleton nodes, inverse bind matrices, and the skin binding the cloth node.
    let mut joint_node_base: Option<usize> = None;
    let mut secondary_node_base: Option<usize> = None;
    if let Some(rig) = rig_data {
        let base = root["nodes"].as_array().map(|a| a.len()).unwrap_or(1);
        joint_node_base = Some(base);
        let mut joint_nodes: Vec<Value> = rig
            .joints
            .iter()
            .map(|joint| {
                json!({
                    "name": format!("joint_{}", joint.name),
                    "translation": joint.local_translation_m,
                })
            })
            .collect();
        for (index, joint) in rig.joints.iter().enumerate() {
            if let Some(parent) = joint.parent {
                if let Some(parent_node) = joint_nodes.get_mut(parent) {
                    let mut children = parent_node
                        .get("children")
                        .and_then(|c| c.as_array())
                        .cloned()
                        .unwrap_or_default();
                    children.push(json!(base + index));
                    parent_node["children"] = json!(children);
                }
            }
        }
        let root_joint = rig
            .joints
            .iter()
            .position(|joint| joint.parent.is_none())
            .unwrap_or(0);
        let mut ibm_data = Vec::with_capacity(rig.skin_joints.len() * 64);
        for &joint_index in &rig.skin_joints {
            let rest = &rig.joints[joint_index].rest_position_m;
            let matrix: [f32; 16] = [
                1.0,
                0.0,
                0.0,
                0.0,
                0.0,
                1.0,
                0.0,
                0.0,
                0.0,
                0.0,
                1.0,
                0.0,
                -rest[0] as f32,
                -rest[1] as f32,
                -rest[2] as f32,
                1.0,
            ];
            for value in matrix {
                ibm_data.extend_from_slice(&value.to_le_bytes());
            }
        }
        let ibm_view = builder.push_view(&ibm_data, None);
        let ibm_accessor =
            builder.push_accessor(ibm_view, 5126, rig.skin_joints.len(), "MAT4", None, None);
        let joint_nodes_refs: Vec<usize> =
            rig.skin_joints.iter().map(|&joint| base + joint).collect();
        root["nodes"].as_array_mut().unwrap().extend(joint_nodes);
        root["scenes"][0]["nodes"]
            .as_array_mut()
            .unwrap()
            .push(json!(base + root_joint));
        root["nodes"][0]["skin"] = json!(0);
        root["skins"] = json!([{
            "name": "muslin_rig",
            "joints": joint_nodes_refs,
            "skeleton": base + root_joint,
            "inverseBindMatrices": ibm_accessor,
        }]);
        if let Some(secondary) = rig.secondary_rig.as_deref() {
            // Second (shorter) skeleton for clips retargeted onto it: joint nodes only,
            // animated by the secondary rig's clips below; the cloth skin stays on the main rig.
            let sbase = root["nodes"].as_array().map(|a| a.len()).unwrap_or(1);
            secondary_node_base = Some(sbase);
            let mut snodes: Vec<Value> = secondary
                .joints
                .iter()
                .map(|joint| {
                    json!({
                        "name": format!("secondary_joint_{}", joint.name),
                        "translation": joint.local_translation_m,
                    })
                })
                .collect();
            for (index, joint) in secondary.joints.iter().enumerate() {
                if let Some(parent) = joint.parent {
                    if let Some(parent_node) = snodes.get_mut(parent) {
                        let mut children = parent_node
                            .get("children")
                            .and_then(|c| c.as_array())
                            .cloned()
                            .unwrap_or_default();
                        children.push(json!(sbase + index));
                        parent_node["children"] = json!(children);
                    }
                }
            }
            let sroot = secondary
                .joints
                .iter()
                .position(|joint| joint.parent.is_none())
                .unwrap_or(0);
            root["nodes"].as_array_mut().unwrap().extend(snodes);
            root["scenes"][0]["nodes"]
                .as_array_mut()
                .unwrap()
                .push(json!(sbase + sroot));
        }
        root["accessors"] = json!(builder.accessors);
        root["bufferViews"] = json!(builder.views);
    }

    if target_count > 0 {
        let mut times_data = Vec::with_capacity(frames.len() * 4);
        let mut min_time = f32::INFINITY;
        let mut max_time = f32::NEG_INFINITY;
        for (time_s, _) in &frames {
            let t = *time_s as f32;
            min_time = min_time.min(t);
            max_time = max_time.max(t);
            times_data.extend_from_slice(&t.to_le_bytes());
        }
        let times_view = builder.push_view(&times_data, None);
        let times_accessor = builder.push_accessor(
            times_view,
            5126,
            frames.len(),
            "SCALAR",
            Some(vec![min_time]),
            Some(vec![max_time]),
        );
        // One-hot weights: frame k selects morph target k. STEP interpolation holds the pose
        // between captured frames without blending unrelated shapes.
        let mut weights_data = Vec::with_capacity(frames.len() * target_count * 4);
        for k in 0..frames.len() {
            for j in 0..target_count {
                let weight = if k == j { 1.0f32 } else { 0.0f32 };
                weights_data.extend_from_slice(&weight.to_le_bytes());
            }
        }
        let weights_view = builder.push_view(&weights_data, None);
        let weights_accessor = builder.push_accessor(
            weights_view,
            5126,
            frames.len() * target_count,
            "SCALAR",
            None,
            None,
        );
        let mut animations: Vec<Value> = vec![json!({
            "name": "cloth_baked",
            "samplers": [{
                "input": times_accessor,
                "output": weights_accessor,
                "interpolation": "STEP",
            }],
            "channels": [{
                "sampler": 0,
                "target": {"node": 0, "path": "weights"},
            }],
        })];
        if let (Some(rig), Some(base)) = (rig_data, joint_node_base) {
            for clip in &rig.clips {
                push_rig_clip_animation(
                    &mut builder,
                    clip,
                    base,
                    &mut animations,
                    Some((weights_accessor, frames.len())),
                );
            }
            if let (Some(sbase), Some(secondary)) =
                (secondary_node_base, rig.secondary_rig.as_deref())
            {
                for clip in &secondary.clips {
                    push_rig_clip_animation(&mut builder, clip, sbase, &mut animations, None);
                }
            }
        }
        root["animations"] = json!(animations);
        // Refresh the JSON arrays after the animation accessors were added.
        root["accessors"] = json!(builder.accessors);
        root["bufferViews"] = json!(builder.views);
    }
    // Refresh the JSON arrays after all accessors and views were added.
    root["accessors"] = json!(builder.accessors);
    root["bufferViews"] = json!(builder.views);
    root["materials"] = json!(materials);
    // The buffer length changed while adding animation and trim views.
    root["buffers"][0]["byteLength"] = json!(builder.bin.len());
    Ok((root, builder.bin))
}

/// Push one rig clip as a glTF animation targeting joint nodes at `base`. Eased segments are
/// baked to dense linear samples, keeping the exported glTF valid. When `cloth_weights` is
/// given and the clip timeline matches the captured frames, the cloth morph is keyed on the
/// same timeline.
fn push_rig_clip_animation(
    builder: &mut GltfBuilder,
    clip: &crate::rig::RigClip,
    base: usize,
    animations: &mut Vec<Value>,
    cloth_weights: Option<(usize, usize)>,
) {
    let baked = crate::rig::bake_clip_for_export(clip);
    let mut clip_times: Vec<f64> = baked.times_s.clone();
    for pair in clip_times.windows(2) {
        if pair[1] <= pair[0] {
            clip_times = Vec::new();
            break;
        }
    }
    if clip_times.len() < 2 {
        return;
    }
    let mut times_data = Vec::with_capacity(clip_times.len() * 4);
    let mut min_t = f32::INFINITY;
    let mut max_t = f32::NEG_INFINITY;
    for t in &clip_times {
        let tf = *t as f32;
        min_t = min_t.min(tf);
        max_t = max_t.max(tf);
        times_data.extend_from_slice(&tf.to_le_bytes());
    }
    let times_view = builder.push_view(&times_data, None);
    let clip_input = builder.push_accessor(
        times_view,
        5126,
        clip_times.len(),
        "SCALAR",
        Some(vec![min_t]),
        Some(vec![max_t]),
    );
    let mut samplers: Vec<Value> = Vec::new();
    let mut channels: Vec<Value> = Vec::new();
    let mut push_sampler = |output: usize, interpolation: &str, node: usize, path: &str| {
        let sampler = samplers.len();
        samplers.push(json!({
            "input": clip_input,
            "output": output,
            "interpolation": interpolation,
        }));
        channels.push(json!({
            "sampler": sampler,
            "target": {"node": node, "path": path},
        }));
    };
    for track in &baked.tracks {
        if track.rotations.len() != baked.times_s.len() {
            continue;
        }
        let mut rotation_data = Vec::with_capacity(track.rotations.len() * 16);
        for q in &track.rotations {
            for &value in q {
                rotation_data.extend_from_slice(&(value as f32).to_le_bytes());
            }
        }
        let rotation_view = builder.push_view(&rotation_data, None);
        let rotation_accessor = builder.push_accessor(
            rotation_view,
            5126,
            track.rotations.len(),
            "VEC4",
            None,
            None,
        );
        push_sampler(rotation_accessor, "LINEAR", base + track.joint, "rotation");
        if !track.translations.is_empty() && track.translations.len() == baked.times_s.len() {
            let mut translation_data = Vec::with_capacity(track.translations.len() * 12);
            for t in &track.translations {
                for &value in t {
                    translation_data.extend_from_slice(&(value as f32).to_le_bytes());
                }
            }
            let translation_view = builder.push_view(&translation_data, None);
            let translation_accessor = builder.push_accessor(
                translation_view,
                5126,
                track.translations.len(),
                "VEC3",
                None,
                None,
            );
            push_sampler(
                translation_accessor,
                "LINEAR",
                base + track.joint,
                "translation",
            );
        }
    }
    if let Some((weights_accessor, frame_count)) = cloth_weights {
        if clip_times.len() == frame_count {
            push_sampler(weights_accessor, "STEP", 0, "weights");
        }
    }
    if channels.is_empty() {
        return;
    }
    // Keep the authored clip name; if a secondary clip adds the same name as an existing
    // animation, suffix it so viewers can tell them apart.
    let mut name = clip.name.clone();
    if animations.iter().any(|a| a["name"] == name) {
        name = format!("{name}_secondary");
    }
    animations.push(json!({
        "name": name,
        "samplers": samplers,
        "channels": channels,
    }));
}

fn base64_encode(bytes: &[u8]) -> String {
    const TABLE: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(bytes.len().div_ceil(3) * 4);
    for chunk in bytes.chunks(3) {
        let b0 = chunk[0] as u32;
        let b1 = if chunk.len() > 1 { chunk[1] as u32 } else { 0 };
        let b2 = if chunk.len() > 2 { chunk[2] as u32 } else { 0 };
        let value = (b0 << 16) | (b1 << 8) | b2;
        out.push(TABLE[((value >> 18) & 63) as usize] as char);
        out.push(TABLE[((value >> 12) & 63) as usize] as char);
        if chunk.len() > 1 {
            out.push(TABLE[((value >> 6) & 63) as usize] as char);
        } else {
            out.push('=');
        }
        if chunk.len() > 2 {
            out.push(TABLE[(value & 63) as usize] as char);
        } else {
            out.push('=');
        }
    }
    out
}

/// Build a glTF 2.0 JSON document with the binary buffer embedded as a base64 data URI.
pub fn export_gltf_string(result: &SimulationResult, options: &GltfOptions) -> Result<String> {
    let (mut document, bin) = build_document(result, options)?;
    let uri = format!(
        "data:application/octet-stream;base64,{}",
        base64_encode(&bin)
    );
    document["buffers"][0]["uri"] = json!(uri);
    let text = serde_json::to_string(&document)
        .map_err(|err| MuslinError::Export(format!("cannot serialise glTF JSON: {err}")))?;
    Ok(text)
}

/// Build a binary glTF (GLB) container.
pub fn export_glb_bytes(result: &SimulationResult, options: &GltfOptions) -> Result<Vec<u8>> {
    let (document, bin) = build_document(result, options)?;
    let mut json_bytes = serde_json::to_vec(&document)
        .map_err(|err| MuslinError::Export(format!("cannot serialise glTF JSON: {err}")))?;
    while json_bytes.len() % 4 != 0 {
        json_bytes.push(b' ');
    }
    let mut bin_bytes = bin;
    while bin_bytes.len() % 4 != 0 {
        bin_bytes.push(0);
    }
    let total_length = 12 + 8 + json_bytes.len() + 8 + bin_bytes.len();
    let total_u32 = u32::try_from(total_length)
        .map_err(|_| MuslinError::Export("GLB output is too large".to_owned()))?;
    let mut out = Vec::with_capacity(total_length);
    out.extend_from_slice(b"glTF");
    out.extend_from_slice(&2u32.to_le_bytes());
    out.extend_from_slice(&total_u32.to_le_bytes());
    out.extend_from_slice(&(json_bytes.len() as u32).to_le_bytes());
    out.extend_from_slice(b"JSON");
    out.extend_from_slice(&json_bytes);
    out.extend_from_slice(&(bin_bytes.len() as u32).to_le_bytes());
    out.extend_from_slice(b"BIN\0");
    out.extend_from_slice(&bin_bytes);
    Ok(out)
}

/// Build a glTF 2.0 JSON string with a baked fabric-paint PNG embedded in the buffer as the
/// cloth material's `baseColorTexture`.
pub fn export_gltf_string_with_texture(
    result: &SimulationResult,
    options: &GltfOptions,
    paint: &crate::texture::FabricPaint,
) -> Result<String> {
    let (mut document, bin) = build_document_with_texture(result, options, Some(paint))?;
    let uri = format!(
        "data:application/octet-stream;base64,{}",
        base64_encode(&bin)
    );
    document["buffers"][0]["uri"] = json!(uri);
    let text = serde_json::to_string(&document)
        .map_err(|err| MuslinError::Export(format!("cannot serialise glTF JSON: {err}")))?;
    Ok(text)
}

/// Build a GLB container with a baked fabric-paint PNG embedded as the cloth baseColorTexture.
pub fn export_glb_bytes_with_texture(
    result: &SimulationResult,
    options: &GltfOptions,
    paint: &crate::texture::FabricPaint,
) -> Result<Vec<u8>> {
    let (document, bin) = build_document_with_texture(result, options, Some(paint))?;
    let mut json_bytes = serde_json::to_vec(&document)
        .map_err(|err| MuslinError::Export(format!("cannot serialise glTF JSON: {err}")))?;
    while json_bytes.len() % 4 != 0 {
        json_bytes.push(b' ');
    }
    let mut bin_bytes = bin;
    while bin_bytes.len() % 4 != 0 {
        bin_bytes.push(0);
    }
    let total_length = 12 + 8 + json_bytes.len() + 8 + bin_bytes.len();
    let total_u32 = u32::try_from(total_length)
        .map_err(|_| MuslinError::Export("GLB output is too large".to_owned()))?;
    let mut out = Vec::with_capacity(total_length);
    out.extend_from_slice(b"glTF");
    out.extend_from_slice(&2u32.to_le_bytes());
    out.extend_from_slice(&total_u32.to_le_bytes());
    out.extend_from_slice(&(json_bytes.len() as u32).to_le_bytes());
    out.extend_from_slice(b"JSON");
    out.extend_from_slice(&json_bytes);
    out.extend_from_slice(&(bin_bytes.len() as u32).to_le_bytes());
    out.extend_from_slice(b"BIN\0");
    out.extend_from_slice(&bin_bytes);
    Ok(out)
}

/// Write a textured `.gltf` file and return bytes written.
pub fn write_gltf_with_texture(
    result: &SimulationResult,
    path: &Path,
    options: &GltfOptions,
    paint: &crate::texture::FabricPaint,
) -> Result<usize> {
    let text = export_gltf_string_with_texture(result, options, paint)?;
    write_bytes(path, text.as_bytes())
}

/// Write a textured `.glb` file and return bytes written.
pub fn write_glb_with_texture(
    result: &SimulationResult,
    path: &Path,
    options: &GltfOptions,
    paint: &crate::texture::FabricPaint,
) -> Result<usize> {
    let bytes = export_glb_bytes_with_texture(result, options, paint)?;
    write_bytes(path, &bytes)
}

/// Write a `.gltf` file and return the number of bytes written.
pub fn write_gltf(result: &SimulationResult, path: &Path, options: &GltfOptions) -> Result<usize> {
    let text = export_gltf_string(result, options)?;
    write_bytes(path, text.as_bytes())
}

/// Write a `.glb` file and return the number of bytes written.
pub fn write_glb(result: &SimulationResult, path: &Path, options: &GltfOptions) -> Result<usize> {
    let bytes = export_glb_bytes(result, options)?;
    write_bytes(path, &bytes)
}

fn write_bytes(path: &Path, bytes: &[u8]) -> Result<usize> {
    if let Some(parent) = path.parent() {
        if !parent.as_os_str().is_empty() {
            fs::create_dir_all(parent)?;
        }
    }
    fs::write(path, bytes)?;
    Ok(bytes.len())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::decimate::RemeshMode;
    use crate::fabric::FabricKind;
    use crate::sim::{simulate, simulate_with_frames, SimConfig};
    use crate::templates::{create_pattern, TemplateKind};

    fn framed_result() -> SimulationResult {
        let pattern = create_pattern(TemplateKind::Panel, None);
        let config = SimConfig {
            steps: 6,
            spacing_mm: 50.0,
            ..SimConfig::default()
        };
        simulate_with_frames(&pattern, &config, 2, |_| {}).unwrap()
    }

    fn primitive_index_total(doc: &Value) -> usize {
        doc["meshes"][0]["primitives"]
            .as_array()
            .unwrap()
            .iter()
            .map(|p| {
                let accessor = p["indices"].as_u64().unwrap() as usize;
                doc["accessors"][accessor]["count"].as_u64().unwrap() as usize
            })
            .sum()
    }

    #[test]
    fn gltf_json_has_per_piece_primitives_materials_uvs_colours_and_morph_animation() {
        let result = framed_result();
        assert_eq!(result.frames.len(), 4);
        let text = export_gltf_string(&result, &GltfOptions::default()).unwrap();
        let doc: Value = serde_json::from_str(&text).unwrap();
        assert_eq!(doc["asset"]["version"], "2.0");
        assert!(doc["buffers"][0]["uri"]
            .as_str()
            .unwrap()
            .starts_with("data:application/octet-stream;base64,"));
        let attrs = &doc["meshes"][0]["primitives"][0]["attributes"];
        assert!(attrs["POSITION"].is_number());
        assert!(attrs["NORMAL"].is_number());
        assert!(attrs["TEXCOORD_0"].is_number());
        assert!(attrs["COLOR_0"].is_number());
        assert_eq!(doc["meshes"][0]["primitives"].as_array().unwrap().len(), 1);
        assert!(doc["materials"][0]["pbrMetallicRoughness"]["baseColorFactor"].is_array());
        assert_eq!(
            doc["materials"][0]["pbrMetallicRoughness"]["metallicFactor"],
            0.0
        );
        assert!(doc["materials"][0]["extensions"]["KHR_materials_sheen"].is_object());
        assert_eq!(doc["extensionsUsed"][0], "KHR_materials_sheen");
        let target_count = result.frames.len();
        let targets = doc["meshes"][0]["primitives"][0]["targets"]
            .as_array()
            .unwrap();
        assert_eq!(targets.len(), target_count);
        let animation = &doc["animations"][0];
        assert_eq!(animation["channels"][0]["target"]["path"], "weights");
        let output_accessor = animation["samplers"][0]["output"].as_u64().unwrap() as usize;
        let output = &doc["accessors"][output_accessor];
        assert_eq!(
            output["count"].as_u64().unwrap() as usize,
            result.frames.len() * target_count
        );
        let position_accessor = attrs["POSITION"].as_u64().unwrap() as usize;
        assert_eq!(
            doc["accessors"][position_accessor]["count"]
                .as_u64()
                .unwrap() as usize,
            result.positions_m.len()
        );
        assert_eq!(primitive_index_total(&doc), result.triangles.len() * 3);
    }

    #[test]
    fn drape_uses_one_primitive_and_fabric_material_per_piece() {
        let pattern = create_pattern(TemplateKind::Drape, None);
        let mut config = SimConfig {
            steps: 4,
            spacing_mm: 55.0,
            fabric: FabricKind::Denim,
            ..SimConfig::default()
        };
        // Assign a second fabric to the back piece.
        config
            .piece_fabrics
            .insert("back".to_owned(), FabricKind::Silk);
        let result = simulate(&pattern, &config).unwrap();
        let text = export_gltf_string(&result, &GltfOptions::default()).unwrap();
        let doc: Value = serde_json::from_str(&text).unwrap();
        let primitives = doc["meshes"][0]["primitives"].as_array().unwrap();
        assert_eq!(primitives.len(), 2);
        assert_eq!(doc["materials"].as_array().unwrap().len(), 2);
        let names: Vec<&str> = doc["materials"]
            .as_array()
            .unwrap()
            .iter()
            .map(|m| m["name"].as_str().unwrap())
            .collect();
        assert!(names.contains(&"fabric_denim"));
        assert!(names.contains(&"fabric_silk"));
        assert_ne!(primitives[0]["material"], primitives[1]["material"]);
    }

    #[test]
    fn decimated_gltf_is_static_and_reports_fewer_indices() {
        let result = framed_result();
        let options = GltfOptions {
            process: MeshProcessOptions {
                decimate_triangles: Some(20),
                remesh: RemeshMode::None,
                target_edge_mm: None,
            },
            ..GltfOptions::default()
        };
        let text = export_gltf_string(&result, &options).unwrap();
        let doc: Value = serde_json::from_str(&text).unwrap();
        assert!(doc.get("animations").is_none());
        let indices = primitive_index_total(&doc);
        // Seam and boundary preservation can stop decimation above the requested budget; the
        // output must still be smaller than the source mesh.
        assert!(indices < result.triangles.len() * 3, "indices {indices}");
        assert!(indices > 0);
        assert!(doc["meshes"][0]["primitives"][0].get("targets").is_none());
    }

    #[test]
    fn gltf_static_export_omits_animation_when_requested() {
        let result = framed_result();
        let options = GltfOptions {
            include_animation: false,
            ..GltfOptions::default()
        };
        let text = export_gltf_string(&result, &options).unwrap();
        let doc: Value = serde_json::from_str(&text).unwrap();
        assert!(doc.get("animations").is_none());
        assert!(doc["meshes"][0]["primitives"][0].get("targets").is_none());
        let plain = simulate(
            &create_pattern(TemplateKind::Panel, None),
            &SimConfig {
                steps: 2,
                spacing_mm: 50.0,
                ..SimConfig::default()
            },
        )
        .unwrap();
        let text = export_gltf_string(&plain, &GltfOptions::default()).unwrap();
        let doc: Value = serde_json::from_str(&text).unwrap();
        assert!(doc.get("animations").is_none());
    }

    #[test]
    fn glb_container_is_valid_and_aligned() {
        let result = framed_result();
        let glb = export_glb_bytes(&result, &GltfOptions::default()).unwrap();
        assert_eq!(&glb[0..4], b"glTF");
        assert_eq!(u32::from_le_bytes(glb[4..8].try_into().unwrap()), 2);
        assert_eq!(
            u32::from_le_bytes(glb[8..12].try_into().unwrap()) as usize,
            glb.len()
        );
        let json_len = u32::from_le_bytes(glb[12..16].try_into().unwrap()) as usize;
        assert_eq!(&glb[16..20], b"JSON");
        assert_eq!(json_len % 4, 0);
        let json_bytes = &glb[20..20 + json_len];
        let doc: Value = serde_json::from_slice(json_bytes).unwrap();
        let bin_offset = 20 + json_len;
        let bin_len =
            u32::from_le_bytes(glb[bin_offset..bin_offset + 4].try_into().unwrap()) as usize;
        assert_eq!(&glb[bin_offset + 4..bin_offset + 8], b"BIN\0");
        assert_eq!(bin_len % 4, 0);
        assert_eq!(bin_offset + 8 + bin_len, glb.len());
        assert_eq!(
            doc["buffers"][0]["byteLength"].as_u64().unwrap() as usize,
            bin_len
        );
        assert!(doc["buffers"][0].get("uri").is_none());
        // All buffer views stay inside the binary chunk.
        for view in doc["bufferViews"].as_array().unwrap() {
            let offset = view["byteOffset"].as_u64().unwrap() as usize;
            let length = view["byteLength"].as_u64().unwrap() as usize;
            assert!(offset + length <= bin_len);
        }
    }
}
