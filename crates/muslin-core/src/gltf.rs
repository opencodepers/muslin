//! glTF 2.0 and GLB exporter with UVs, per-piece vertex colours, and baked morph-target
//! animation from captured simulation frames.
//!
//! The writer is dependency-free apart from `serde_json` for the JSON document. `.gltf` files
//! embed their binary buffer as a base64 data URI so they are a single portable file. `.glb`
//! files store the same JSON and binary buffer in a standard binary container. Animation is
//! baked as one morph target per captured frame with STEP weight keys, so no runtime solver or
//! skinning rig is required in the viewer.

use crate::error::{MuslinError, Result};
use crate::math::Vec3;
use crate::retopo::retopologize;
use crate::retopo::smooth_normals;
use crate::sim::SimulationResult;
use serde_json::{json, Value};
use std::fs;
use std::path::Path;

/// Options for glTF/GLB export.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct GltfOptions {
    /// Include the shelf-packed UV layout when pattern positions are available.
    pub include_uvs: bool,
    /// Include baked morph-target animation when the result has captured frames.
    pub include_animation: bool,
    /// Include per-piece vertex colours (`COLOR_0`).
    pub include_colors: bool,
}

impl Default for GltfOptions {
    fn default() -> Self {
        Self {
            include_uvs: true,
            include_animation: true,
            include_colors: true,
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

fn build_document(result: &SimulationResult, options: &GltfOptions) -> Result<(Value, Vec<u8>)> {
    result.validate()?;
    let vertex_count = result.positions_m.len();
    let usage = u32::try_from(vertex_count)
        .map_err(|_| MuslinError::Export("too many vertices for glTF indices".to_owned()))?;
    let normals = smooth_normals(result);
    let uvs = if options.include_uvs && !result.pattern_positions_mm.is_empty() {
        Some(retopologize(result)?.uvs)
    } else {
        None
    };
    let frames = if options.include_animation {
        &result.frames
    } else {
        &[][..]
    };
    for frame in frames {
        if frame.positions_m.len() != vertex_count {
            return Err(MuslinError::Export(
                "cannot export animation: frame vertex count does not match the mesh".to_owned(),
            ));
        }
    }

    let mut builder = GltfBuilder::new();
    let position_accessor = builder.push_vec3(&result.positions_m, Some(34962));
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
        let mut colors = vec![[0.72f32, 0.26, 0.20, 1.0]; vertex_count];
        for (piece_index, piece) in result.pieces.iter().enumerate() {
            let color = PIECE_COLORS[piece_index % PIECE_COLORS.len()];
            for slot in colors
                .iter_mut()
                .take(piece.particle_range[1].min(vertex_count))
                .skip(piece.particle_range[0])
            {
                *slot = color;
            }
        }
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

    // Indices: keep counter-clockwise winding from the solver.
    let mut indices = Vec::with_capacity(result.triangles.len() * 3);
    for triangle in &result.triangles {
        for &index in triangle {
            if index >= usage {
                return Err(MuslinError::Export(
                    "cannot export glTF: triangle index is out of range".to_owned(),
                ));
            }
            indices.push(index);
        }
    }
    let mut index_data = Vec::with_capacity(indices.len() * 4);
    for index in &indices {
        index_data.extend_from_slice(&index.to_le_bytes());
    }
    let index_view = builder.push_view(&index_data, Some(34963));
    let index_accessor =
        builder.push_accessor(index_view, 5125, indices.len(), "SCALAR", None, None);

    let mut primitive = json!({
        "attributes": attributes,
        "indices": index_accessor,
        "material": 0,
        "mode": 4,
    });

    let mut target_count = 0usize;
    if !frames.is_empty() {
        target_count = frames.len();
        let mut targets = Vec::with_capacity(target_count);
        for frame in frames {
            let displacement: Vec<Vec3> = frame
                .positions_m
                .iter()
                .zip(&result.positions_m)
                .map(|(p, base)| *p - *base)
                .collect();
            let accessor = builder.push_vec3(&displacement, None);
            targets.push(json!({ "POSITION": accessor }));
        }
        primitive["targets"] = json!(targets);
    }

    let mut mesh = json!({
        "name": "muslin_cloth",
        "primitives": [primitive],
    });
    if target_count > 0 {
        mesh["weights"] = json!(vec![0.0f32; target_count]);
    }

    let mut root = json!({
        "asset": {
            "version": "2.0",
            "generator": format!("Muslin {}", result.muslin_version),
        },
        "scene": 0,
        "scenes": [{"name": "Muslin", "nodes": [0]}],
        "nodes": [{"name": "muslin_cloth", "mesh": 0}],
        "meshes": [mesh],
        "materials": [{
            "name": "muslin_cloth",
            "doubleSided": true,
            "pbrMetallicRoughness": {
                "baseColorFactor": [1.0, 1.0, 1.0, 1.0],
                "metallicFactor": 0.0,
                "roughnessFactor": 0.85,
            },
        }],
        "accessors": builder.accessors,
        "bufferViews": builder.views,
        "buffers": [{
            "byteLength": builder.bin.len(),
        }],
    });

    if target_count > 0 {
        let mut times_data = Vec::with_capacity(frames.len() * 4);
        let mut min_time = f32::INFINITY;
        let mut max_time = f32::NEG_INFINITY;
        for frame in frames {
            let t = frame.simulated_time_s as f32;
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
        root["animations"] = json!([{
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
        }]);
        // Refresh the JSON arrays after the animation accessors were added.
        root["accessors"] = json!(builder.accessors);
        root["bufferViews"] = json!(builder.views);
    }
    // The buffer length changed while adding animation views.
    root["buffers"][0]["byteLength"] = json!(builder.bin.len());
    Ok((root, builder.bin))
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

    #[test]
    fn gltf_json_has_mesh_uvs_colours_and_morph_animation() {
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
        let targets = doc["meshes"][0]["primitives"][0]["targets"]
            .as_array()
            .unwrap();
        assert_eq!(targets.len(), result.frames.len());
        let animation = &doc["animations"][0];
        assert_eq!(animation["channels"][0]["target"]["path"], "weights");
        let output_accessor = animation["samplers"][0]["output"].as_u64().unwrap() as usize;
        let output = &doc["accessors"][output_accessor];
        assert_eq!(
            output["count"].as_u64().unwrap() as usize,
            result.frames.len() * result.frames.len()
        );
        let position_accessor = attrs["POSITION"].as_u64().unwrap() as usize;
        assert_eq!(
            doc["accessors"][position_accessor]["count"]
                .as_u64()
                .unwrap() as usize,
            result.positions_m.len()
        );
        let index_count = doc["accessors"][doc["meshes"][0]["primitives"][0]["indices"]
            .as_u64()
            .unwrap() as usize]["count"]
            .as_u64()
            .unwrap() as usize;
        assert_eq!(index_count, result.triangles.len() * 3);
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
