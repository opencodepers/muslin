//! Multi-select transforms and group delete in the pattern editor core.
//!
//! One `transform_selection` or `delete_selection` call is one validated edit, so the editors
//! record one undo step for a rotation, a move, or a delete of many items.

use muslin_core::edit::{
    add_dart, delete_selection, transform_selection, PointField, SelectionItem, SelectionTransform,
};
use muslin_core::math::Vec2;
use muslin_core::{create_pattern, SegmentGeometry, TemplateKind};

fn point_of(pattern: &muslin_core::Pattern, piece: &str, field: PointField) -> Vec2 {
    let outline = &pattern.piece(piece).expect("piece").outline;
    match field {
        PointField::Start => outline.start,
        PointField::To => outline.segments[0].geometry.to(),
        _ => unreachable!(),
    }
}

fn expect_mapped(point: Vec2, transform: &SelectionTransform) -> Vec2 {
    let (sin, cos) = transform.rotation_deg.to_radians().sin_cos();
    let rel = point - transform.pivot;
    transform.pivot
        + Vec2::new(rel.x * cos - rel.y * sin, rel.x * sin + rel.y * cos)
        + transform.translation
}

#[test]
fn transform_selection_moves_points_pieces_buttonholes_and_trims_as_one_edit() {
    let mut pattern = create_pattern(TemplateKind::Ensemble, None);
    let trim_piece = pattern.trims.first().expect("trim").piece.clone();
    let point_piece = pattern
        .pieces
        .iter()
        .map(|piece| piece.id.clone())
        .find(|id| *id != trim_piece && *id != pattern.pieces[1].id)
        .unwrap_or_else(|| pattern.pieces[0].id.clone());
    let first_segment = pattern.piece(&point_piece).unwrap().outline.segments[0]
        .id
        .clone();
    let point_before = point_of(&pattern, &point_piece, PointField::To);
    let second_piece = pattern.pieces[1].id.clone();
    let second_start_before = pattern.piece(&second_piece).unwrap().outline.start;
    let second_hole = pattern
        .buttonholes
        .iter()
        .find(|hole| hole.piece == second_piece)
        .or_else(|| pattern.buttonholes.first())
        .expect("ensemble has a buttonhole")
        .clone();
    let trim = pattern.trims.first().cloned().expect("ensemble has a trim");
    assert_ne!(trim.piece, second_piece, "the trim sits on another piece");
    let trim_before = trim.clone();
    let hole_before = pattern
        .buttonholes
        .iter()
        .find(|hole| hole.id == second_hole.id)
        .unwrap()
        .clone();

    let transform = SelectionTransform {
        pivot: Vec2::new(100.0, 120.0),
        translation: Vec2::new(12.5, -7.5),
        rotation_deg: 35.0,
    };
    let items = vec![
        SelectionItem::Point {
            piece: point_piece.clone(),
            segment: Some(first_segment),
            field: PointField::To,
        },
        SelectionItem::Piece {
            piece: trim.piece.clone(),
        },
        SelectionItem::Piece {
            piece: second_piece.clone(),
        },
        SelectionItem::Buttonhole {
            buttonhole: hole_before.id.clone(),
        },
        SelectionItem::Trim {
            trim: trim.id.clone(),
        },
    ];
    let moved = transform_selection(&mut pattern, &items, &transform).expect("transform applies");
    // The trim rode along with its selected piece, so four items were transformed directly.
    assert_eq!(moved, 4);
    pattern.validate().expect("pattern stays valid");

    let point_after = point_of(&pattern, &point_piece, PointField::To);
    let want = expect_mapped(point_before, &transform);
    assert!(
        point_after.distance(want) < 1e-9,
        "point {point_after:?} vs {want:?}"
    );
    let second_start_after = pattern.piece(&second_piece).unwrap().outline.start;
    let want_start = expect_mapped(second_start_before, &transform);
    assert!(second_start_after.distance(want_start) < 1e-9);
    let hole_after = pattern
        .buttonholes
        .iter()
        .find(|hole| hole.id == hole_before.id)
        .unwrap();
    assert!(
        hole_after
            .at
            .distance(expect_mapped(hole_before.at, &transform))
            < 1e-9
    );
    assert!((hole_after.angle_deg - (hole_before.angle_deg + 35.0)).abs() < 1e-9);
    // The trim is on a selected piece, so it follows that piece unchanged.
    let trim_after = pattern.trims.iter().find(|t| t.id == trim.id).unwrap();
    assert_eq!(trim_after.start_mm, trim_before.start_mm);
    assert_eq!(trim_after.offset_mm, trim_before.offset_mm);

    // Rejecting a bad transform leaves the pattern untouched.
    let before = pattern.clone();
    let bad = SelectionTransform {
        rotation_deg: f64::NAN,
        ..transform
    };
    assert!(transform_selection(&mut pattern, &items, &bad).is_err());
    assert_eq!(pattern, before);
}

#[test]
fn transform_selection_moves_a_trim_alone_along_its_edge_and_rotates_a_dart() {
    let mut pattern = create_pattern(TemplateKind::Ensemble, None);
    let trim = pattern.trims.first().cloned().expect("trim");
    let before_trim = trim.clone();
    let move_only = SelectionTransform {
        pivot: Vec2::new(0.0, 0.0),
        translation: Vec2::new(15.0, 0.0),
        rotation_deg: 0.0,
    };
    let moved = transform_selection(
        &mut pattern,
        &[SelectionItem::Trim {
            trim: trim.id.clone(),
        }],
        &move_only,
    )
    .expect("trim moves");
    assert_eq!(moved, 1);
    let after_trim = pattern.trims.iter().find(|t| t.id == trim.id).unwrap();
    assert_ne!(
        (after_trim.start_mm, after_trim.offset_mm),
        (before_trim.start_mm, before_trim.offset_mm),
        "the trim start or offset must change when moved on its own"
    );

    // A dart rotates around the selection centre with its legs and line kept in sync.
    let piece = pattern.pieces[0].id.clone();
    let bounds = pattern.piece(&piece).unwrap().outline.start;
    add_dart(
        &mut pattern,
        &piece,
        "dart-sel",
        "Selection dart",
        Vec2::new(20.0, 40.0) + bounds,
        Vec2::new(10.0, 100.0) + bounds,
        Vec2::new(30.0, 100.0) + bounds,
    )
    .expect("dart added");
    let dart_before = pattern
        .piece(&piece)
        .unwrap()
        .internal_lines
        .iter()
        .find(|line| line.id == "dart-sel")
        .and_then(|line| line.dart)
        .expect("dart");
    let rotate = SelectionTransform {
        pivot: Vec2::new(50.0, 60.0),
        translation: Vec2::new(0.0, 0.0),
        rotation_deg: 90.0,
    };
    transform_selection(
        &mut pattern,
        &[SelectionItem::Dart {
            piece: piece.clone(),
            line: "dart-sel".to_owned(),
        }],
        &rotate,
    )
    .expect("dart rotates");
    let dart_after = pattern
        .piece(&piece)
        .unwrap()
        .internal_lines
        .iter()
        .find(|line| line.id == "dart-sel")
        .unwrap();
    let dart = dart_after.dart.expect("dart kept");
    assert!(dart.apex.distance(expect_mapped(dart_before.apex, &rotate)) < 1e-9);
    assert!(
        dart.leg_a
            .distance(expect_mapped(dart_before.leg_a, &rotate))
            < 1e-9
    );
    assert!(
        dart.leg_b
            .distance(expect_mapped(dart_before.leg_b, &rotate))
            < 1e-9
    );
    assert!((dart.intake_mm() - dart_before.intake_mm()).abs() < 1e-6);
    assert!(dart_after.path.start.distance(dart.apex) < 1e-9);
}

#[test]
fn delete_selection_removes_points_darts_trims_buttonholes_and_pieces_together() {
    let mut pattern = create_pattern(TemplateKind::Ensemble, None);
    // A fresh blank piece has free outline segments and a dart to delete with the group.
    muslin_core::edit::add_blank_piece(
        &mut pattern,
        "sheet",
        "Sheet",
        &[
            Vec2::new(0.0, 0.0),
            Vec2::new(120.0, 0.0),
            Vec2::new(120.0, 160.0),
            Vec2::new(0.0, 160.0),
        ],
        0,
    )
    .expect("blank piece added");
    let piece = "sheet".to_owned();
    let free_segment = pattern.piece(&piece).unwrap().outline.segments[0]
        .id
        .clone();
    let segment_count = pattern.piece(&piece).unwrap().outline.segments.len();
    add_dart(
        &mut pattern,
        &piece,
        "dart-del",
        "Delete me",
        Vec2::new(60.0, 40.0),
        Vec2::new(50.0, 100.0),
        Vec2::new(70.0, 100.0),
    )
    .expect("dart added");
    let trim = pattern.trims.first().cloned().expect("trim");
    let hole = pattern.buttonholes.first().cloned().expect("buttonhole");
    let trim_count = pattern.trims.len();
    let hole_count = pattern.buttonholes.len();

    let removed = delete_selection(
        &mut pattern,
        &[
            SelectionItem::Point {
                piece: piece.clone(),
                segment: Some(free_segment),
                field: PointField::To,
            },
            SelectionItem::Dart {
                piece: piece.clone(),
                line: "dart-del".to_owned(),
            },
            SelectionItem::Trim {
                trim: trim.id.clone(),
            },
            SelectionItem::Buttonhole {
                buttonhole: hole.id.clone(),
            },
        ],
    )
    .expect("group delete applies");
    assert_eq!(removed, 4);
    pattern.validate().expect("pattern stays valid");
    assert_eq!(
        pattern.piece(&piece).unwrap().outline.segments.len(),
        segment_count - 1
    );
    assert!(!pattern
        .piece(&piece)
        .unwrap()
        .internal_lines
        .iter()
        .any(|line| line.id == "dart-del"));
    assert!(!pattern.trims.iter().any(|t| t.id == trim.id));
    assert!(!pattern.buttonholes.iter().any(|h| h.id == hole.id));
    assert_eq!(pattern.trims.len(), trim_count - 1);
    assert_eq!(pattern.buttonholes.len(), hole_count - 1);

    // Deleting a piece removes its trims, buttonholes and sewing relations in one edit.
    let victim = trim.piece.clone();
    let victim_sewing = pattern
        .sewing
        .iter()
        .filter(|rel| rel.a.piece == victim || rel.b.piece == victim)
        .count();
    let victim_trims = pattern.trims.iter().filter(|t| t.piece == victim).count();
    let pieces_before = pattern.pieces.len();
    delete_selection(
        &mut pattern,
        &[SelectionItem::Piece {
            piece: victim.clone(),
        }],
    )
    .expect("piece delete");
    pattern.validate().expect("pattern stays valid");
    assert_eq!(pattern.pieces.len(), pieces_before - 1);
    assert!(pattern.piece(&victim).is_none());
    assert!(pattern.trims.iter().all(|t| t.piece != victim));
    assert!(pattern.buttonholes.iter().all(|h| h.piece != victim));
    assert!(pattern
        .sewing
        .iter()
        .all(|rel| rel.a.piece != victim && rel.b.piece != victim));
    assert_eq!(pattern.trims.len(), trim_count - 1 - victim_trims);
    let _ = victim_sewing;

    // A bad delete is rejected without changing the pattern.
    let before = pattern.clone();
    assert!(delete_selection(
        &mut pattern,
        &[SelectionItem::Trim {
            trim: "no-such-trim".to_owned(),
        }]
    )
    .is_err());
    assert_eq!(pattern, before);

    // Every point on the only remaining piece cannot be deleted; the last piece cannot go.
    let mut single = create_pattern(TemplateKind::Panel, None);
    let piece = single.pieces[0].id.clone();
    assert!(delete_selection(&mut single, &[SelectionItem::Piece { piece }]).is_err());
    let _ = SegmentGeometry::Line {
        to: Vec2::new(0.0, 0.0),
    };
}
