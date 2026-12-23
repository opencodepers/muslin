use muslin_core::export::{
    export_fbx_with_texture, export_obj_with_texture, write_obj_with_texture, ObjOptions,
};
use muslin_core::gltf::{
    export_glb_bytes_with_texture, export_gltf_string_with_texture, GltfOptions,
};
use muslin_core::retopo::{retopo_obj_string_with_edge_length, retopologize_with_edge_length};
use muslin_core::sim::{simulate, SimConfig, SimulationResult};
use muslin_core::templates::{create_pattern, TemplateKind};
use muslin_core::texture::{
    bake_fabric_texture, bake_fabric_texture_with_layout, textured_retopo_obj_string,
    write_textured_retopo_obj, FabricPaint, FabricPattern,
};
use muslin_core::uv::{compute_uv_layout, seam_aware_uv_layout, uv_overlap_report, UvMethod};
use std::path::PathBuf;

fn panel_result() -> SimulationResult {
    let pattern = create_pattern(TemplateKind::Panel, None);
    simulate(
        &pattern,
        &SimConfig {
            steps: 5,
            spacing_mm: 40.0,
            ..SimConfig::default()
        },
    )
    .unwrap()
}

fn tshirt_result() -> SimulationResult {
    let pattern = create_pattern(TemplateKind::Tshirt, None);
    simulate(
        &pattern,
        &SimConfig {
            steps: 6,
            spacing_mm: 50.0,
            avatar: true,
            ..SimConfig::default()
        },
    )
    .unwrap()
}

fn temp_dir(tag: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("muslin-v20-{tag}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

#[test]
fn target_edge_retopo_controls_edge_length_and_stays_quad() {
    let result = tshirt_result();
    let mut means = Vec::new();
    for target in [25.0, 40.0] {
        let mesh = retopologize_with_edge_length(&result, target, UvMethod::SeamAware).unwrap();
        assert_eq!(mesh.target_edge_mm, Some(target));
        assert_eq!(mesh.triangles.len(), 0);
        assert_eq!(mesh.quads.len(), mesh.quad_pieces.len());
        assert!(mesh.quad_coverage() >= 0.99);
        assert!(mesh
            .uvs
            .iter()
            .all(|uv| (0.0..=1.0).contains(&uv[0]) && (0.0..=1.0).contains(&uv[1])));
        assert!(
            mesh.mean_edge_mm >= target * 0.55 && mesh.mean_edge_mm <= target * 1.6,
            "target {target} mm gave mean {} mm ({} quads)",
            mesh.mean_edge_mm,
            mesh.quads.len()
        );
        println!(
            "target {target} mm -> mean {} mm, {} quads",
            mesh.mean_edge_mm,
            mesh.quads.len()
        );
        means.push(mesh.mean_edge_mm);
        let again = retopologize_with_edge_length(&result, target, UvMethod::SeamAware).unwrap();
        assert_eq!(mesh, again, "target-edge retopo must be deterministic");
    }
    assert!(
        means[0] < means[1],
        "25 mm mean {} should be below 40 mm mean {}",
        means[0],
        means[1]
    );
    let obj = retopo_obj_string_with_edge_length(&result, 25.0, UvMethod::SeamAware).unwrap();
    assert!(obj.contains("# target edge (mm): 25.000"));
    assert!(obj.contains("mean quad edge (mm):"));
    assert!(obj.contains("\nvt "));
    assert!(obj.contains("\nvn "));
    let quad_faces = obj
        .lines()
        .filter(|l| l.starts_with("f ") && l.split_whitespace().count() == 5)
        .count();
    assert!(quad_faces > 0);
    assert!(retopologize_with_edge_length(&result, 0.5, UvMethod::SeamAware).is_err());
}

#[test]
fn seam_aware_uv_is_overlap_free_and_detector_catches_overlap() {
    for result in [panel_result(), tshirt_result()] {
        let layout = seam_aware_uv_layout(&result).unwrap();
        let report = uv_overlap_report(&result, &layout).unwrap();
        assert!(
            report.overlap_free,
            "expected overlap-free seam-aware layout, got {report:?}"
        );
        assert_eq!(report.overlapping_pairs, 0);
        assert!(report.checked_islands >= 1);
        assert!(report.checked_islands >= result.pieces.len());
        let shelf = compute_uv_layout(&result, UvMethod::Shelf).unwrap();
        let shelf_report = uv_overlap_report(&result, &shelf).unwrap();
        assert!(
            shelf_report.overlap_free,
            "shelf layout overlaps: {shelf_report:?}"
        );
    }
    // Deliberately shift one piece's island on top of the first piece; the report must catch it.
    let result = tshirt_result();
    assert!(
        result.pieces.len() >= 2,
        "t-shirt should have multiple pieces"
    );
    let layout = seam_aware_uv_layout(&result).unwrap();
    let mut overlapping = layout.clone();
    let range = |i: usize| {
        let p = &result.pieces[i];
        p.particle_range[0]..p.particle_range[1]
    };
    let bbox = |range: std::ops::Range<usize>, uvs: &[[f64; 2]]| {
        let mut b = (
            f64::INFINITY,
            f64::INFINITY,
            f64::NEG_INFINITY,
            f64::NEG_INFINITY,
        );
        for uv in &uvs[range.clone()] {
            b.0 = b.0.min(uv[0]);
            b.1 = b.1.min(uv[1]);
            b.2 = b.2.max(uv[0]);
            b.3 = b.3.max(uv[1]);
        }
        b
    };
    let first = bbox(range(0), &layout.uvs);
    let second = bbox(range(1), &layout.uvs);
    let du = (first.0 + first.2) * 0.5 - (second.0 + second.2) * 0.5;
    let dv = (first.1 + first.3) * 0.5 - (second.1 + second.3) * 0.5;
    for uv in &mut overlapping.uvs[range(1)] {
        uv[0] += du;
        uv[1] += dv;
    }
    let report = uv_overlap_report(&result, &overlapping).unwrap();
    assert!(!report.overlap_free);
    assert!(report.overlapping_pairs >= 1);
    assert!(report.overlapping_islands >= 2);
}

#[test]
fn fabric_patterns_bake_from_uv_layout_into_distinct_pngs() {
    let result = panel_result();
    let layout = seam_aware_uv_layout(&result).unwrap();
    let mut baked = Vec::new();
    for pattern in [
        FabricPattern::Plain,
        FabricPattern::Stripes,
        FabricPattern::Checks,
        FabricPattern::DenimTwill,
    ] {
        let paint = FabricPaint {
            pattern,
            size: 128,
            ..FabricPaint::default()
        };
        let texture = bake_fabric_texture(&result, &layout, &paint).unwrap();
        assert_eq!((texture.width, texture.height), (128, 128));
        assert_eq!(texture.pixels.len(), 128 * 128 * 4);
        assert!(texture
            .pixels
            .as_chunks::<4>()
            .0
            .iter()
            .all(|p| p[3] == 255));
        assert!(texture.covered_fraction > 0.01 && texture.covered_fraction <= 1.0);
        assert_eq!(
            &texture.png_rgb[..8],
            &[0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A]
        );
        assert_eq!(
            u32::from_be_bytes(texture.png_rgb[16..20].try_into().unwrap()),
            128
        );
        assert_eq!(
            u32::from_be_bytes(texture.png_rgb[20..24].try_into().unwrap()),
            128
        );
        assert!(texture.png_rgb.len() > 200);
        assert_eq!(texture.pattern, pattern);
        baked.push(texture);
    }
    for i in 0..baked.len() {
        for j in (i + 1)..baked.len() {
            assert_ne!(
                baked[i].pixels, baked[j].pixels,
                "patterns {} and {} produced identical pixels",
                baked[i].pattern, baked[j].pattern
            );
        }
    }
    // Same bake from the same layout is deterministic.
    let paint = FabricPaint {
        pattern: FabricPattern::DenimTwill,
        size: 128,
        ..FabricPaint::default()
    };
    let a = bake_fabric_texture_with_layout(&result, &paint, UvMethod::SeamAware).unwrap();
    let b = bake_fabric_texture_with_layout(&result, &paint, UvMethod::SeamAware).unwrap();
    assert_eq!(a, b);
    assert!(FabricPattern::parse("denim-twill").unwrap() == FabricPattern::DenimTwill);
    assert!(FabricPattern::parse("nope").is_err());
}

#[test]
fn textured_retopo_obj_writes_obj_mtl_and_png() {
    let result = panel_result();
    let mesh = retopologize_with_edge_length(&result, 30.0, UvMethod::SeamAware).unwrap();
    let paint = FabricPaint {
        pattern: FabricPattern::Checks,
        size: 128,
        ..FabricPaint::default()
    };
    let texture = bake_fabric_texture(&result, &mesh.uv_layout, &paint).unwrap();
    let text =
        textured_retopo_obj_string(&mesh, &texture, "retopo.mtl", "retopo_texture.png").unwrap();
    assert!(text.contains("mtllib retopo.mtl"));
    assert!(text.contains("usemtl muslin_fabric_paint"));
    assert!(text.contains("\nvt "));
    assert!(text.contains("\nvn "));
    let dir = temp_dir("retopo-tex");
    let obj_path = dir.join("retopo.obj");
    let bytes = write_textured_retopo_obj(&mesh, &texture, &obj_path).unwrap();
    assert!(bytes > 100);
    let obj = std::fs::read_to_string(&obj_path).unwrap();
    let mtl = std::fs::read_to_string(dir.join("retopo.mtl")).unwrap();
    assert!(obj.contains("mtllib retopo.mtl"));
    assert!(obj.contains("usemtl muslin_fabric_paint"));
    assert!(mtl.contains("newmtl muslin_fabric_paint"));
    assert!(mtl.contains("map_Kd retopo_texture.png"));
    let png = std::fs::read(dir.join("retopo_texture.png")).unwrap();
    assert_eq!(&png[..8], &[0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A]);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn export_textures_are_embedded_in_obj_fbx_gltf_and_glb() {
    let result = panel_result();
    let paint = FabricPaint {
        pattern: FabricPattern::Stripes,
        size: 128,
        base_color: [120, 40, 60],
        accent_color: [245, 240, 230],
        ..FabricPaint::default()
    };
    let options = ObjOptions::default();
    let baked = export_obj_with_texture(&result, &options, &paint).unwrap();
    assert!(baked.obj.contains("mtllib muslin.mtl"));
    assert!(baked.obj.contains("usemtl muslin_fabric_paint"));
    assert!(baked.obj.contains("\nvt "));
    assert!(baked.mtl.contains("map_Kd muslin_fabric_texture.png"));
    assert!(baked.mtl.contains("newmtl muslin_fabric_paint"));
    assert!(baked.texture.covered_fraction > 0.0);

    let dir = temp_dir("export-tex");
    let obj_path = dir.join("shirt.obj");
    let written = write_obj_with_texture(&result, &obj_path, &options, &paint).unwrap();
    let obj = std::fs::read_to_string(&obj_path).unwrap();
    let mtl = std::fs::read_to_string(dir.join("shirt.mtl")).unwrap();
    assert!(written.obj.contains("mtllib shirt.mtl"));
    assert!(obj.contains("mtllib shirt.mtl"));
    assert!(mtl.contains("map_Kd shirt_texture.png"));
    let png = std::fs::read(dir.join("shirt_texture.png")).unwrap();
    assert_eq!(&png[..8], &[0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A]);

    let fbx = export_fbx_with_texture(&result, &options, &paint).unwrap();
    assert!(fbx.contains("RelativeFilename: \"muslin_fabric_texture.png\""));
    assert!(fbx.contains("FileName: \"muslin_fabric_texture.png\""));
    assert!(fbx.contains("LayerElementUV"));
    assert!(fbx.contains("Geometry:"));

    let gltf = export_gltf_string_with_texture(&result, &GltfOptions::default(), &paint).unwrap();
    let doc: serde_json::Value = serde_json::from_str(&gltf).unwrap();
    assert_eq!(doc["images"].as_array().unwrap().len(), 1);
    assert_eq!(doc["images"][0]["mimeType"], "image/png");
    assert_eq!(doc["textures"].as_array().unwrap().len(), 1);
    assert_eq!(doc["textures"][0]["source"], 0);
    let image_view = doc["images"][0]["bufferView"].as_u64().unwrap() as usize;
    let image_len = doc["bufferViews"][image_view]["byteLength"]
        .as_u64()
        .unwrap() as usize;
    assert!(image_len > 200);
    let material = &doc["materials"][0];
    assert_eq!(material["name"], "muslin_fabric_paint");
    assert_eq!(
        material["pbrMetallicRoughness"]["baseColorTexture"]["index"],
        0
    );
    for primitive in doc["meshes"][0]["primitives"].as_array().unwrap() {
        assert_eq!(primitive["material"], 0);
        assert!(primitive["attributes"]["TEXCOORD_0"].is_number());
    }
    assert!(doc["meshes"][0]["primitives"][0]["attributes"]["TEXCOORD_0"].is_number());

    let glb = export_glb_bytes_with_texture(&result, &GltfOptions::default(), &paint).unwrap();
    assert_eq!(&glb[0..4], b"glTF");
    let json_len = u32::from_le_bytes(glb[12..16].try_into().unwrap()) as usize;
    let glb_doc: serde_json::Value = serde_json::from_slice(&glb[20..20 + json_len]).unwrap();
    assert_eq!(glb_doc["images"].as_array().unwrap().len(), 1);
    let bin_offset = 20 + json_len;
    let view_offset = glb_doc["bufferViews"][image_view]["byteOffset"]
        .as_u64()
        .unwrap() as usize;
    let embedded_png = &glb[bin_offset + 8 + view_offset..bin_offset + 8 + view_offset + 8];
    assert_eq!(
        embedded_png,
        &[0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A]
    );

    // Without texture paint, glTF has no embedded image.
    let plain: serde_json::Value = serde_json::from_str(
        &muslin_core::gltf::export_gltf_string(&result, &GltfOptions::default()).unwrap(),
    )
    .unwrap();
    assert!(plain.get("images").is_none());
    let _ = std::fs::remove_dir_all(&dir);
}
