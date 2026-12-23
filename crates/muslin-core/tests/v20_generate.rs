use muslin_core::design::{DesignDraft, GarmentSpec};
use muslin_core::generate::{
    generate_from_draft, generate_from_prompt, generate_from_sketch, generate_from_spec,
    GenerateOptions,
};
use muslin_core::pipeline::DesignFlowOptions;
use muslin_core::sim::SimConfig;
use muslin_core::sketch::{sketch_from_png, sketch_from_svg, SketchOptions};
use muslin_core::texture::{FabricPaint, FabricPattern};
use muslin_core::uv::UvMethod;
use std::time::Instant;

fn fast_options() -> GenerateOptions {
    let sim = SimConfig {
        avatar: true,
        steps: 6,
        spacing_mm: 50.0,
        substeps: 1,
        iterations: 4,
        ..SimConfig::default()
    };
    GenerateOptions {
        flow: DesignFlowOptions {
            max_iterations: 0,
            sim,
            frame_stride: 0,
        },
        target_edge_mm: Some(50.0),
        uv_method: UvMethod::SeamAware,
        retopo_mode: muslin_core::RetopoMode::TargetEdge,
        field_relax_iterations: 2,
        texture: FabricPaint {
            pattern: FabricPattern::Checks,
            size: 128,
            stripe_width: 0.3,
            stripe_spacing: 0.6,
            base_color: [86, 112, 148],
            accent_color: [232, 226, 212],
        },
    }
}

#[test]
fn prompt_generates_the_whole_offline_workflow() {
    let options = fast_options();
    let generated = generate_from_prompt("a-line midi dress in silk", &options).unwrap();
    let ids: Vec<&str> = generated.steps.iter().map(|s| s.id.as_str()).collect();
    assert_eq!(
        ids,
        vec!["input", "pattern", "sew", "simulate", "retopo", "uv", "texture", "export"]
    );
    for step in &generated.steps {
        assert!(!step.summary.is_empty(), "{}", step.id);
        assert!(!step.metrics.is_empty(), "{}", step.id);
        if step.id == "export" {
            assert_eq!(step.status, "ready");
        } else {
            assert_eq!(step.status, "done");
        }
    }
    let spec = generated.spec.as_ref().unwrap();
    assert_eq!(spec.garment.as_str(), "dress");
    assert_eq!(spec.fabric.as_str(), "silk");
    assert!(generated.trace.is_none());
    assert!(!generated.flow.pattern.pieces.is_empty());
    assert!(!generated.flow.pattern.sewing.is_empty());
    assert!(!generated.flow.result.triangles.is_empty());
    assert!(!generated.retopo.quads.is_empty());
    assert_eq!(generated.retopo.triangles.len(), 0);
    assert!(
        (generated.retopo.mean_edge_mm - 50.0).abs() < 25.0,
        "target edge 50 mm, got {:.1} mm",
        generated.retopo.mean_edge_mm
    );
    assert!(generated.uv_overlap.overlap_free);
    assert_eq!(generated.uv_overlap.overlapping_pairs, 0);
    assert_eq!(generated.texture.width, 128);
    assert_eq!(generated.texture.height, 128);
    assert_eq!(generated.texture.pixels.len(), 128 * 128 * 4);
    assert!(generated.texture.png_rgb.len() > 200);
    assert!(!generated.texture.png_rgb.is_empty());
    assert!(generated.texture.covered_fraction > 0.0);
    assert!(generated.total_ms > 0.0);

    // Fabric paint variants all bake deterministic, non-empty atlases.
    for pattern in [
        FabricPattern::Plain,
        FabricPattern::Stripes,
        FabricPattern::Checks,
        FabricPattern::DenimTwill,
    ] {
        let mut paint = options.texture.clone();
        paint.pattern = pattern;
        paint.size = 64;
        let baked = muslin_core::texture::bake_fabric_texture(
            &generated.flow.result,
            &generated.retopo.uv_layout,
            &paint,
        )
        .unwrap();
        assert_eq!(baked.pattern, pattern);
        assert_eq!(baked.pixels.len(), 64 * 64 * 4);
        assert!(baked.png_rgb.starts_with(&[0x89, b'P', b'N', b'G']));
    }

    // Structured spec input takes the same path.
    let spec = GarmentSpec {
        garment: muslin_core::GarmentType::Skirt,
        fit: muslin_core::GarmentFit::Pleated,
        pleats: 6,
        fabric: muslin_core::FabricKind::Denim,
        ..GarmentSpec::default()
    };
    let generated_spec = generate_from_spec(&spec, &options).unwrap();
    assert_eq!(generated_spec.spec.unwrap().garment.as_str(), "skirt");
    assert_eq!(generated_spec.draft.pattern.pleats.len(), 6);
    assert!(!generated_spec.retopo.quads.is_empty());
}

#[test]
fn natural_retopo_without_target_edge_still_generates() {
    let mut options = fast_options();
    options.target_edge_mm = None;
    options.texture.pattern = FabricPattern::Stripes;
    let generated = generate_from_prompt("pleated midi skirt in denim", &options).unwrap();
    assert!(!generated.retopo.quads.is_empty());
    assert!(generated.uv_overlap.overlap_free);
    assert!(generated.texture.covered_fraction > 0.0);
}

#[test]
fn two_contour_svg_sheet_traces_front_and_back() {
    let svg = r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 600 500" width="600" height="500">
      <path d="M 100 40 L 220 40 L 260 460 L 60 460 Z"/>
      <path d="M 400 40 L 520 40 L 560 460 L 360 460 Z"/>
    </svg>"#;
    let opts = SketchOptions {
        target_mm: 400.0,
        ..SketchOptions::default()
    };
    let (draft, trace) = sketch_from_svg(svg, Some("sheet.svg".to_owned()), &opts).unwrap();
    assert_eq!(trace.format, "svg");
    assert!(trace.front_back_sheet);
    assert!(!trace.back_proposed);
    assert_eq!(trace.piece_count, 2);
    assert_eq!(draft.pattern.pieces.len(), 2);
    assert_eq!(draft.pattern.pieces[0].id, "front");
    assert_eq!(draft.pattern.pieces[1].id, "back");
    assert!(draft.pattern.pieces[1].name.contains("traced"));
    assert!(
        !draft.pattern.sewing.is_empty(),
        "front and back side seams should pair"
    );
    assert!(draft.pattern.validate().is_ok());
    // Front lies left of origin, back right of origin.
    let front_min = draft.pattern.pieces[0]
        .outline
        .flatten(0.5)
        .iter()
        .map(|p| p.x)
        .fold(f64::INFINITY, f64::min);
    let back_min = draft.pattern.pieces[1]
        .outline
        .flatten(0.5)
        .iter()
        .map(|p| p.x)
        .fold(f64::INFINITY, f64::min);
    assert!(front_min < -100.0);
    assert!(
        back_min < 100.0,
        "back should sit in the right slot, got {back_min}"
    );
    let front_max = draft.pattern.pieces[0]
        .outline
        .flatten(0.5)
        .iter()
        .map(|p| p.x)
        .fold(f64::NEG_INFINITY, f64::max);
    assert!(front_max < 100.0);
}

#[test]
fn single_contour_svg_still_mirrors_back() {
    let svg = r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 300 500" width="300" height="500">
      <path d="M 105 40 L 195 40 C 210 150 220 235 250 465 L 50 465 C 80 235 90 150 105 40 Z"/>
    </svg>"#;
    let (draft, trace) = sketch_from_svg(svg, None, &SketchOptions::default()).unwrap();
    assert!(!trace.front_back_sheet);
    assert!(trace.back_proposed);
    assert_eq!(trace.piece_count, 2);
    assert_eq!(draft.pattern.pieces.len(), 2);
    assert_eq!(draft.pattern.pieces[1].name, "Back piece (mirrored)");
    assert!(draft.pattern.validate().is_ok());
}

#[test]
fn generate_from_sketch_runs_two_contour_sheet_end_to_end() {
    let svg = r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 600 500" width="600" height="500">
      <path d="M 100 40 L 220 40 L 260 460 L 60 460 Z"/>
      <path d="M 400 40 L 520 40 L 560 460 L 360 460 Z"/>
    </svg>"#;
    let dir = std::env::temp_dir().join(format!(
        "muslin-v20-generate-{}-{}",
        std::process::id(),
        Instant::now().elapsed().as_nanos()
    ));
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("front-back.svg");
    std::fs::write(&path, svg).unwrap();
    let sketch_options = SketchOptions {
        target_mm: 400.0,
        ..SketchOptions::default()
    };
    let generated = generate_from_sketch(&path, &sketch_options, &fast_options()).unwrap();
    let trace = generated.trace.as_ref().unwrap();
    assert!(trace.front_back_sheet);
    assert_eq!(generated.flow.pattern.pieces.len(), 2);
    assert_eq!(generated.flow.pattern.pieces[0].id, "front");
    assert_eq!(generated.flow.pattern.pieces[1].id, "back");
    assert!(!generated.flow.pattern.sewing.is_empty());
    assert!(!generated.retopo.quads.is_empty());
    assert!(generated.uv_overlap.overlap_free);
    assert!(generated.texture.covered_fraction > 0.0);
    let input = generated.steps.iter().find(|s| s.id == "input").unwrap();
    assert!(input
        .metrics
        .iter()
        .any(|m| m.label == "Sheet" && m.value.contains("front + back")));
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn two_contour_png_sheet_traces_front_and_back() {
    // Two dark rectangular outlines on a white sheet, drawn as 4 px strokes.
    let (w, h) = (300usize, 200usize);
    let mut rgb = vec![255u8; w * h * 3];
    let mut paint_rect = |x0: usize, x1: usize, y0: usize, y1: usize| {
        for y in y0..=y1 {
            for x in x0..=x1 {
                let edge = x == x0
                    || x == x1
                    || y == y0
                    || y == y1
                    || x < x0 + 4
                    || x > x1 - 4
                    || y < y0 + 4
                    || y > y1 - 4;
                if edge {
                    let i = (y * w + x) * 3;
                    rgb[i] = 20;
                    rgb[i + 1] = 20;
                    rgb[i + 2] = 20;
                }
            }
        }
    };
    paint_rect(20, 120, 20, 180);
    paint_rect(180, 280, 20, 180);
    let png = encode_rgb_png(w as u32, h as u32, &rgb);
    let opts = SketchOptions {
        target_mm: 400.0,
        ..SketchOptions::default()
    };
    let (draft, trace) = sketch_from_png(&png, Some("sheet.png".to_owned()), &opts).unwrap();
    assert_eq!(trace.format, "png");
    assert!(trace.front_back_sheet, "trace was {:?}", trace);
    assert_eq!(trace.piece_count, 2);
    assert_eq!(draft.pattern.pieces.len(), 2);
    assert_eq!(draft.pattern.pieces[0].id, "front");
    assert_eq!(draft.pattern.pieces[1].id, "back");
    assert!(!draft.pattern.sewing.is_empty());
    assert!(draft.pattern.validate().is_ok());

    // Single ring PNG keeps the mirrored-back path.
    let (w, h) = (180usize, 200usize);
    let mut rgb = vec![255u8; w * h * 3];
    for y in 20..=180 {
        for x in 20..=160 {
            let edge = !(24..=156).contains(&x) || !(24..=176).contains(&y);
            if edge {
                let i = (y * w + x) * 3;
                rgb[i] = 20;
                rgb[i + 1] = 20;
                rgb[i + 2] = 20;
            }
        }
    }
    let png = encode_rgb_png(w as u32, h as u32, &rgb);
    let (single, single_trace) = sketch_from_png(&png, None, &opts).unwrap();
    assert!(!single_trace.front_back_sheet);
    assert!(single_trace.back_proposed);
    assert_eq!(single.pattern.pieces.len(), 2);
    assert_eq!(single.pattern.pieces[1].name, "Back piece (mirrored)");
}

#[test]
fn generate_from_draft_and_bad_target_edge() {
    let draft = DesignDraft::from_prompt("t-shirt in cotton").unwrap();
    let mut options = fast_options();
    options.target_edge_mm = Some(0.0);
    assert!(generate_from_draft(draft.clone(), None, &options).is_err());
    options.target_edge_mm = Some(60.0);
    let generated = generate_from_draft(draft, None, &options).unwrap();
    assert_eq!(generated.steps.len(), 8);
    assert!(!generated.retopo.quads.is_empty());
}

// ---- tiny PNG encoder used only by the test (8-bit RGB, filter 0, stored deflate) ----

fn crc32(bytes: &[u8]) -> u32 {
    let mut crc = 0xFFFF_FFFFu32;
    for &b in bytes {
        crc ^= b as u32;
        for _ in 0..8 {
            crc = if crc & 1 != 1 {
                crc >> 1
            } else {
                (crc >> 1) ^ 0xEDB8_8320
            };
        }
    }
    !crc
}

fn adler32(bytes: &[u8]) -> u32 {
    let mut a = 1u32;
    let mut b = 0u32;
    for &byte in bytes {
        a = (a + byte as u32) % 65521;
        b = (b + a) % 65521;
    }
    (b << 16) | a
}

fn chunk(kind: &[u8; 4], data: &[u8]) -> Vec<u8> {
    let mut out = Vec::new();
    out.extend_from_slice(&(data.len() as u32).to_be_bytes());
    out.extend_from_slice(kind);
    out.extend_from_slice(data);
    let mut crc_input = Vec::with_capacity(4 + data.len());
    crc_input.extend_from_slice(kind);
    crc_input.extend_from_slice(data);
    out.extend_from_slice(&crc32(&crc_input).to_be_bytes());
    out
}

fn encode_rgb_png(width: u32, height: u32, rgb: &[u8]) -> Vec<u8> {
    let row = width as usize * 3;
    let mut raw = Vec::with_capacity((row + 1) * height as usize);
    for y in 0..height as usize {
        raw.push(0);
        raw.extend_from_slice(&rgb[y * row..(y + 1) * row]);
    }
    let mut zlib = vec![0x78, 0x01];
    let blocks: Vec<&[u8]> = raw.chunks(65535).collect();
    for (index, block) in blocks.iter().enumerate() {
        let last = index + 1 == blocks.len();
        zlib.push(if last { 1 } else { 0 });
        let len = block.len() as u16;
        zlib.extend_from_slice(&len.to_le_bytes());
        zlib.extend_from_slice(&(!len).to_le_bytes());
        zlib.extend_from_slice(block);
    }
    zlib.extend_from_slice(&adler32(&raw).to_be_bytes());
    let mut png = vec![0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A];
    let mut ihdr = Vec::new();
    ihdr.extend_from_slice(&width.to_be_bytes());
    ihdr.extend_from_slice(&height.to_be_bytes());
    ihdr.extend_from_slice(&[8, 2, 0, 0, 0]);
    png.extend_from_slice(&chunk(b"IHDR", &ihdr));
    png.extend_from_slice(&chunk(b"IDAT", &zlib));
    png.extend_from_slice(&chunk(b"IEND", &[]));
    png
}
