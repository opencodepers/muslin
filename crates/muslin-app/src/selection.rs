//! Pure geometry helpers for the desktop 2D multi-select (bounds, item centres, validity).

use muslin_core::{
    build_buttonhole_mesh, build_trim_mesh, Pattern, PinTarget, PointField, SelectionItem,
    TackTarget, Vec2,
};

/// All anchor points of one selection item, in pattern millimetres.
pub(crate) fn item_points(pattern: &Pattern, item: &SelectionItem) -> Vec<Vec2> {
    let mut points = Vec::new();
    match item {
        SelectionItem::Point {
            piece,
            segment,
            field,
        } => {
            let Some(piece) = pattern.pieces.iter().find(|p| p.id == *piece) else {
                return points;
            };
            match field {
                PointField::Start => points.push(piece.outline.start),
                PointField::To => {
                    if let Some(seg) = segment
                        .as_deref()
                        .and_then(|id| piece.outline.segment_index(id))
                        .and_then(|i| piece.outline.segments.get(i))
                    {
                        points.push(seg.geometry.to());
                    }
                }
                PointField::C1 | PointField::C2 => {
                    if let Some(seg) = segment
                        .as_deref()
                        .and_then(|id| piece.outline.segment_index(id))
                        .and_then(|i| piece.outline.segments.get(i))
                    {
                        if let muslin_core::SegmentGeometry::Cubic { c1, c2, .. } = &seg.geometry {
                            points.push(if *field == PointField::C1 { *c1 } else { *c2 });
                        }
                    }
                }
            }
        }
        SelectionItem::Piece { piece } => {
            if let Some(piece) = pattern.pieces.iter().find(|p| p.id == *piece) {
                points.push(piece.outline.start);
                for seg in &piece.outline.segments {
                    points.push(seg.geometry.to());
                    if let muslin_core::SegmentGeometry::Cubic { c1, c2, .. } = &seg.geometry {
                        points.push(*c1);
                        points.push(*c2);
                    }
                }
            }
        }
        SelectionItem::Dart { piece, line } => {
            if let Some(piece) = pattern.pieces.iter().find(|p| p.id == *piece) {
                if let Some(dart) = piece
                    .internal_lines
                    .iter()
                    .find(|l| l.id == *line)
                    .and_then(|l| l.dart)
                {
                    points.push(dart.apex);
                    points.push(dart.leg_a);
                    points.push(dart.leg_b);
                }
            }
        }
        SelectionItem::Trim { trim } => {
            if let Some(center) = trim_center(pattern, trim) {
                points.push(center);
            }
        }
        SelectionItem::Buttonhole { buttonhole } => {
            if let Some(center) = buttonhole_center(pattern, buttonhole) {
                points.push(center);
            }
        }
        SelectionItem::Pin { pin } => {
            if let Some(pin) = pattern.pins.iter().find(|p| p.id == *pin) {
                if let Some(anchor) = pin_anchor(pattern, pin) {
                    points.push(anchor);
                }
            }
        }
        SelectionItem::Tack { tack } => {
            if let Some(tack) = pattern.tacks.iter().find(|t| t.id == *tack) {
                points.push(tack.at_a);
                match &tack.target {
                    TackTarget::Point { at, .. } => points.push(*at),
                    TackTarget::Line { start, end, .. } => {
                        points.push(*start);
                        points.push(*end);
                    }
                    TackTarget::Edge { .. } => {
                        if let Some((start, end)) =
                            muslin_core::tack_target_polyline(pattern, &tack.target)
                        {
                            points.push(start);
                            points.push(end);
                        }
                    }
                }
            }
        }
        SelectionItem::Pleat { pleat } => {
            if let Some(pleat) = pattern.pleats.iter().find(|p| p.id == *pleat) {
                points.push(pleat.start);
                points.push(pleat.end);
            }
        }
        SelectionItem::SeamAllowance { piece } => {
            if let Some(piece) = pattern.pieces.iter().find(|p| p.id == *piece) {
                points.push(piece.outline.start);
                for seg in &piece.outline.segments {
                    points.push(seg.geometry.to());
                }
            }
        }
    }
    points
}

/// Anchor of one pin group: its point target, or the start of its pinned seam line.
pub(crate) fn pin_anchor(pattern: &Pattern, pin: &muslin_core::PinGroup) -> Option<Vec2> {
    match &pin.target {
        PinTarget::Point { at } => Some(*at),
        PinTarget::Seam { seam } => {
            let piece = pattern.pieces.iter().find(|p| p.id == pin.piece)?;
            let seam = piece.seam_lines.iter().find(|s| s.id == *seam)?;
            let segment_id = seam.segment_ids.first()?;
            let index = piece.outline.segment_index(segment_id)?;
            piece.outline.segment_start(index)
        }
    }
}

/// Midpoint of a pleat fold line in pattern millimetres.
pub(crate) fn pleat_center(pattern: &Pattern, pleat_id: &str) -> Option<Vec2> {
    let pleat = pattern.pleats.iter().find(|p| p.id == pleat_id)?;
    Some(Vec2::new(
        (pleat.start.x + pleat.end.x) * 0.5,
        (pleat.start.y + pleat.end.y) * 0.5,
    ))
}

/// On-outline marker position for a piece's seam-allowance rules: the midpoint of the rule's
/// own outline segment, or of the piece's first outline segment for a piece-wide rule.
pub(crate) fn seam_allowance_anchor(pattern: &Pattern, piece_id: &str) -> Option<Vec2> {
    let piece = pattern.pieces.iter().find(|p| p.id == piece_id)?;
    let rule = pattern
        .seam_allowances
        .iter()
        .find(|rule| rule.piece == piece_id)?;
    let segment_id = rule
        .segment
        .clone()
        .or_else(|| piece.outline.segments.first().map(|s| s.id.clone()))?;
    let index = piece.outline.segment_index(&segment_id)?;
    let start = piece.outline.segment_start(index)?;
    let end = piece.outline.segments.get(index)?.geometry.to();
    Some(Vec2::new((start.x + end.x) * 0.5, (start.y + end.y) * 0.5))
}

fn mesh_center(mesh: &muslin_core::TrimMesh) -> Option<Vec2> {
    if mesh.vertices.is_empty() {
        return None;
    }
    let mut sx = 0.0;
    let mut sy = 0.0;
    for v in &mesh.vertices {
        sx += v.pos.x;
        sy += v.pos.y;
    }
    let n = mesh.vertices.len() as f64;
    Some(Vec2::new(sx / n, sy / n))
}

/// Centre of a trim's 2D mesh in pattern millimetres.
pub(crate) fn trim_center(pattern: &Pattern, trim_id: &str) -> Option<Vec2> {
    let trim = pattern.trims.iter().find(|t| t.id == trim_id)?;
    let piece = pattern.pieces.iter().find(|p| p.id == trim.piece)?;
    let mesh = build_trim_mesh(piece, trim).ok()?;
    mesh_center(&mesh)
}

/// Centre of a buttonhole's 2D mesh in pattern millimetres.
pub(crate) fn buttonhole_center(pattern: &Pattern, hole_id: &str) -> Option<Vec2> {
    let hole = pattern.buttonholes.iter().find(|h| h.id == hole_id)?;
    let piece = pattern.pieces.iter().find(|p| p.id == hole.piece)?;
    let mesh = build_buttonhole_mesh(piece, hole).ok()?;
    mesh_center(&mesh)
}

/// Bounding box (min, max) over all selected items, in pattern millimetres.
pub(crate) fn selection_bbox(pattern: &Pattern, items: &[SelectionItem]) -> Option<(Vec2, Vec2)> {
    let mut min = Vec2::new(f64::INFINITY, f64::INFINITY);
    let mut max = Vec2::new(f64::NEG_INFINITY, f64::NEG_INFINITY);
    let mut any = false;
    for item in items {
        for p in item_points(pattern, item) {
            any = true;
            min.x = min.x.min(p.x);
            min.y = min.y.min(p.y);
            max.x = max.x.max(p.x);
            max.y = max.y.max(p.y);
        }
    }
    if any && min.x.is_finite() && min.y.is_finite() && max.x.is_finite() && max.y.is_finite() {
        Some((min, max))
    } else {
        None
    }
}

/// Centre of the selection bounding box.
pub(crate) fn selection_centre(pattern: &Pattern, items: &[SelectionItem]) -> Option<Vec2> {
    let (min, max) = selection_bbox(pattern, items)?;
    Some(Vec2::new((min.x + max.x) * 0.5, (min.y + max.y) * 0.5))
}

/// True when the item still exists in the pattern (after undo, redo or an edit).
pub(crate) fn item_still_exists(pattern: &Pattern, item: &SelectionItem) -> bool {
    match item {
        SelectionItem::Point {
            piece,
            segment,
            field,
        } => {
            let Some(piece) = pattern.pieces.iter().find(|p| p.id == *piece) else {
                return false;
            };
            match field {
                PointField::Start => true,
                PointField::To => segment
                    .as_deref()
                    .is_some_and(|id| piece.outline.segment_index(id).is_some()),
                PointField::C1 | PointField::C2 => segment
                    .as_deref()
                    .and_then(|id| piece.outline.segment_index(id))
                    .and_then(|i| piece.outline.segments.get(i))
                    .is_some_and(|seg| {
                        matches!(seg.geometry, muslin_core::SegmentGeometry::Cubic { .. })
                    }),
            }
        }
        SelectionItem::Piece { piece } => pattern.pieces.iter().any(|p| p.id == *piece),
        SelectionItem::Dart { piece, line } => pattern
            .pieces
            .iter()
            .find(|p| p.id == *piece)
            .is_some_and(|p| {
                p.internal_lines
                    .iter()
                    .any(|l| l.id == *line && l.dart.is_some())
            }),
        SelectionItem::Trim { trim } => pattern.trims.iter().any(|t| t.id == *trim),
        SelectionItem::Buttonhole { buttonhole } => {
            pattern.buttonholes.iter().any(|b| b.id == *buttonhole)
        }
        SelectionItem::Pin { pin } => pattern.pins.iter().any(|p| p.id == *pin),
        SelectionItem::Tack { tack } => pattern.tacks.iter().any(|t| t.id == *tack),
        SelectionItem::Pleat { pleat } => pattern.pleats.iter().any(|p| p.id == *pleat),
        SelectionItem::SeamAllowance { piece } => {
            pattern.pieces.iter().any(|p| p.id == *piece)
                && pattern.seam_allowances.iter().any(|r| r.piece == *piece)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use muslin_core::templates::{create_pattern, TemplateKind};

    #[test]
    fn selection_helpers_cover_trim_and_buttonhole_centres_and_validity() {
        let pattern = create_pattern(TemplateKind::Ensemble, None);
        let trim_id = pattern.trims[0].id.clone();
        let hole_id = pattern.buttonholes[0].id.clone();
        let trim = SelectionItem::Trim {
            trim: trim_id.clone(),
        };
        let hole = SelectionItem::Buttonhole {
            buttonhole: hole_id.clone(),
        };
        assert!(item_still_exists(&pattern, &trim));
        assert!(item_still_exists(&pattern, &hole));
        let centre = selection_centre(&pattern, &[trim.clone(), hole.clone()]).expect("centre");
        let trim_c = trim_center(&pattern, &trim_id).expect("trim centre");
        let hole_c = buttonhole_center(&pattern, &hole_id).expect("hole centre");
        assert!((centre.x - (trim_c.x + hole_c.x) * 0.5).abs() < 1e-9);
        assert!((centre.y - (trim_c.y + hole_c.y) * 0.5).abs() < 1e-9);
        let missing = SelectionItem::Trim {
            trim: "no-such-trim".to_owned(),
        };
        assert!(!item_still_exists(&pattern, &missing));
        let (min, max) = selection_bbox(&pattern, &[trim]).expect("bbox");
        assert!(min.x <= max.x && min.y <= max.y);

        let mut pattern = pattern;
        let first_piece = pattern.pieces[0].id.clone();
        muslin_core::add_pin(
            &mut pattern,
            muslin_core::PinGroup {
                id: "sel-pin".to_owned(),
                piece: first_piece.clone(),
                target: PinTarget::Point {
                    at: Vec2::new(10.0, 20.0),
                },
                release_step: None,
            },
        )
        .unwrap();
        let pin = SelectionItem::Pin {
            pin: "sel-pin".to_owned(),
        };
        assert!(item_still_exists(&pattern, &pin));
        assert_eq!(item_points(&pattern, &pin), vec![Vec2::new(10.0, 20.0)]);
        muslin_core::set_piece_seam_allowance(&mut pattern, &first_piece, 8.0).unwrap();
        let allowance = SelectionItem::SeamAllowance {
            piece: first_piece.clone(),
        };
        assert!(item_still_exists(&pattern, &allowance));
        assert!(seam_allowance_anchor(&pattern, &first_piece).is_some());
        if let Some(tack) = pattern.tacks.first() {
            let item = SelectionItem::Tack {
                tack: tack.id.clone(),
            };
            assert!(item_still_exists(&pattern, &item));
            assert!(item_points(&pattern, &item).len() >= 2);
        }
        if let Some(pleat) = pattern.pleats.first() {
            let item = SelectionItem::Pleat {
                pleat: pleat.id.clone(),
            };
            assert!(item_still_exists(&pattern, &item));
            assert!(pleat_center(&pattern, &pleat.id).is_some());
            assert!(!item_points(&pattern, &item).is_empty());
        }
    }
}
