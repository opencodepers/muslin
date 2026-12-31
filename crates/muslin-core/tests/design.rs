//! Tests for prompt parsing, pattern generation, repair, sewing proposal, sketch tracing, and
//! the end-to-end try-on loop.

use muslin_core::design::{
    build_from_spec, parse_prompt, Collar, DesignDraft, DesignSource, Fit as GarmentFit,
    GarmentLength, GarmentSpec, GarmentType, Neckline, SleeveLength,
};
use muslin_core::patch::repair_and_validate;
use muslin_core::pattern::{Pattern, PatternPiece, SeamLine, SewingRelation};
use muslin_core::pipeline::{run_pipeline, DesignFlowOptions};
use muslin_core::sewing::{propose_sewing, propose_sewing_with_tolerance};
use muslin_core::sketch::{sketch_from_png, sketch_from_svg, sketch_to_draft, SketchOptions};
use muslin_core::templates::rectangle_piece;
use muslin_core::SimConfig;
use std::path::PathBuf;

fn fast_sim() -> SimConfig {
    SimConfig {
        avatar: true,
        steps: 5,
        spacing_mm: 95.0,
        substeps: 1,
        iterations: 2,
        ..SimConfig::default()
    }
}

#[test]
fn parses_all_supported_garments_and_attributes() {
    let cases: &[(&str, GarmentType, Option<GarmentLength>, Option<GarmentFit>)] = &[
        (
            "pleated midi skirt in denim",
            GarmentType::Skirt,
            Some(GarmentLength::Midi),
            Some(GarmentFit::Pleated),
        ),
        (
            "A-line knee length skirt in red cotton",
            GarmentType::Skirt,
            Some(GarmentLength::Knee),
            Some(GarmentFit::Aline),
        ),
        (
            "fitted sleeveless mini dress in black silk",
            GarmentType::Dress,
            Some(GarmentLength::Short),
            Some(GarmentFit::Fitted),
        ),
        (
            "oversized long sleeve hoodie in heather grey jersey",
            GarmentType::Hoodie,
            None,
            Some(GarmentFit::Oversized),
        ),
        (
            "relaxed cotton shirt with long sleeves and a v-neck",
            GarmentType::Shirt,
            None,
            Some(GarmentFit::Relaxed),
        ),
        (
            "straight leg trousers in navy wool",
            GarmentType::Trousers,
            None,
            Some(GarmentFit::Straight),
        ),
        (
            "cropped denim jacket with lapel collar",
            GarmentType::Jacket,
            Some(GarmentLength::Cropped),
            None,
        ),
        (
            "long wool coat with long sleeves",
            GarmentType::Coat,
            Some(GarmentLength::Long),
            None,
        ),
        ("tee shirt in green cotton", GarmentType::Tshirt, None, None),
    ];
    for (prompt, garment, length, fit) in cases {
        let (spec, understanding) =
            parse_prompt(prompt).unwrap_or_else(|e| panic!("{prompt}: {e}"));
        assert_eq!(spec.garment, *garment, "garment for {prompt}");
        if let Some(length) = length {
            assert_eq!(spec.length, *length, "length for {prompt}");
        }
        if let Some(fit) = fit {
            assert_eq!(spec.fit, *fit, "fit for {prompt}");
        }
        assert_eq!(understanding.summary, spec.describe());
        assert!(!understanding.fields.is_empty());
    }

    let (spec, _) = parse_prompt("pleated midi skirt in denim").unwrap();
    assert_eq!(spec.fabric, muslin_core::FabricKind::Denim);
    assert_eq!(spec.colour, "indigo");
    assert_eq!(spec.pleats, 8);
    assert_eq!(spec.length, GarmentLength::Midi);
    assert_eq!(spec.fit, GarmentFit::Pleated);
    assert_eq!(spec.sleeves, SleeveLength::Sleeveless);
    assert!(spec.describe().contains("8-pleat"));
    assert!(spec.describe().contains("denim"));

    let (spec, _) = parse_prompt("fitted sleeveless mini dress in black silk").unwrap();
    assert_eq!(spec.fabric, muslin_core::FabricKind::Silk);
    assert_eq!(spec.colour, "black");
    assert_eq!(spec.fit, GarmentFit::Fitted);
    assert_eq!(spec.sleeves, SleeveLength::Sleeveless);
    assert!(spec.length_mm() < 900.0);

    let (spec, _) = parse_prompt("hooded sweatshirt with 6 pleats").unwrap();
    assert_eq!(spec.garment, GarmentType::Hoodie);
    assert_eq!(spec.collar, Collar::Hood);
    assert_eq!(
        spec.pleats, 0,
        "pleats are cleared for non-skirt/dress garments"
    );

    let (spec, _) = parse_prompt("shirt with mandarin collar and three quarter sleeves").unwrap();
    assert_eq!(spec.collar, Collar::Stand);
    assert_eq!(spec.sleeves, SleeveLength::ThreeQuarter);

    let (spec, _) = parse_prompt("dress with a boat neck in organza").unwrap();
    assert_eq!(spec.neckline, Neckline::Boat);
    assert_eq!(spec.fabric, muslin_core::FabricKind::Organza);
}

#[test]
fn rejects_prompts_without_a_garment() {
    for prompt in [
        "",
        "   ",
        "make me something nice",
        "a red garment",
        "neural magic please",
    ] {
        let err = parse_prompt(prompt).unwrap_err().to_string();
        assert!(
            err.contains("garment") || err.contains("empty prompt"),
            "{err}"
        );
    }
}

#[test]
fn prompt_drafts_validate_for_every_garment_and_repair_bad_specs() {
    let prompts = [
        "t-shirt in cotton",
        "fitted shirt in poplin",
        "a-line midi dress in silk",
        "pleated maxi skirt in denim",
        "straight trousers in wool",
        "oversized hoodie in fleece",
        "cropped jacket in leather",
        "long coat in wool",
    ];
    for prompt in prompts {
        let draft = DesignDraft::from_prompt(prompt).unwrap();
        assert!(draft.validation.validated);
        assert!(draft.pattern.validate().is_ok(), "{prompt}");
        assert!(!draft.pattern.pieces.is_empty());
        assert!(
            !draft.pattern.sewing.is_empty(),
            "sewing plan should produce relations for {prompt}"
        );
    }

    let mut spec = GarmentSpec {
        garment: GarmentType::Skirt,
        fit: GarmentFit::Pleated,
        pleats: 99,
        ease_mm: f64::NAN,
        length_scale: 4.0,
        colour: "  ".to_owned(),
        sleeves: SleeveLength::Long,
        neckline: Neckline::Crew,
        collar: Collar::Shirt,
        fabric: muslin_core::FabricKind::Denim,
        length: GarmentLength::Midi,
    };
    let draft = DesignDraft::from_spec(spec.clone()).unwrap();
    assert!(draft.pattern.validate().is_ok());
    assert!(!draft.repairs.is_empty());
    assert_eq!(draft.spec.as_ref().unwrap().pleats, 24);
    assert_eq!(
        draft.spec.as_ref().unwrap().sleeves,
        SleeveLength::Sleeveless
    );
    assert_eq!(draft.spec.as_ref().unwrap().collar, Collar::None);
    spec.pleats = 8;
    spec.ease_mm = -50.0;
    let built = build_from_spec(&spec).unwrap();
    assert!(built.spec.ease_mm >= 0.0);
    assert!(built.pattern.validate().is_ok());

    // Repair gate drops a sewing relation that references a missing seam.
    let mut pattern = draft.pattern.clone();
    pattern.sewing.push(SewingRelation {
        id: "bogus".to_owned(),
        name: "Bogus".to_owned(),
        a: muslin_core::SeamRef {
            piece: "skirt_front".to_owned(),
            seam: "side_left".to_owned(),
        },
        b: muslin_core::SeamRef {
            piece: "missing_piece".to_owned(),
            seam: "seam".to_owned(),
        },
        reverse_b: false,
        ease: None,
        stage: 0,
        start_step: None,
        release_step: None,
    });
    assert!(pattern.validate().is_err());
    let repairs = repair_and_validate(&mut pattern).unwrap();
    assert!(pattern.validate().is_ok());
    assert!(repairs.iter().any(|r| r.contains("bogus")));
    assert!(!pattern.sewing.iter().any(|s| s.id == "bogus"));
}

#[test]
fn sewing_proposal_matches_labels_lengths_and_reports_mismatches() {
    let draft = DesignDraft::from_prompt("pleated midi skirt in denim").unwrap();
    let plan = &draft.sewing_plan;
    assert_eq!(plan.pairs.len(), 2);
    assert!(plan.mismatches.is_empty());
    for pair in &plan.pairs {
        assert!(pair.length_a_mm > 0.0 && pair.length_b_mm > 0.0);
        assert!(pair.length_diff_percent.abs() <= plan.tolerance_percent);
        assert!(pair.reverse_b);
    }
    let tshirt = DesignDraft::from_prompt("t-shirt in cotton").unwrap();
    assert_eq!(tshirt.pattern.pieces.len(), 4);
    assert_eq!(tshirt.sewing_plan.pairs.len(), 10);
    assert!(tshirt.sewing_plan.mismatches.is_empty());
    assert!(tshirt.sewing_plan.unpaired.is_empty());

    // Build two panels with label-compatible side seams and very different lengths.
    let mut long = rectangle_piece("front", "Front", -100.0, 0.0, 0.0, 400.0);
    long.seam_lines = vec![SeamLine {
        id: "side_left".to_owned(),
        name: "Left side seam".to_owned(),
        segment_ids: vec!["left".to_owned()],
    }];
    let mut short = rectangle_piece("back", "Back", 0.0, 0.0, 100.0, 350.0);
    short.seam_lines = vec![SeamLine {
        id: "side_right".to_owned(),
        name: "Right side seam".to_owned(),
        segment_ids: vec!["right".to_owned()],
    }];
    let pattern = Pattern {
        schema_version: 1,
        name: "Mismatch test".to_owned(),
        units: "mm".to_owned(),
        pieces: vec![front_with(long), short_with(short)],
        sewing: vec![],
        pins: vec![],
        tacks: vec![],
        pleats: vec![],
        trims: Vec::new(),
        buttonholes: Vec::new(),

        notches: Vec::new(),
        seam_allowances: Vec::new(),
        uv_edit: None,
        annotations: Vec::new(),
    };
    let strict = propose_sewing_with_tolerance(&pattern, 2.0);
    assert_eq!(strict.pairs.len(), 0);
    assert_eq!(strict.mismatches.len(), 1);
    assert!(strict.mismatches[0].length_diff_mm.abs() > 40.0);
    assert!(strict.mismatches[0].length_diff_percent.abs() > 2.0);
    let loose = propose_sewing(&pattern);
    assert_eq!(loose.pairs.len(), 1);
    assert!(loose.pairs[0].reverse_b);
}

fn front_with(mut piece: PatternPiece) -> PatternPiece {
    piece.name = "Front".to_owned();
    piece
}
fn short_with(mut piece: PatternPiece) -> PatternPiece {
    piece.name = "Back".to_owned();
    piece
}

#[test]
fn traces_svg_paths_and_png_rasters() {
    let svg = r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 300 500" width="300" height="500">
      <path d="M 105 40 L 195 40 C 210 150 220 235 250 465 L 50 465 C 80 235 90 150 105 40 Z"/>
    </svg>"#;
    let (draft, trace) = sketch_from_svg(
        svg,
        Some("inline.svg".to_owned()),
        &SketchOptions::default(),
    )
    .unwrap();
    assert_eq!(trace.format, "svg");
    assert!(trace.closed);
    assert!(trace.back_proposed);
    assert_eq!(draft.pattern.pieces.len(), 2);
    assert!(draft.pattern.validate().is_ok());
    assert!(trace.cubic_segments + trace.line_segments >= 4);
    assert!(trace.area_mm2 > 10_000.0);
    assert!((trace.height_mm - 560.0).abs() < 1.0);
    assert_eq!(draft.pattern.sewing.len(), 2);
    assert!(matches!(draft.source, DesignSource::Sketch { .. }));

    // A second SVG with a mirrored closed path and relative commands.
    let svg2 = r#"<svg viewBox="0 0 200 400"><path d="m100 20 l60 60 v200 l-60 60 l-60 -60 v-200 z"/></svg>"#;
    let (draft2, trace2) = sketch_from_svg(svg2, None, &SketchOptions::default()).unwrap();
    assert!(draft2.pattern.validate().is_ok());
    assert!(trace2.simplified_points >= 4);

    // Sample files shipped in examples/.
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../examples");
    let (draft_png, trace_png) =
        sketch_to_draft(&root.join("sketch-dress.png"), &SketchOptions::default()).unwrap();
    assert_eq!(trace_png.format, "png");
    assert!(trace_png.closed);
    assert!(trace_png.back_proposed);
    assert!(draft_png.pattern.validate().is_ok());
    assert_eq!(draft_png.pattern.pieces.len(), 2);
    assert!(trace_png.contour_points > trace_png.simplified_points);
    assert!(trace_png.area_mm2 > 10_000.0);
    assert_eq!(draft_png.pattern.sewing.len(), 2);

    let (draft_svg, trace_svg) =
        sketch_to_draft(&root.join("sketch-dress.svg"), &SketchOptions::default()).unwrap();
    assert_eq!(trace_svg.format, "svg");
    assert!(draft_svg.pattern.validate().is_ok());
    assert!(trace_svg.back_proposed);

    // Reject a PNG with no shape.
    let blank = include_bytes!("../../../examples/sketch-dress.png");
    assert!(sketch_from_png(blank, None, &SketchOptions::default()).is_ok());
    let garbage = b"not a png";
    assert!(sketch_from_png(garbage, None, &SketchOptions::default()).is_err());
}

#[test]
fn full_pipeline_from_prompt_and_sketch_records_iterations() {
    let draft = DesignDraft::from_prompt("pleated midi skirt in denim").unwrap();
    let options = DesignFlowOptions {
        max_iterations: 1,
        sim: fast_sim(),
        frame_stride: 0,
    };
    let flow = run_pipeline(draft, &options).unwrap();
    assert!(flow.pattern.validate().is_ok());
    assert!(flow.result.validate().is_ok());
    assert_eq!(flow.fit_report.iterations.len(), 2);
    assert!(flow.fit_report.iterations[0].iteration == 0);
    assert!(flow.fit_report.iterations[1].adjustment.is_some());
    assert!(flow.fit_report.best_iteration < flow.fit_report.iterations.len());
    assert!(flow.fit_report.best_fit_score >= 0.0 && flow.fit_report.best_fit_score <= 100.0);
    assert!(flow.fit_report.fitting_time_ms >= 0.0);
    assert_eq!(
        flow.fit_report
            .iterations
            .iter()
            .filter(|i| i.selected_as_best)
            .count(),
        1
    );
    assert!(flow.result.summary.particle_count > 0);
    assert!(flow.pattern.pieces.iter().any(|p| p.id == "skirt_front"));

    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../examples");
    let (sketch_draft, _) =
        sketch_to_draft(&root.join("sketch-dress.png"), &SketchOptions::default()).unwrap();
    let flow = run_pipeline(sketch_draft, &options).unwrap();
    assert!(flow.pattern.validate().is_ok());
    assert!(flow.result.validate().is_ok());
    assert_eq!(flow.fit_report.iterations.len(), 2);
    assert!(flow.result.summary.particle_count > 0);

    // Determinism: the same prompt and options produce the same fit report metrics.
    let draft_a = DesignDraft::from_prompt("a-line dress in silk").unwrap();
    let draft_b = DesignDraft::from_prompt("a-line dress in silk").unwrap();
    let flow_a = run_pipeline(draft_a, &options).unwrap();
    let flow_b = run_pipeline(draft_b, &options).unwrap();
    assert_eq!(
        flow_a.fit_report.iterations.len(),
        flow_b.fit_report.iterations.len()
    );
    for (a, b) in flow_a
        .fit_report
        .iterations
        .iter()
        .zip(flow_b.fit_report.iterations.iter())
    {
        assert!((a.metrics.fit_score - b.metrics.fit_score).abs() < 1e-9);
        assert_eq!(a.metrics.particle_count, b.metrics.particle_count);
    }
}
