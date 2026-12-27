//! Manual UV edit (`Pattern::uv_edit`) carried into OBJ, glTF and GLB exports.

use muslin_core::export::{
    export_obj_frame_string, export_obj_frame_with_options, export_obj_with_options, ObjOptions,
};
use muslin_core::gltf::{export_glb_bytes, export_gltf_string, GltfOptions};
use muslin_core::sim::{simulate, simulate_with_frames, SimConfig};
use muslin_core::templates::{create_pattern, TemplateKind};
use muslin_core::uv::{compute_uv_layout, UvMethod};
use muslin_core::uv_edit::{mesh_edges, UvEditDocument};

fn panel_result() -> muslin_core::SimulationResult {
    let pattern = create_pattern(TemplateKind::Panel, None);
    let config = SimConfig {
        steps: 5,
        spacing_mm: 45.0,
        ..SimConfig::default()
    };
    simulate(&pattern, &config).unwrap()
}

fn panel_result_with_frames() -> muslin_core::SimulationResult {
    let pattern = create_pattern(TemplateKind::Panel, None);
    let config = SimConfig {
        steps: 4,
        spacing_mm: 45.0,
        ..SimConfig::default()
    };
    simulate_with_frames(&pattern, &config, 2, |_| {}).unwrap()
}

fn manual_document(result: &muslin_core::SimulationResult) -> UvEditDocument {
    let mut doc = UvEditDocument::new("panel", result);
    let edge = mesh_edges(result)[0];
    assert!(doc.mark_seam(result, edge.0, edge.1).unwrap());
    let (layout, _) = doc.clone().apply(result).unwrap();
    let islands = layout.islands.len();
    assert!(doc.move_island(0, 0.07, -0.03, islands).unwrap());
    if islands > 1 {
        assert!(doc.rotate_island(1, 15.0, islands).unwrap());
    }
    doc
}

fn obj_corner_uvs(text: &str) -> Vec<[f64; 2]> {
    let mut vts: Vec<[f64; 2]> = Vec::new();
    for line in text.lines() {
        if let Some(rest) = line.strip_prefix("vt ") {
            let mut parts = rest.split_whitespace();
            let u: f64 = parts.next().unwrap().parse().unwrap();
            let v: f64 = parts.next().unwrap().parse().unwrap();
            vts.push([u, v]);
        }
    }
    let mut out = Vec::new();
    for line in text.lines() {
        if let Some(rest) = line.strip_prefix("f ") {
            for corner in rest.split_whitespace() {
                let index: usize = corner.split('/').nth(1).unwrap().parse::<usize>().unwrap() - 1;
                out.push(vts[index]);
            }
        }
    }
    out
}

fn expected_corner_uvs(
    result: &muslin_core::SimulationResult,
    layout: &muslin_core::uv::UvLayout,
) -> Vec<[f64; 2]> {
    let mut out = Vec::new();
    for (ti, tri) in result.triangles.iter().enumerate() {
        let corner = layout
            .corner_uvs
            .as_ref()
            .and_then(|corners| corners.get(ti).copied())
            .unwrap_or(*tri);
        for slot in corner {
            out.push(layout.uvs[slot as usize]);
        }
    }
    out
}

fn sort_uvs(uvs: &[[f64; 2]]) -> Vec<(i64, i64)> {
    let mut out: Vec<(i64, i64)> = uvs
        .iter()
        .map(|uv| ((uv[0] * 1e5).round() as i64, (uv[1] * 1e5).round() as i64))
        .collect();
    out.sort_unstable();
    out
}

fn assert_uvs_match(got: &[[f64; 2]], want: &[[f64; 2]], label: &str) {
    assert_eq!(got.len(), want.len(), "{label}: triangle corner UV count");
    let got_sorted = sort_uvs(got);
    let want_sorted = sort_uvs(want);
    for (index, (g, w)) in got_sorted.iter().zip(&want_sorted).enumerate() {
        assert!(
            (g.0 - w.0).abs() <= 1 && (g.1 - w.1).abs() <= 1,
            "{label}: sorted corner UV {index} got {g:?} want {w:?}"
        );
    }
}

fn gltf_corner_uvs(document: &serde_json::Value, bin: &[u8]) -> Vec<[f64; 2]> {
    let mut out = Vec::new();
    for primitive in document["meshes"][0]["primitives"].as_array().unwrap() {
        let accessor_index = primitive["attributes"]["TEXCOORD_0"]
            .as_u64()
            .expect("TEXCOORD_0 accessor") as usize;
        let accessor = &document["accessors"][accessor_index];
        let view = &document["bufferViews"][accessor["bufferView"].as_u64().unwrap() as usize];
        let offset = view["byteOffset"].as_u64().unwrap_or(0) as usize;
        let count = accessor["count"].as_u64().unwrap() as usize;
        let mut uvs = Vec::with_capacity(count);
        for index in 0..count {
            let base = offset + index * 8;
            let u = f32::from_le_bytes(bin[base..base + 4].try_into().unwrap()) as f64;
            let v = f32::from_le_bytes(bin[base + 4..base + 8].try_into().unwrap()) as f64;
            uvs.push([u, v]);
        }
        let indices = primitive["indices"].as_u64().expect("indices accessor") as usize;
        let accessor = &document["accessors"][indices];
        let view = &document["bufferViews"][accessor["bufferView"].as_u64().unwrap() as usize];
        let offset = view["byteOffset"].as_u64().unwrap_or(0) as usize;
        let count = accessor["count"].as_u64().unwrap() as usize;
        let component = accessor["componentType"].as_u64().unwrap();
        for index in 0..count {
            let value = if component == 5123 {
                let base = offset + index * 2;
                u16::from_le_bytes(bin[base..base + 2].try_into().unwrap()) as usize
            } else {
                let base = offset + index * 4;
                u32::from_le_bytes(bin[base..base + 4].try_into().unwrap()) as usize
            };
            out.push(uvs[value]);
        }
    }
    out
}

fn base64_decode(text: &str) -> Vec<u8> {
    let table = |c: u8| -> u8 {
        match c {
            b'A'..=b'Z' => c - b'A',
            b'a'..=b'z' => c - b'a' + 26,
            b'0'..=b'9' => c - b'0' + 52,
            b'+' => 62,
            b'/' => 63,
            _ => 0,
        }
    };
    let bytes: Vec<u8> = text.bytes().filter(|b| !b.is_ascii_whitespace()).collect();
    let mut out = Vec::with_capacity(bytes.len() / 4 * 3);
    for chunk in bytes.chunks(4) {
        if chunk.len() < 2 {
            break;
        }
        let value = ((table(chunk[0]) as u32) << 18)
            | ((table(chunk[1]) as u32) << 12)
            | ((chunk.get(2).map(|&b| table(b) as u32).unwrap_or(0)) << 6)
            | (chunk.get(3).map(|&b| table(b) as u32).unwrap_or(0));
        out.push((value >> 16) as u8);
        if chunk.len() > 2 {
            out.push((value >> 8) as u8);
        }
        if chunk.len() > 3 {
            out.push(value as u8);
        }
    }
    out
}

fn glb_parts(bytes: &[u8]) -> (serde_json::Value, Vec<u8>) {
    assert_eq!(&bytes[0..4], b"glTF");
    let json_len = u32::from_le_bytes(bytes[12..16].try_into().unwrap()) as usize;
    let json: serde_json::Value =
        serde_json::from_slice(&bytes[20..20 + json_len]).expect("GLB JSON chunk");
    let bin_header = 20 + json_len;
    let bin_len =
        u32::from_le_bytes(bytes[bin_header..bin_header + 4].try_into().unwrap()) as usize;
    let bin = bytes[bin_header + 8..bin_header + 8 + bin_len].to_vec();
    (json, bin)
}

#[test]
fn manual_uv_edit_is_carried_into_obj_gltf_and_glb() {
    let result = panel_result();
    let doc = manual_document(&result);
    let expected = doc.exported_layout(&result).unwrap();
    let auto = compute_uv_layout(&result, UvMethod::SeamAware).unwrap();
    assert_ne!(
        expected.uvs, auto.uvs,
        "the manual edit must change the UV layout"
    );

    // OBJ
    let obj_options = ObjOptions {
        uv_edit: Some(doc.clone()),
        ..ObjOptions::default()
    };
    let obj = export_obj_with_options(&result, &obj_options).unwrap();
    assert!(obj.contains("# uv source: manual UV edit (Pattern::uv_edit)"));
    let want = expected_corner_uvs(&result, &expected);
    let obj_manual = obj_corner_uvs(&obj);
    assert_uvs_match(&obj_manual, &want, "OBJ manual");
    let auto_obj = export_obj_with_options(&result, &ObjOptions::default()).unwrap();
    assert!(!auto_obj.contains("# uv source: manual UV edit"));
    let obj_auto = obj_corner_uvs(&auto_obj);
    assert_ne!(
        obj_manual, obj_auto,
        "OBJ must differ from the automatic layout"
    );

    // glTF
    let gltf_options = GltfOptions {
        uv_edit: Some(doc.clone()),
        ..GltfOptions::default()
    };
    let gltf_text = export_gltf_string(&result, &gltf_options).unwrap();
    let gltf_doc: serde_json::Value = serde_json::from_str(&gltf_text).unwrap();
    let uri = gltf_doc["buffers"][0]["uri"].as_str().unwrap();
    let gltf_bin = base64_decode(
        uri.strip_prefix("data:application/octet-stream;base64,")
            .unwrap(),
    );
    let gltf_manual = gltf_corner_uvs(&gltf_doc, &gltf_bin);
    assert_uvs_match(&gltf_manual, &want, "glTF manual");
    let auto_gltf_text = export_gltf_string(&result, &GltfOptions::default()).unwrap();
    let auto_gltf_doc: serde_json::Value = serde_json::from_str(&auto_gltf_text).unwrap();
    let auto_uri = auto_gltf_doc["buffers"][0]["uri"].as_str().unwrap();
    let auto_bin = base64_decode(
        auto_uri
            .strip_prefix("data:application/octet-stream;base64,")
            .unwrap(),
    );
    let gltf_auto = gltf_corner_uvs(&auto_gltf_doc, &auto_bin);
    assert_ne!(
        gltf_manual, gltf_auto,
        "glTF must differ from the automatic layout"
    );

    // GLB
    let glb = export_glb_bytes(&result, &gltf_options).unwrap();
    let (glb_doc, glb_bin) = glb_parts(&glb);
    let glb_manual = gltf_corner_uvs(&glb_doc, &glb_bin);
    assert_uvs_match(&glb_manual, &want, "GLB manual");
    let auto_glb = export_glb_bytes(&result, &GltfOptions::default()).unwrap();
    let (auto_glb_doc, auto_glb_bin) = glb_parts(&auto_glb);
    assert_ne!(
        glb_manual,
        gltf_corner_uvs(&auto_glb_doc, &auto_glb_bin),
        "GLB must differ from the automatic layout"
    );
}

fn obj_counts(text: &str) -> (usize, usize, usize) {
    let vts = text.lines().filter(|l| l.starts_with("vt ")).count();
    let faces = text.lines().filter(|l| l.starts_with("f ")).count();
    (vts, faces, obj_corner_uvs(text).len())
}

#[test]
fn manual_uv_edit_is_kept_through_decimation_and_remesh() {
    let result = panel_result();
    let doc = manual_document(&result);
    let manual = doc.exported_layout(&result).unwrap();
    let target = result.triangles.len() / 2;
    let process = muslin_core::decimate::MeshProcessOptions {
        decimate_triangles: Some(target),
        ..Default::default()
    };

    // OBJ: the manual layout survives decimation with valid per-vertex UVs.
    let options = ObjOptions {
        uv_edit: Some(doc.clone()),
        process: process.clone(),
        ..ObjOptions::default()
    };
    let obj = export_obj_with_options(&result, &options).unwrap();
    assert!(obj.contains("# uv source: manual UV edit (Pattern::uv_edit)"));
    let (vts, faces, corners) = obj_counts(&obj);
    assert!(
        faces <= target + 4,
        "decimated faces {faces} target {target}"
    );
    assert!(faces < result.triangles.len());
    assert!(
        vts > 0 && vts <= faces * 3,
        "OBJ vt count {vts} for {faces} faces"
    );
    assert_eq!(corners, faces * 3);
    let obj_uvs = obj_corner_uvs(&obj);
    for uv in &obj_uvs {
        assert!(
            (0.0..=1.0).contains(&uv[0]) && (0.0..=1.0).contains(&uv[1]),
            "OBJ UV out of range: {uv:?}"
        );
        assert!(uv[0].is_finite() && uv[1].is_finite());
    }
    // Uncollapsed manual seam corners keep their exact manual UV.
    assert!(manual.uvs.iter().any(|want| obj_uvs
        .iter()
        .any(|got| (got[0] - want[0]).abs() < 1e-6 && (got[1] - want[1]).abs() < 1e-6)));
    // The decimated manual export differs from the automatic decimation of the same mesh.
    let auto = export_obj_with_options(
        &result,
        &ObjOptions {
            process: process.clone(),
            ..ObjOptions::default()
        },
    )
    .unwrap();
    assert_ne!(obj_corner_uvs(&obj), obj_corner_uvs(&auto));

    // Diagnostics report the decimated counts and the manual UV distortion.
    let diagnostics = muslin_core::export_diagnostics(&result, &options).unwrap();
    assert_eq!(diagnostics.mesh.method, "qem_decimate");
    assert!(diagnostics.mesh.output_triangles <= target + 4);
    assert!(diagnostics.mesh.after.uv_stretch_error_mean.is_finite());
    assert!(diagnostics.mesh.after.uv_area_error_mean.is_finite());

    // glTF and GLB: TEXCOORD_0 has one valid UV per output vertex.
    let gltf_options = GltfOptions {
        uv_edit: Some(doc.clone()),
        process: process.clone(),
        ..GltfOptions::default()
    };
    let gltf_text = export_gltf_string(&result, &gltf_options).unwrap();
    let gltf_doc: serde_json::Value = serde_json::from_str(&gltf_text).unwrap();
    let uri = gltf_doc["buffers"][0]["uri"].as_str().unwrap();
    let gltf_bin = base64_decode(
        uri.strip_prefix("data:application/octet-stream;base64,")
            .unwrap(),
    );
    let gltf_uvs = gltf_corner_uvs(&gltf_doc, &gltf_bin);
    assert_eq!(gltf_uvs.len().rem_euclid(3), 0);
    assert!(
        gltf_uvs.len() / 3 <= target + 4,
        "glTF triangles {}",
        gltf_uvs.len() / 3
    );
    for uv in &gltf_uvs {
        assert!(
            (0.0..=1.0).contains(&uv[0]) && (0.0..=1.0).contains(&uv[1]),
            "glTF UV out of range: {uv:?}"
        );
    }
    let glb = export_glb_bytes(&result, &gltf_options).unwrap();
    let (glb_doc, glb_bin) = glb_parts(&glb);
    let glb_uvs = gltf_corner_uvs(&glb_doc, &glb_bin);
    assert_eq!(glb_uvs.len(), gltf_uvs.len());

    // Uniform remesh on the manual layout works too.
    let remesh_options = ObjOptions {
        uv_edit: Some(doc),
        process: muslin_core::decimate::MeshProcessOptions {
            remesh: muslin_core::decimate::RemeshMode::Uniform,
            target_edge_mm: Some(60.0),
            ..Default::default()
        },
        ..ObjOptions::default()
    };
    let remeshed = export_obj_with_options(&result, &remesh_options).unwrap();
    assert!(remeshed.contains("# uv source: manual UV edit (Pattern::uv_edit)"));
    let (_, remesh_faces, _) = obj_counts(&remeshed);
    assert!(remesh_faces > 0);
}

#[test]
fn manual_uv_edit_is_carried_into_obj_animation_frames() {
    let result = panel_result_with_frames();
    assert!(
        result.frames.len() >= 2,
        "captured frames: {}",
        result.frames.len()
    );
    let doc = manual_document(&result);
    let expected = doc.exported_layout(&result).unwrap();
    let want = expected_corner_uvs(&result, &expected);
    let options = ObjOptions {
        uv_edit: Some(doc.clone()),
        ..ObjOptions::default()
    };
    let final_obj = export_obj_with_options(&result, &options).unwrap();
    let first_v = |text: &str| {
        text.lines()
            .find_map(|line| line.strip_prefix("v ").map(str::to_owned))
            .expect("obj has positions")
    };
    for index in [0, result.frames.len() - 1] {
        let frame = export_obj_frame_with_options(&result, index, &options).unwrap();
        assert!(frame.contains("# uv source: manual UV edit (Pattern::uv_edit)"));
        assert!(
            frame.contains(&format!("# frame: {index} ")),
            "frame note in {index}"
        );
        assert_uvs_match(&obj_corner_uvs(&frame), &want, "OBJ frame manual");
        let auto = export_obj_frame_with_options(&result, index, &ObjOptions::default()).unwrap();
        assert!(!auto.contains("# uv source: manual UV edit"));
        assert_ne!(
            obj_corner_uvs(&frame),
            obj_corner_uvs(&auto),
            "frame {index} must differ from the automatic layout"
        );
        if index == 0 {
            assert_ne!(
                first_v(&frame),
                first_v(&final_obj),
                "frame 0 uses the frame's own positions, not the final pose"
            );
        }
    }
    // The default frame export stays automatic.
    let plain = export_obj_frame_string(&result, 0).unwrap();
    assert!(!plain.contains("# uv source: manual UV edit"));

    // Manual UV with decimation is carried into frames too: the frame uses the frame's own
    // positions for the same decimated vertices and keeps the manual UVs.
    let target = result.triangles.len() / 2;
    let decimated = ObjOptions {
        uv_edit: Some(doc.clone()),
        process: muslin_core::decimate::MeshProcessOptions {
            decimate_triangles: Some(target),
            ..Default::default()
        },
        ..ObjOptions::default()
    };
    let decimated_final = export_obj_with_options(&result, &decimated).unwrap();
    let final_faces = decimated_final
        .lines()
        .filter(|l| l.starts_with("f "))
        .count();
    assert!(final_faces <= target + 4);
    assert!(final_faces < result.triangles.len());
    let decimated_frame = export_obj_frame_with_options(&result, 0, &decimated).unwrap();
    assert!(decimated_frame.contains("# uv source: manual UV edit (Pattern::uv_edit)"));
    let frame_faces = decimated_frame
        .lines()
        .filter(|l| l.starts_with("f "))
        .count();
    assert_eq!(frame_faces, final_faces);
    assert_uvs_match(
        &obj_corner_uvs(&decimated_frame),
        &obj_corner_uvs(&decimated_final),
        "OBJ decimated frame manual",
    );
    assert_ne!(
        first_v(&decimated_frame),
        first_v(&decimated_final),
        "decimated frame uses the frame's own positions"
    );
    let err = export_obj_frame_with_options(&result, 999, &options)
        .unwrap_err()
        .to_string();
    assert!(err.contains("out of range"), "{err}");
}
