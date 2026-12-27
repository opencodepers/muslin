//! `MeshState::Draped` (default) writes the simulated 3D cloth positions; `MeshState::Flat`
//! writes the same cloth mesh laid flat in the pattern plane (Z = 0), including the
//! seam-allowance offset outline and without baked animation.

use muslin_core::{
    create_pattern, export_glb_bytes, export_gltf_string, export_obj_string,
    export_obj_with_options, set_piece_seam_allowance, simulate, GltfOptions, MeshState,
    ObjOptions, SimConfig, TemplateKind,
};

fn config() -> SimConfig {
    SimConfig {
        steps: 3,
        spacing_mm: 60.0,
        substeps: 1,
        iterations: 2,
        avatar: false,
        self_collision: false,
        ..SimConfig::default()
    }
}

fn obj_vertices(text: &str) -> Vec<[f64; 3]> {
    text.lines()
        .filter_map(|line| line.strip_prefix("v "))
        .map(|rest| {
            let values: Vec<f64> = rest
                .split_whitespace()
                .map(|value| value.parse::<f64>().unwrap())
                .collect();
            assert_eq!(values.len(), 3);
            [values[0], values[1], values[2]]
        })
        .collect()
}

fn gltf_position_bounds(doc: &serde_json::Value) -> ([f64; 3], [f64; 3]) {
    let mut min = [f64::INFINITY; 3];
    let mut max = [f64::NEG_INFINITY; 3];
    for primitive in doc["meshes"][0]["primitives"]
        .as_array()
        .expect("cloth primitives")
    {
        let accessor = primitive["attributes"]["POSITION"]
            .as_u64()
            .expect("POSITION accessor") as usize;
        for axis in 0..3 {
            min[axis] = min[axis].min(doc["accessors"][accessor]["min"][axis].as_f64().unwrap());
            max[axis] = max[axis].max(doc["accessors"][accessor]["max"][axis].as_f64().unwrap());
        }
    }
    (min, max)
}

#[test]
fn objs_and_gltf_export_draped_by_default_and_flat_on_request() {
    let pattern = create_pattern(TemplateKind::Panel, None);
    let result = simulate(&pattern, &config()).expect("simulation");

    // Default = draped: the final cloth positions include a Z range from the drape.
    let draped = export_obj_string(&result).expect("draped OBJ");
    assert!(draped.contains("# mesh state: draped"));
    let draped_vertices = obj_vertices(&draped);
    assert_eq!(draped_vertices.len(), result.positions_m.len());
    let draped_z_range = draped_vertices
        .iter()
        .map(|v| v[2])
        .fold(f64::NEG_INFINITY, f64::max)
        - draped_vertices
            .iter()
            .map(|v| v[2])
            .fold(f64::INFINITY, f64::min);
    assert!(
        draped_z_range > 0.01,
        "draped panel should leave the pattern plane, Z range {draped_z_range}"
    );

    // Flat: every vertex lies in the pattern plane (Z = 0) and matches the rest positions.
    let options = ObjOptions {
        mesh_state: MeshState::Flat,
        ..ObjOptions::default()
    };
    let flat = export_obj_with_options(&result, &options).expect("flat OBJ");
    assert!(flat.contains("# mesh state: flat pattern"));
    assert!(flat.contains("vt "));
    assert!(flat.contains("vn "));
    assert!(flat.contains("usemtl "));
    assert!(flat.contains("\nf "), "flat OBJ has faces");
    let flat_vertices = obj_vertices(&flat);
    assert_eq!(flat_vertices.len(), result.positions_m.len());
    assert!(flat_vertices.iter().all(|v| v[2] == 0.0));
    let mut flat_z = result.pattern_positions_mm.iter().map(|p| p.y * 0.001);
    let computed_max_y = flat_z.clone().fold(f64::NEG_INFINITY, f64::max);
    let computed_min_y = flat_z.by_ref().fold(f64::INFINITY, f64::min);
    let obj_max_y = flat_vertices
        .iter()
        .map(|v| v[1])
        .fold(f64::NEG_INFINITY, f64::max);
    let obj_min_y = flat_vertices
        .iter()
        .map(|v| v[1])
        .fold(f64::INFINITY, f64::min);
    assert!((obj_max_y - computed_max_y).abs() < 1e-5);
    assert!((obj_min_y - computed_min_y).abs() < 1e-5);

    // glTF: flat export records the state in asset extras and omits baked animation.
    let draped_gltf: serde_json::Value =
        serde_json::from_str(&export_gltf_string(&result, &GltfOptions::default()).unwrap())
            .unwrap();
    assert_eq!(draped_gltf["asset"]["extras"]["meshState"], "draped");
    let flat_gltf_text = export_gltf_string(
        &result,
        &GltfOptions {
            mesh_state: MeshState::Flat,
            ..GltfOptions::default()
        },
    )
    .unwrap();
    let flat_gltf: serde_json::Value = serde_json::from_str(&flat_gltf_text).unwrap();
    assert_eq!(flat_gltf["asset"]["extras"]["meshState"], "flat");
    assert!(flat_gltf.get("animations").is_none());
    let (_, flat_max) = gltf_position_bounds(&flat_gltf);
    assert_eq!(flat_max[2], 0.0, "flat glTF stays in the pattern plane");

    // GLB carries the same flat state.
    let flat_glb = export_glb_bytes(
        &result,
        &GltfOptions {
            mesh_state: MeshState::Flat,
            ..GltfOptions::default()
        },
    )
    .expect("flat GLB");
    assert_eq!(&flat_glb[0..4], b"glTF");
    let json_len = u32::from_le_bytes(flat_glb[12..16].try_into().unwrap()) as usize;
    let glb_doc: serde_json::Value = serde_json::from_slice(&flat_glb[20..20 + json_len]).unwrap();
    assert_eq!(glb_doc["asset"]["extras"]["meshState"], "flat");
    assert!(glb_doc.get("animations").is_none());
}

#[test]
fn flat_export_carries_the_seam_allowance_when_it_is_on() {
    let mut plain_pattern = create_pattern(TemplateKind::Panel, None);
    let piece = plain_pattern.pieces[0].id.clone();
    let plain = simulate(&plain_pattern, &config()).expect("plain simulation");
    set_piece_seam_allowance(&mut plain_pattern, &piece, 15.0).expect("allowance set");
    let allowed = simulate(&plain_pattern, &config()).expect("allowed simulation");

    let flat_options = ObjOptions {
        mesh_state: MeshState::Flat,
        ..ObjOptions::default()
    };
    let plain_flat = export_obj_with_options(&plain, &flat_options).expect("plain flat OBJ");
    let allowed_flat = export_obj_with_options(&allowed, &flat_options).expect("allowed flat OBJ");
    let width = |text: &str| {
        let vertices = obj_vertices(text);
        let min = vertices.iter().map(|v| v[0]).fold(f64::INFINITY, f64::min);
        let max = vertices
            .iter()
            .map(|v| v[0])
            .fold(f64::NEG_INFINITY, f64::max);
        (max - min) * 1000.0
    };
    let plain_width = width(&plain_flat);
    let allowed_width = width(&allowed_flat);
    assert!(
        (allowed_width - plain_width - 30.0).abs() < 2.0,
        "flat width {plain_width:.1} -> {allowed_width:.1} mm, want +30 mm"
    );

    // The draped default still exports the allowance outline too (more particles, wider X).
    let plain_draped = export_obj_string(&plain).expect("plain draped OBJ");
    let allowed_draped = export_obj_string(&allowed).expect("allowed draped OBJ");
    assert!(obj_vertices(&allowed_draped).len() > obj_vertices(&plain_draped).len());

    // Flat glTF bounds match the wider flat panel.
    let flat_gltf: serde_json::Value = serde_json::from_str(
        &export_gltf_string(
            &allowed,
            &GltfOptions {
                mesh_state: MeshState::Flat,
                ..GltfOptions::default()
            },
        )
        .unwrap(),
    )
    .unwrap();
    let (flat_min, flat_max) = gltf_position_bounds(&flat_gltf);
    assert_eq!(flat_max[2], 0.0);
    let gltf_width = (flat_max[0] - flat_min[0]) * 1000.0;
    assert!(
        (gltf_width - allowed_width).abs() < 2.0,
        "flat glTF width {gltf_width:.1} mm vs flat OBJ {allowed_width:.1} mm"
    );
    assert!(gltf_width > plain_width + 28.0);
}
