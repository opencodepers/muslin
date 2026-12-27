//! Seam allowance geometry in 3D: the simulated panel and the glTF/GLB export carry the
//! outward-offset allowance outline, not only the flat pattern document.

use muslin_core::{
    create_pattern, export_glb_bytes, export_gltf_string, set_piece_seam_allowance, simulate,
    GltfOptions, SimConfig, TemplateKind,
};

fn config() -> SimConfig {
    SimConfig {
        steps: 2,
        spacing_mm: 40.0,
        avatar: false,
        self_collision: false,
        ..SimConfig::default()
    }
}

fn pattern_bounds_mm(result: &muslin_core::SimulationResult, piece: &str) -> [f64; 4] {
    let region = result
        .pieces
        .iter()
        .find(|region| region.id == piece)
        .expect("piece region");
    let [start, end] = region.particle_range;
    let mut min_x = f64::INFINITY;
    let mut max_x = f64::NEG_INFINITY;
    let mut min_y = f64::INFINITY;
    let mut max_y = f64::NEG_INFINITY;
    for p in &result.pattern_positions_mm[start..end] {
        min_x = min_x.min(p.x);
        max_x = max_x.max(p.x);
        min_y = min_y.min(p.y);
        max_y = max_y.max(p.y);
    }
    [min_x, max_x, min_y, max_y]
}

fn gltf_position_counts(doc: &serde_json::Value) -> Vec<u64> {
    doc["meshes"][0]["primitives"]
        .as_array()
        .expect("cloth primitives")
        .iter()
        .map(|primitive| {
            let accessor = primitive["attributes"]["POSITION"]
                .as_u64()
                .expect("POSITION accessor") as usize;
            doc["accessors"][accessor]["count"]
                .as_u64()
                .expect("POSITION count")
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

fn glb_json(bytes: &[u8]) -> serde_json::Value {
    assert_eq!(&bytes[0..4], b"glTF");
    let json_len = u32::from_le_bytes(bytes[12..16].try_into().unwrap()) as usize;
    serde_json::from_slice(&bytes[20..20 + json_len]).expect("GLB JSON chunk")
}

#[test]
fn seam_allowance_adds_panel_geometry_to_the_3d_mesh_and_gltf_glb_export() {
    let base_pattern = create_pattern(TemplateKind::Panel, None);
    let piece = base_pattern.pieces[0].id.clone();
    let base = simulate(&base_pattern, &config()).expect("base simulation");
    let base_bounds = pattern_bounds_mm(&base, &piece);

    let mut allowed_pattern = base_pattern.clone();
    set_piece_seam_allowance(&mut allowed_pattern, &piece, 15.0).expect("allowance set");
    let allowed = simulate(&allowed_pattern, &config()).expect("allowed simulation");
    let allowed_bounds = pattern_bounds_mm(&allowed, &piece);

    // Extra panel geometry: more particles and triangles in the 3D cloth.
    assert!(
        allowed.summary.particle_count > base.summary.particle_count,
        "particles {} vs {}",
        allowed.summary.particle_count,
        base.summary.particle_count
    );
    assert!(
        allowed.summary.triangle_count > base.summary.triangle_count,
        "triangles {} vs {}",
        allowed.summary.triangle_count,
        base.summary.triangle_count
    );
    // The pattern-space panel grows outward by the 15 mm allowance on each side.
    let grow_x = (allowed_bounds[1] - allowed_bounds[0]) - (base_bounds[1] - base_bounds[0]);
    let grow_y = (allowed_bounds[3] - allowed_bounds[2]) - (base_bounds[3] - base_bounds[2]);
    assert!(
        (grow_x - 30.0).abs() < 2.0,
        "panel width grows by {grow_x:.2} mm, want about 30 mm (2 x 15 mm)"
    );
    assert!(
        (grow_y - 30.0).abs() < 2.0,
        "panel height grows by {grow_y:.2} mm, want about 30 mm (2 x 15 mm)"
    );
    // The wider panel reaches past the base panel on both sides in pattern space.
    assert!(allowed_bounds[0] < base_bounds[0] - 12.0);
    assert!(allowed_bounds[1] > base_bounds[1] + 12.0);

    // glTF: the exported cloth mesh carries the extra vertices and triangles.
    let options = GltfOptions::default();
    let base_gltf_text = export_gltf_string(&base, &options).expect("base glTF export");
    let allowed_gltf_text = export_gltf_string(&allowed, &options).expect("allowed glTF export");
    let base_doc: serde_json::Value = serde_json::from_str(&base_gltf_text).unwrap();
    let allowed_doc: serde_json::Value = serde_json::from_str(&allowed_gltf_text).unwrap();
    let base_counts = gltf_position_counts(&base_doc);
    let allowed_counts = gltf_position_counts(&allowed_doc);
    assert_eq!(base_counts.len(), allowed_counts.len());
    for (index, (before, after)) in base_counts.iter().zip(&allowed_counts).enumerate() {
        assert!(
            after > before,
            "glTF piece primitive {index}: POSITION count {before} -> {after}"
        );
    }
    let base_gltf_vertices: u64 = base_counts.iter().sum();
    let allowed_gltf_vertices: u64 = allowed_counts.iter().sum();
    assert_eq!(
        allowed_gltf_vertices as usize, allowed.summary.particle_count,
        "glTF export vertex count matches the simulated cloth"
    );
    // The exported final positions cover a wider cloth after draping.
    let (base_min, base_max) = gltf_position_bounds(&base_doc);
    let (allowed_min, allowed_max) = gltf_position_bounds(&allowed_doc);
    let base_width = base_max[0] - base_min[0];
    let allowed_width = allowed_max[0] - allowed_min[0];
    assert!(
        allowed_width > base_width + 0.01,
        "glTF X width {base_width:.4} m -> {allowed_width:.4} m"
    );

    // GLB carries the same JSON as the glTF export.
    let base_glb = export_glb_bytes(&base, &options).expect("base GLB");
    let allowed_glb = export_glb_bytes(&allowed, &options).expect("allowed GLB");
    let base_glb_doc = glb_json(&base_glb);
    let allowed_glb_doc = glb_json(&allowed_glb);
    assert_eq!(gltf_position_counts(&base_glb_doc), base_counts);
    assert_eq!(gltf_position_counts(&allowed_glb_doc), allowed_counts);
    assert!(
        allowed_glb.len() > base_glb.len(),
        "GLB bytes {} vs {}",
        allowed_glb.len(),
        base_glb.len()
    );
    println!(
        "seam allowance 15 mm: particles {} -> {}, triangles {} -> {}, pattern width {:.1} -> {:.1} mm, glTF vertices {} -> {}, GLB {} -> {} bytes",
        base.summary.particle_count,
        allowed.summary.particle_count,
        base.summary.triangle_count,
        allowed.summary.triangle_count,
        base_bounds[1] - base_bounds[0],
        allowed_bounds[1] - allowed_bounds[0],
        base_gltf_vertices,
        allowed_gltf_vertices,
        base_glb.len(),
        allowed_glb.len()
    );
}
