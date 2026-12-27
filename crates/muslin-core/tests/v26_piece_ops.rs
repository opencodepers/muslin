//! Piece operations added in v2.8.0: duplicate with a new name, mirror, and grade a whole
//! set of sizes in one validated edit (one undo step per call).

use muslin_core::edit::{
    add_buttonhole, add_dart, add_pin, add_pleat, add_seam, add_trim, duplicate_piece, grade_set,
    mirror_piece,
};
use muslin_core::markings::add_notch;
use muslin_core::{
    create_pattern, set_piece_seam_allowance, Buttonhole, GradeSize, NotchKind, Pattern, PinGroup,
    PinTarget, Pleat, PleatKind, SegmentGeometry, TemplateKind, Trim, TrimAttachment, TrimKind,
    Vec2,
};

fn outline_points(pattern: &Pattern, piece: &str) -> Vec<Vec2> {
    let outline = &pattern.piece(piece).expect("piece").outline;
    let mut points = vec![outline.start];
    for segment in &outline.segments {
        points.push(segment.geometry.to());
        if let SegmentGeometry::Cubic { c1, c2, .. } = segment.geometry {
            points.push(c1);
            points.push(c2);
        }
    }
    points
}

fn bbox_x(pattern: &Pattern, piece: &str) -> (f64, f64) {
    let points = outline_points(pattern, piece);
    let min = points.iter().map(|p| p.x).fold(f64::INFINITY, f64::min);
    let max = points.iter().map(|p| p.x).fold(f64::NEG_INFINITY, f64::max);
    (min, max)
}

fn signed_area(pattern: &Pattern, piece: &str) -> f64 {
    let polygon = pattern.piece(piece).expect("piece").outline.flatten(0.25);
    let mut sum = 0.0;
    for (index, a) in polygon.iter().enumerate() {
        let b = polygon[(index + 1) % polygon.len()];
        sum += a.x * b.y - b.x * a.y;
    }
    sum * 0.5
}

#[test]
fn duplicate_piece_adds_one_named_copy_as_one_edit() {
    let mut pattern = create_pattern(TemplateKind::Ensemble, None);
    let piece = pattern
        .trims
        .first()
        .expect("ensemble has a trim")
        .piece
        .clone();
    let pieces_before = pattern.pieces.len();
    let trims_before = pattern.trims.len();
    let holes_before = pattern.buttonholes.len();
    let sewing_before = pattern.sewing.len();
    let original = pattern.piece(&piece).unwrap().clone();

    duplicate_piece(&mut pattern, &piece, "front-copy", "Front copy").expect("duplicate");
    pattern.validate().expect("pattern stays valid");
    assert_eq!(pattern.pieces.len(), pieces_before + 1);
    let copy = pattern.piece("front-copy").expect("copy exists");
    assert_eq!(copy.name, "Front copy");
    assert_eq!(copy.outline, original.outline);
    assert_eq!(copy.internal_lines, original.internal_lines);
    assert_eq!(copy.seam_lines, original.seam_lines);
    // Trims, buttonholes and sewing stay with the source piece only.
    assert_eq!(pattern.trims.len(), trims_before);
    assert_eq!(pattern.buttonholes.len(), holes_before);
    assert_eq!(pattern.sewing.len(), sewing_before);
    assert!(pattern.trims.iter().all(|trim| trim.piece != "front-copy"));

    // A duplicate id and an empty name are rejected and leave the pattern unchanged.
    let before = pattern.clone();
    assert!(duplicate_piece(&mut pattern, &piece, "front-copy", "Again").is_err());
    assert!(duplicate_piece(&mut pattern, &piece, "front-copy-2", "   ").is_err());
    assert!(duplicate_piece(&mut pattern, "missing-piece", "x", "X").is_err());
    assert_eq!(pattern, before);
}

#[test]
fn mirror_piece_reflects_geometry_in_place_and_keeps_the_outline_winding() {
    let mut pattern = create_pattern(TemplateKind::Panel, None);
    let piece = pattern.pieces[0].id.clone();
    let start = pattern.pieces[0].outline.start;
    let segment = pattern.pieces[0].outline.segments[0].id.clone();
    let outline_before = pattern.pieces[0].outline.clone();
    let (min_x, max_x) = bbox_x(&pattern, &piece);
    let cx = (min_x + max_x) * 0.5;
    let area_before = signed_area(&pattern, &piece);

    add_dart(
        &mut pattern,
        &piece,
        "d1",
        "Dart",
        Vec2::new(cx + 15.0, start.y + 120.0),
        Vec2::new(cx + 45.0, start.y + 260.0),
        Vec2::new(cx + 25.0, start.y + 260.0),
    )
    .expect("dart added");
    add_pleat(
        &mut pattern,
        Pleat {
            id: "p1".to_owned(),
            name: "Pleat".to_owned(),
            piece: piece.clone(),
            start: Vec2::new(cx + 10.0, start.y + 50.0),
            end: Vec2::new(cx + 10.0, start.y + 320.0),
            width_mm: 30.0,
            depth_mm: 12.0,
            kind: PleatKind::Knife,
            count: 1,
            spacing_mm: 0.0,
            fold_direction: 1,
        },
    )
    .expect("pleat added");
    add_buttonhole(
        &mut pattern,
        Buttonhole {
            id: "bh1".to_owned(),
            name: "Buttonhole".to_owned(),
            piece: piece.clone(),
            at: Vec2::new(cx + 35.0, start.y + 200.0),
            angle_deg: 30.0,
            length_mm: 18.0,
        },
    )
    .expect("buttonhole added");
    add_pin(
        &mut pattern,
        PinGroup {
            id: "pin1".to_owned(),
            piece: piece.clone(),
            target: PinTarget::Point {
                at: Vec2::new(cx + 40.0, start.y + 300.0),
            },
            release_step: None,
        },
    )
    .expect("pin added");
    add_notch(
        &mut pattern,
        &piece,
        &segment,
        0.25,
        NotchKind::Single,
        8.0,
        None,
        Some("n1".to_owned()),
    )
    .expect("notch added");
    add_seam(
        &mut pattern,
        &piece,
        "seam-x",
        "Edge",
        vec![segment.clone()],
    )
    .expect("seam added");
    add_trim(
        &mut pattern,
        Trim {
            id: "trim1".to_owned(),
            name: "Button".to_owned(),
            piece: piece.clone(),
            kind: TrimKind::Button,
            attachment: TrimAttachment::Seam {
                seam: "seam-x".to_owned(),
            },
            spacing_mm: 60.0,
            size_mm: 16.0,
            offset_mm: 4.0,
            start_mm: 20.0,
            material: muslin_core::FabricKind::Denim,
            buttonhole: None,
            fastened: true,
            open_fraction: 0.0,
        },
    )
    .expect("trim added");
    set_piece_seam_allowance(&mut pattern, &piece, 12.0).expect("allowance set");
    let dart_before = pattern.pieces[0].internal_lines[0].dart.expect("dart");
    let trim_length = muslin_core::sewing::seam_length_mm(pattern.piece(&piece).unwrap(), "seam-x")
        .expect("seam length");

    mirror_piece(&mut pattern, &piece).expect("mirror applies");
    pattern.validate().expect("mirrored pattern stays valid");

    // Bounding box stays centred on cx: the extents swap about cx.
    let (new_min_x, new_max_x) = bbox_x(&pattern, &piece);
    assert!((new_min_x - (2.0 * cx - max_x)).abs() < 1e-9, "{new_min_x}");
    assert!((new_max_x - (2.0 * cx - min_x)).abs() < 1e-9, "{new_max_x}");
    // Winding stays counter-clockwise and the area is unchanged.
    let area_after = signed_area(&pattern, &piece);
    assert!(area_before > 0.0, "panel outline starts counter-clockwise");
    assert!(area_after > 0.0, "mirrored outline stays counter-clockwise");
    assert!((area_after - area_before).abs() < 1.0);
    // The mirrored start point reflects about cx.
    let mirrored_start = pattern.pieces[0].outline.start;
    assert!((mirrored_start.x - (2.0 * cx - start.x)).abs() < 1e-9);
    assert!((mirrored_start.y - start.y).abs() < 1e-9);

    // Internal line, dart, pleat, buttonhole, pin and notch follow the mirror.
    let dart_after = pattern.pieces[0].internal_lines[0].dart.expect("dart kept");
    assert!((dart_after.apex.x - (2.0 * cx - dart_before.apex.x)).abs() < 1e-9);
    assert!((dart_after.leg_a.x - (2.0 * cx - dart_before.leg_a.x)).abs() < 1e-9);
    assert!((dart_after.leg_b.x - (2.0 * cx - dart_before.leg_b.x)).abs() < 1e-9);
    let pleat = &pattern.pleats[0];
    assert!((pleat.start.x - (2.0 * cx - (cx + 10.0))).abs() < 1e-9);
    assert_eq!(pleat.fold_direction, -1);
    let hole = &pattern.buttonholes[0];
    assert!((hole.at.x - (2.0 * cx - (cx + 35.0))).abs() < 1e-9);
    assert!((hole.angle_deg - 150.0).abs() < 1e-9);
    let pin = pattern
        .pins
        .iter()
        .find(|pin| pin.id == "pin1")
        .expect("added pin");
    match &pin.target {
        PinTarget::Point { at } => {
            assert!((at.x - (2.0 * cx - (cx + 40.0))).abs() < 1e-9);
            assert!((at.y - (start.y + 300.0)).abs() < 1e-9);
        }
        other => panic!("unexpected pin target {other:?}"),
    }
    let notch = &pattern.notches[0];
    assert!((notch.t - 0.75).abs() < 1e-9, "notch t {}", notch.t);
    // Seam-attached trim keeps its offset and lands on the mirrored point of the edge.
    let trim = &pattern.trims[0];
    assert!((trim.offset_mm - 4.0).abs() < 1e-9);
    assert!((trim.start_mm - (trim_length - 20.0)).abs() < 1e-9);
    // Seam allowance rule is kept.
    assert!(pattern
        .seam_allowances
        .iter()
        .any(|rule| rule.piece == piece && (rule.allow_mm - 12.0).abs() < 1e-9));

    // The seam line stays contiguous in the new outline order and keeps its segment id.
    let seam = &pattern.pieces[0].seam_lines[0];
    assert_eq!(seam.segment_ids, vec![segment.clone()]);

    // Mirroring again restores the original outline start and keeps the pattern valid.
    mirror_piece(&mut pattern, &piece).expect("second mirror");
    pattern.validate().expect("double mirror stays valid");
    let restored = pattern.pieces[0].outline.start;
    assert!((restored.x - start.x).abs() < 1e-9);
    assert!((restored.y - start.y).abs() < 1e-9);
    let _ = outline_before;
}

#[test]
fn grade_set_grades_every_size_in_one_edit() {
    let mut pattern = create_pattern(TemplateKind::Tshirt, None);
    let pieces = pattern.pieces.len();
    let before = pattern.clone();
    grade_set(&mut pattern, GradeSize::M, &GradeSize::ALL, 40.0).expect("grade set applies");
    pattern.validate().expect("graded nest stays valid");
    assert_eq!(pattern.pieces.len(), pieces * GradeSize::ALL.len());
    for size in GradeSize::ALL {
        let suffix = format!("@{}", size.as_str());
        assert!(
            pattern
                .pieces
                .iter()
                .any(|piece| piece.id.ends_with(&suffix)),
            "missing size copy {suffix}"
        );
    }
    assert!(pattern.name.contains("graded nest"));
    assert!(pattern
        .pieces
        .iter()
        .any(|piece| piece.name.contains("[XXL]")));

    // A bad spacing is rejected and leaves the pattern unchanged.
    let graded = pattern.clone();
    assert!(grade_set(&mut pattern, GradeSize::M, &GradeSize::ALL, -5.0).is_err());
    assert!(grade_set(&mut pattern, GradeSize::M, &[], 40.0).is_err());
    assert_eq!(pattern, graded);
    let _ = before;
}
