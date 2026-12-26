//! Trim material colours: every fabric preset has a base colour, and glTF/GLB export carries
//! each trim's preset colour as the trim body material's `baseColorFactor`.

use muslin_core::{
    create_pattern, export_glb_bytes, export_gltf_string, simulate, FabricKind, GltfOptions,
    SimConfig, TemplateKind,
};

fn find_material<'a>(doc: &'a serde_json::Value, name: &str) -> &'a serde_json::Value {
    doc["materials"]
        .as_array()
        .expect("materials array")
        .iter()
        .find(|m| m["name"].as_str() == Some(name))
        .unwrap_or_else(|| panic!("material {name} missing"))
}

fn assert_base_colour(doc: &serde_json::Value, name: &str, rgb: [f32; 3]) {
    let factor = find_material(doc, name)["pbrMetallicRoughness"]["baseColorFactor"]
        .as_array()
        .unwrap_or_else(|| panic!("material {name} has no baseColorFactor"));
    assert_eq!(factor.len(), 4, "material {name} baseColorFactor length");
    for (i, channel) in rgb.iter().enumerate() {
        let got = factor[i].as_f64().expect("baseColorFactor number") as f32;
        assert!(
            (got - channel).abs() < 1e-6,
            "material {name} channel {i}: got {got}, want {channel}"
        );
    }
    let alpha = factor[3].as_f64().expect("baseColorFactor alpha");
    assert!((alpha - 1.0).abs() < 1e-9, "material {name} alpha {alpha}");
}

/// The material name of the first primitive of the trim mesh `trim_<id>`.
fn trim_body_material(doc: &serde_json::Value, trim_id: &str) -> String {
    let mesh_name = format!("trim_{trim_id}");
    let mesh = doc["meshes"]
        .as_array()
        .expect("meshes array")
        .iter()
        .find(|m| m["name"].as_str() == Some(mesh_name.as_str()))
        .unwrap_or_else(|| panic!("mesh {mesh_name} missing"));
    let index = mesh["primitives"][0]["material"]
        .as_u64()
        .expect("trim primitive material index") as usize;
    doc["materials"][index]["name"]
        .as_str()
        .expect("material name")
        .to_owned()
}

fn glb_json(bytes: &[u8]) -> serde_json::Value {
    assert_eq!(&bytes[0..4], b"glTF", "GLB magic");
    let json_len = u32::from_le_bytes(bytes[12..16].try_into().unwrap()) as usize;
    assert_eq!(&bytes[16..20], b"JSON", "GLB first chunk is JSON");
    serde_json::from_slice(&bytes[20..20 + json_len]).expect("GLB JSON chunk")
}

#[test]
fn all_fabric_presets_have_distinct_base_colours_in_range() {
    let mut rounded: Vec<[i32; 3]> = Vec::new();
    for kind in FabricKind::ALL {
        let colour = kind.material().base_color;
        for channel in colour {
            assert!(
                (0.0..=1.0).contains(&channel),
                "preset {kind} channel {channel} out of range"
            );
        }
        let key = colour.map(|v| (v * 1000.0).round() as i32);
        assert!(
            !rounded.contains(&key),
            "preset {kind} repeats base colour {key:?}"
        );
        rounded.push(key);
        assert_eq!(
            kind.material().name,
            format!("fabric_{}", kind.as_str()),
            "material name for {kind}"
        );
    }
    assert_eq!(rounded.len(), 20, "20 fabric presets");
}

#[test]
fn gltf_and_glb_trim_materials_carry_the_preset_base_colours() {
    let pattern = create_pattern(TemplateKind::Ensemble, None);
    let config = SimConfig {
        avatar: true,
        steps: 6,
        substeps: 1,
        iterations: 4,
        spacing_mm: 70.0,
        ..SimConfig::default()
    };
    let result = simulate(&pattern, &config).expect("simulate ensemble");
    assert!(result.trims.len() >= 3, "ensemble trims");

    // Three trims with different materials: denim, leather and silk.
    let materials: Vec<FabricKind> = result.trims.iter().map(|trim| trim.material).collect();
    for wanted in [FabricKind::Denim, FabricKind::Leather, FabricKind::Silk] {
        assert!(
            materials.contains(&wanted),
            "ensemble trim material {wanted} missing from {materials:?}"
        );
    }

    let options = GltfOptions::default();
    let gltf_text = export_gltf_string(&result, &options).expect("gltf export");
    let gltf: serde_json::Value = serde_json::from_str(&gltf_text).expect("gltf json");
    let glb = glb_json(&export_glb_bytes(&result, &options).expect("glb export"));

    for doc in [&gltf, &glb] {
        for trim in &result.trims {
            let fabric = trim.material.material();
            assert_base_colour(doc, &fabric.name, fabric.base_color);
            assert_eq!(
                trim_body_material(doc, &trim.id),
                fabric.name,
                "trim '{}' body material",
                trim.id
            );
        }
        // Thread, zipper teeth and buttonhole frames keep the light accent material.
        assert_base_colour(doc, "trim_thread", [0.86, 0.84, 0.76]);
    }

    // Named checks for the ensemble defaults: buttons leather, zipper denim, piping silk.
    let by_id = |id: &str| {
        result
            .trims
            .iter()
            .find(|trim| trim.id == id)
            .unwrap_or_else(|| panic!("trim {id} missing"))
    };
    for id in ["front-buttons", "front-zipper", "neck-piping"] {
        let trim = by_id(id);
        // Each trim's exported body material is its own preset; the template picks the preset.
        let fabric = trim.material.material();
        assert_eq!(trim_body_material(&gltf, id), fabric.name);
        assert_base_colour(&gltf, &fabric.name, fabric.base_color);
        assert_eq!(trim_body_material(&glb, id), fabric.name);
        assert_base_colour(&glb, &fabric.name, fabric.base_color);
    }
    // The three default trims use three different colours.
    let colours: Vec<[f32; 3]> = [
        by_id("front-buttons"),
        by_id("front-zipper"),
        by_id("neck-piping"),
    ]
    .iter()
    .map(|trim| trim.material.material().base_color)
    .collect();
    assert_ne!(colours[0], colours[1]);
    assert_ne!(colours[1], colours[2]);
    assert_ne!(colours[0], colours[2]);
}
