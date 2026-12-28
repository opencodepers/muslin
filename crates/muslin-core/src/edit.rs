//! Pattern editing operations shared by the desktop editor, CLI, and MCP server.
//!
//! Every operation edits a clone, validates the result, and only then replaces the original
//! pattern. A rejected edit therefore leaves the pattern exactly as it was.

use crate::error::{MuslinError, Result};
use crate::grading::{grade_nest, GradeSize};
use crate::math::Vec2;
use crate::pattern::{
    BezierPath, Buttonhole, DartSpec, InternalLine, InternalLineKind, PathSegment, Pattern,
    PatternPiece, PinGroup, PinTarget, Pleat, SeamLine, SegmentGeometry, Tack, TackTarget, Trim,
    TrimAttachment, TrimKind,
};

/// Which point of an outline path to move.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PointField {
    /// The path's start point.
    Start,
    /// The segment's end point.
    To,
    /// The first cubic control point.
    C1,
    /// The second cubic control point.
    C2,
}

/// Target geometry kind for a segment.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SegmentKind {
    /// Straight line.
    Line,
    /// Cubic Bezier curve.
    Cubic,
}

fn edit_error(message: impl Into<String>) -> MuslinError {
    MuslinError::InvalidPattern(message.into())
}

fn apply_edit(pattern: &mut Pattern, edit: impl FnOnce(&mut Pattern) -> Result<()>) -> Result<()> {
    let mut candidate = pattern.clone();
    edit(&mut candidate)?;
    candidate.validate()?;
    *pattern = candidate;
    Ok(())
}

fn piece_index(pattern: &Pattern, piece_id: &str) -> Result<usize> {
    pattern
        .pieces
        .iter()
        .position(|piece| piece.id == piece_id)
        .ok_or_else(|| edit_error(format!("piece '{piece_id}' not found")))
}

fn unique_segment_id(path: &BezierPath, base: &str) -> String {
    for suffix in 1..1000 {
        let candidate = format!("{base}_{suffix}");
        if path.segment_index(&candidate).is_none() {
            return candidate;
        }
    }
    format!("{base}_new")
}

/// Rename a piece.
pub fn rename_piece(pattern: &mut Pattern, piece_id: &str, name: &str) -> Result<()> {
    if name.trim().is_empty() {
        return Err(edit_error("piece name must not be empty"));
    }
    apply_edit(pattern, |candidate| {
        let index = piece_index(candidate, piece_id)?;
        candidate.pieces[index].name = name.to_owned();
        Ok(())
    })
}

/// Duplicate a piece under a new id and name in one validated edit.
///
/// The copy keeps the outline, internal lines, seam lines, darts, notches and seam-allowance
/// rules of the source piece. It does not copy trims, buttonholes, pins, tacks, pleats or
/// sewing relations; those stay with the source piece only. The new id must be non-empty and
/// unique, and the new name must be non-empty after trimming. Callers record one undo step for
/// the whole duplicate.
pub fn duplicate_piece(
    pattern: &mut Pattern,
    piece_id: &str,
    new_id: &str,
    new_name: &str,
) -> Result<()> {
    let new_id = new_id.trim();
    if new_id.is_empty() {
        return Err(edit_error("new piece id must not be empty"));
    }
    if new_name.trim().is_empty() {
        return Err(edit_error("new piece name must not be empty"));
    }
    apply_edit(pattern, |candidate| {
        let index = piece_index(candidate, piece_id)?;
        if candidate.pieces.iter().any(|piece| piece.id == new_id) {
            return Err(edit_error(format!("piece '{new_id}' already exists")));
        }
        let mut copy = candidate.pieces[index].clone();
        copy.id = new_id.to_owned();
        copy.name = new_name.to_owned();
        candidate.pieces.push(copy);
        Ok(())
    })
}

fn mirror_x(point: Vec2, cx: f64) -> Vec2 {
    Vec2::new(2.0 * cx - point.x, point.y)
}

fn mirrored_geometry(geometry: &SegmentGeometry, cx: f64) -> SegmentGeometry {
    match geometry {
        SegmentGeometry::Line { to } => SegmentGeometry::Line {
            to: mirror_x(*to, cx),
        },
        SegmentGeometry::Cubic { c1, c2, to } => SegmentGeometry::Cubic {
            c1: mirror_x(*c1, cx),
            c2: mirror_x(*c2, cx),
            to: mirror_x(*to, cx),
        },
    }
}

/// Reflect an open (or internal) path in place order across x = cx.
fn mirror_open_path(path: &BezierPath, cx: f64) -> BezierPath {
    BezierPath {
        start: mirror_x(path.start, cx),
        segments: path
            .segments
            .iter()
            .map(|segment| PathSegment {
                id: segment.id.clone(),
                geometry: mirrored_geometry(&segment.geometry, cx),
            })
            .collect(),
        closed: path.closed,
    }
}

/// Reflect a closed outline across x = cx and reverse its traversal order so the outline
/// stays counter-clockwise. Each segment keeps its id; a reversed segment swaps its two
/// cubic control points.
fn mirror_closed_outline(path: &BezierPath, cx: f64) -> BezierPath {
    let count = path.segments.len();
    if count == 0 {
        return mirror_open_path(path, cx);
    }
    let mut points: Vec<Vec2> = Vec::with_capacity(count);
    points.push(path.start);
    for segment in &path.segments[..count.saturating_sub(1)] {
        points.push(segment.geometry.to());
    }
    let start = mirror_x(path.start, cx);
    let mut segments = Vec::with_capacity(count);
    for k in (0..count).rev() {
        let segment = &path.segments[k];
        let to = mirror_x(points[k], cx);
        let geometry = match &segment.geometry {
            SegmentGeometry::Line { .. } => SegmentGeometry::Line { to },
            SegmentGeometry::Cubic { c1, c2, .. } => SegmentGeometry::Cubic {
                c1: mirror_x(*c2, cx),
                c2: mirror_x(*c1, cx),
                to,
            },
        };
        segments.push(PathSegment {
            id: segment.id.clone(),
            geometry,
        });
    }
    BezierPath {
        start,
        segments,
        closed: path.closed,
    }
}

/// Mirror one piece in place across the vertical line through its outline bounding-box centre.
///
/// This is one validated edit (one undo step). The outline is reflected across x = cx and its
/// traversal order is reversed, so it keeps the same bounding box, the same area and a
/// counter-clockwise winding. Segment ids are kept; each seam line's segment list is reversed
/// to stay contiguous in the new outline order, and each notch on the piece moves from `t` to
/// `1 - t` on its segment. Internal lines, dart apex and legs, pleat lines, pin points, tack
/// points and buttonhole centres follow the mirror; buttonhole angles become `180 - angle`.
/// Pleat fold sides flip sign for knife pleats. Trims keep their `start_mm` and `offset_mm`
/// relative to the mirrored edge (a seam-attached trim's start is measured from the reversed
/// seam's new start, so it lands on the mirrored point). Seam-allowance rules, layers, names,
/// sewing relations and ids do not change. The piece stays in place: it is reflected, not
/// translated.
pub fn mirror_piece(pattern: &mut Pattern, piece_id: &str) -> Result<()> {
    apply_edit(pattern, |candidate| {
        let index = piece_index(candidate, piece_id)?;
        let (cx, seam_lengths) = {
            let piece = &candidate.pieces[index];
            let mut min_x = f64::INFINITY;
            let mut max_x = f64::NEG_INFINITY;
            let mut include = |point: Vec2| {
                min_x = min_x.min(point.x);
                max_x = max_x.max(point.x);
            };
            include(piece.outline.start);
            for segment in &piece.outline.segments {
                match segment.geometry {
                    SegmentGeometry::Line { to } => include(to),
                    SegmentGeometry::Cubic { c1, c2, to } => {
                        include(c1);
                        include(c2);
                        include(to);
                    }
                }
            }
            if !min_x.is_finite() || !max_x.is_finite() {
                return Err(edit_error(format!(
                    "piece '{piece_id}' has no finite outline"
                )));
            }
            let cx = (min_x + max_x) * 0.5;
            let seam_lengths: Vec<(String, f64)> = piece
                .seam_lines
                .iter()
                .filter_map(|seam| {
                    crate::sewing::seam_length_mm(piece, &seam.id)
                        .map(|length| (seam.id.clone(), length))
                })
                .collect();
            (cx, seam_lengths)
        };

        let piece = &mut candidate.pieces[index];
        let outline = mirror_closed_outline(&piece.outline, cx);
        piece.outline = outline;
        for seam in &mut piece.seam_lines {
            seam.segment_ids.reverse();
        }
        for line in &mut piece.internal_lines {
            line.path = mirror_open_path(&line.path, cx);
            if let Some(dart) = &mut line.dart {
                dart.apex = mirror_x(dart.apex, cx);
                dart.leg_a = mirror_x(dart.leg_a, cx);
                dart.leg_b = mirror_x(dart.leg_b, cx);
            }
        }
        for trim in &mut candidate.trims {
            if trim.piece != piece_id {
                continue;
            }
            if let TrimAttachment::Seam { seam } = &trim.attachment {
                if let Some((_, total)) = seam_lengths.iter().find(|(id, _)| id == seam) {
                    trim.start_mm = (total - trim.start_mm).clamp(0.0, *total);
                }
            }
        }
        for pin in &mut candidate.pins {
            if pin.piece != piece_id {
                continue;
            }
            if let PinTarget::Point { at } = &mut pin.target {
                *at = mirror_x(*at, cx);
            }
        }
        for tack in &mut candidate.tacks {
            if tack.piece_a == piece_id {
                tack.at_a = mirror_x(tack.at_a, cx);
            }
            match &mut tack.target {
                TackTarget::Point { piece, at } if piece == piece_id => {
                    *at = mirror_x(*at, cx);
                }
                TackTarget::Line { piece, start, end } if piece == piece_id => {
                    *start = mirror_x(*start, cx);
                    *end = mirror_x(*end, cx);
                }
                _ => {}
            }
        }
        for pleat in &mut candidate.pleats {
            if pleat.piece != piece_id {
                continue;
            }
            pleat.start = mirror_x(pleat.start, cx);
            pleat.end = mirror_x(pleat.end, cx);
            pleat.fold_direction = -pleat.fold_direction;
        }
        for notch in &mut candidate.notches {
            if notch.piece == piece_id {
                notch.t = (1.0 - notch.t).clamp(0.0, 1.0);
            }
        }
        for hole in &mut candidate.buttonholes {
            if hole.piece != piece_id {
                continue;
            }
            hole.at = mirror_x(hole.at, cx);
            hole.angle_deg = 180.0 - hole.angle_deg;
        }
        Ok(())
    })
}

/// Replace the pattern with an all-sizes graded nest of itself in one validated edit.
///
/// `grade_set` calls [`crate::grading::grade_nest`] with `base`, `sizes` and `spacing_mm` and
/// stores the returned nest as the new pattern. Every piece, sewing relation, pin, tack,
/// pleat, trim, buttonhole, notch and seam-allowance rule is copied per size with `@{size}`
/// suffixes and laid side by side along X; the copy for `base` is the un-resized M copy of the
/// same pattern. Pass `GradeSize::ALL` to grade XS through XXL in one edit. Callers record one
/// undo step for the whole set. A negative or non-finite spacing, an empty size list or an
/// unknown size is rejected and leaves the pattern unchanged.
pub fn grade_set(
    pattern: &mut Pattern,
    base: GradeSize,
    sizes: &[GradeSize],
    spacing_mm: f64,
) -> Result<()> {
    apply_edit(pattern, |candidate| {
        let nest = grade_nest(candidate, base, sizes, spacing_mm)?;
        *candidate = nest;
        Ok(())
    })
}

/// Move one point of a piece outline.
pub fn set_outline_point(
    pattern: &mut Pattern,
    piece_id: &str,
    segment_id: Option<&str>,
    field: PointField,
    position: Vec2,
) -> Result<()> {
    if !position.is_finite() {
        return Err(edit_error("point coordinates must be finite"));
    }
    apply_edit(pattern, |candidate| {
        let index = piece_index(candidate, piece_id)?;
        let piece = &mut candidate.pieces[index];
        if field == PointField::Start {
            piece.outline.start = position;
            return Ok(());
        }
        let segment_id = segment_id
            .ok_or_else(|| edit_error("a segment id is required for non-start points"))?;
        let segment_index = piece.outline.segment_index(segment_id).ok_or_else(|| {
            edit_error(format!(
                "piece '{piece_id}' has no outline segment '{segment_id}'"
            ))
        })?;
        let is_last_segment = segment_index + 1 == piece.outline.segments.len();
        let segment = &mut piece.outline.segments[segment_index];
        match (field, &mut segment.geometry) {
            (PointField::To, SegmentGeometry::Line { to }) => *to = position,
            (PointField::To, SegmentGeometry::Cubic { to, .. }) => *to = position,
            (PointField::C1, SegmentGeometry::Cubic { c1, .. }) => *c1 = position,
            (PointField::C2, SegmentGeometry::Cubic { c2, .. }) => *c2 = position,
            (PointField::C1 | PointField::C2, _) => {
                return Err(edit_error(format!(
                    "segment '{segment_id}' is a line; convert it to cubic before moving control points"
                )))
            }
            (PointField::Start, _) => unreachable!("handled above"),
        }
        // A closed outline's last segment ends at the outline start point. Keep them in sync
        // when the closing vertex is moved.
        if field == PointField::To && piece.outline.closed && is_last_segment {
            piece.outline.start = position;
        }
        Ok(())
    })
}

/// Convert an outline segment between line and cubic geometry.
pub fn set_segment_kind(
    pattern: &mut Pattern,
    piece_id: &str,
    segment_id: &str,
    kind: SegmentKind,
) -> Result<()> {
    apply_edit(pattern, |candidate| {
        let index = piece_index(candidate, piece_id)?;
        let piece = &mut candidate.pieces[index];
        let segment_index = piece.outline.segment_index(segment_id).ok_or_else(|| {
            edit_error(format!(
                "piece '{piece_id}' has no outline segment '{segment_id}'"
            ))
        })?;
        let start = piece
            .outline
            .segment_start(segment_index)
            .ok_or_else(|| edit_error("segment has no start point"))?;
        let old_geometry = piece.outline.segments[segment_index].geometry.clone();
        let new_geometry = match (kind, old_geometry) {
            (SegmentKind::Line, SegmentGeometry::Line { to }) => SegmentGeometry::Line { to },
            (SegmentKind::Line, SegmentGeometry::Cubic { to, .. }) => SegmentGeometry::Line { to },
            (SegmentKind::Cubic, old @ SegmentGeometry::Cubic { .. }) => old,
            (SegmentKind::Cubic, SegmentGeometry::Line { to }) => SegmentGeometry::Cubic {
                c1: start.lerp(to, 1.0 / 3.0),
                c2: start.lerp(to, 2.0 / 3.0),
                to,
            },
        };
        piece.outline.segments[segment_index].geometry = new_geometry;
        Ok(())
    })
}

/// Insert a point on an outline segment and return the new second segment's id.
///
/// `t` must be strictly between 0 and 1 (0.5 splits at the midpoint). A line becomes two lines;
/// a cubic is split with de Casteljau, preserving the exact curve shape.
pub fn add_point(
    pattern: &mut Pattern,
    piece_id: &str,
    segment_id: &str,
    t: f64,
) -> Result<String> {
    if !t.is_finite() || !(0.0..=1.0).contains(&t) || t <= 1e-6 || t >= 1.0 - 1e-6 {
        return Err(edit_error("t must be finite and strictly between 0 and 1"));
    }
    let mut new_id = String::new();
    apply_edit(pattern, |candidate| {
        let index = piece_index(candidate, piece_id)?;
        let piece = &mut candidate.pieces[index];
        let segment_index = piece.outline.segment_index(segment_id).ok_or_else(|| {
            edit_error(format!(
                "piece '{piece_id}' has no outline segment '{segment_id}'"
            ))
        })?;
        let start = piece
            .outline
            .segment_start(segment_index)
            .ok_or_else(|| edit_error("segment has no start point"))?;
        let old_id = piece.outline.segments[segment_index].id.clone();
        new_id = unique_segment_id(&piece.outline, &old_id);
        let (first, second) = match &piece.outline.segments[segment_index].geometry {
            SegmentGeometry::Line { to } => {
                let mid = start.lerp(*to, t);
                (
                    SegmentGeometry::Line { to: mid },
                    SegmentGeometry::Line { to: *to },
                )
            }
            SegmentGeometry::Cubic { c1, c2, to } => {
                let p01 = start.lerp(*c1, t);
                let p12 = c1.lerp(*c2, t);
                let p23 = c2.lerp(*to, t);
                let p012 = p01.lerp(p12, t);
                let p123 = p12.lerp(p23, t);
                let mid = p012.lerp(p123, t);
                (
                    SegmentGeometry::Cubic {
                        c1: p01,
                        c2: p012,
                        to: mid,
                    },
                    SegmentGeometry::Cubic {
                        c1: p123,
                        c2: p23,
                        to: *to,
                    },
                )
            }
        };
        piece.outline.segments[segment_index].geometry = first;
        piece.outline.segments.insert(
            segment_index + 1,
            PathSegment {
                id: new_id.clone(),
                geometry: second,
            },
        );
        Ok(())
    })?;
    Ok(new_id)
}

/// Remove the vertex at the end of an outline segment.
///
/// The segment is removed and the previous segment is joined to the removed segment's end point.
/// Segments used by a seam line cannot be removed; delete or shorten the seam first. At least
/// three outline segments must remain.
pub fn remove_point(pattern: &mut Pattern, piece_id: &str, segment_id: &str) -> Result<()> {
    apply_edit(pattern, |candidate| {
        let index = piece_index(candidate, piece_id)?;
        let piece = &mut candidate.pieces[index];
        if piece.outline.segments.len() <= 3 {
            return Err(edit_error(
                "cannot remove a point: a closed outline needs at least 3 segments",
            ));
        }
        if piece
            .seam_lines
            .iter()
            .any(|seam| seam.segment_ids.iter().any(|id| id == segment_id))
        {
            return Err(edit_error(format!(
                "segment '{segment_id}' is used by a seam line; remove or change the seam first"
            )));
        }
        let segment_index = piece.outline.segment_index(segment_id).ok_or_else(|| {
            edit_error(format!(
                "piece '{piece_id}' has no outline segment '{segment_id}'"
            ))
        })?;
        let end = piece.outline.segments[segment_index].geometry.to();
        if segment_index == 0 {
            piece.outline.start = end;
            piece.outline.segments.remove(0);
        } else {
            let previous = segment_index - 1;
            match &mut piece.outline.segments[previous].geometry {
                SegmentGeometry::Line { to } => *to = end,
                SegmentGeometry::Cubic { to, .. } => *to = end,
            }
            piece.outline.segments.remove(segment_index);
        }
        Ok(())
    })
}

/// Add a seam line naming a chain of outline segments.
pub fn add_seam(
    pattern: &mut Pattern,
    piece_id: &str,
    seam_id: &str,
    name: &str,
    segment_ids: Vec<String>,
) -> Result<()> {
    if seam_id.trim().is_empty() {
        return Err(edit_error("seam id must not be empty"));
    }
    if segment_ids.is_empty() {
        return Err(edit_error("seam line needs at least one segment id"));
    }
    apply_edit(pattern, |candidate| {
        let index = piece_index(candidate, piece_id)?;
        let piece = &mut candidate.pieces[index];
        if piece.seam_lines.iter().any(|seam| seam.id == seam_id) {
            return Err(edit_error(format!(
                "piece '{piece_id}' already has a seam line '{seam_id}'"
            )));
        }
        piece.seam_lines.push(SeamLine {
            id: seam_id.to_owned(),
            name: if name.trim().is_empty() {
                seam_id.to_owned()
            } else {
                name.to_owned()
            },
            segment_ids,
        });
        Ok(())
    })
}

/// Remove a seam line. Fails when a sewing relation or pin group references it.
pub fn remove_seam(pattern: &mut Pattern, piece_id: &str, seam_id: &str) -> Result<()> {
    apply_edit(pattern, |candidate| {
        if candidate.sewing.iter().any(|relation| {
            (relation.a.piece == piece_id && relation.a.seam == seam_id)
                || (relation.b.piece == piece_id && relation.b.seam == seam_id)
        }) {
            return Err(edit_error(format!(
                "seam '{seam_id}' on '{piece_id}' is used by a sewing relation; remove the sewing relation first"
            )));
        }
        if candidate.pins.iter().any(|pin| {
            pin.piece == piece_id
                && matches!(&pin.target, crate::pattern::PinTarget::Seam { seam } if seam == seam_id)
        }) {
            return Err(edit_error(format!(
                "seam '{seam_id}' on '{piece_id}' is used by a pin group; remove the pin group first"
            )));
        }
        let index = piece_index(candidate, piece_id)?;
        let piece = &mut candidate.pieces[index];
        let position = piece
            .seam_lines
            .iter()
            .position(|seam| seam.id == seam_id)
            .ok_or_else(|| {
                edit_error(format!("piece '{piece_id}' has no seam line '{seam_id}'"))
            })?;
        piece.seam_lines.remove(position);
        Ok(())
    })
}

/// Add a straight internal line (guide, dart, or grain line) to a piece.
pub fn add_internal_line(
    pattern: &mut Pattern,
    piece_id: &str,
    line_id: &str,
    name: &str,
    kind: InternalLineKind,
    start: Vec2,
    end: Vec2,
) -> Result<()> {
    if line_id.trim().is_empty() {
        return Err(edit_error("internal line id must not be empty"));
    }
    if !start.is_finite() || !end.is_finite() {
        return Err(edit_error("internal line points must be finite"));
    }
    apply_edit(pattern, |candidate| {
        let index = piece_index(candidate, piece_id)?;
        let piece = &mut candidate.pieces[index];
        if piece.internal_lines.iter().any(|line| line.id == line_id) {
            return Err(edit_error(format!(
                "piece '{piece_id}' already has an internal line '{line_id}'"
            )));
        }
        piece.internal_lines.push(InternalLine {
            id: line_id.to_owned(),
            name: if name.trim().is_empty() {
                line_id.to_owned()
            } else {
                name.to_owned()
            },
            kind,
            path: BezierPath {
                start,
                segments: vec![PathSegment {
                    id: "line".to_owned(),
                    geometry: SegmentGeometry::Line { to: end },
                }],
                closed: false,
            },
            dart: None,
        });
        Ok(())
    })
}

fn dart_error(message: impl Into<String>) -> MuslinError {
    edit_error(message)
}

fn finite_point(label: &str, point: Vec2) -> Result<()> {
    if !point.is_finite() {
        return Err(dart_error(format!("{label} coordinates must be finite")));
    }
    Ok(())
}

fn sync_dart_line(line: &mut InternalLine) {
    let Some(dart) = line.dart else {
        return;
    };
    let mouth = dart.mouth_center();
    let segment_id = line
        .path
        .segments
        .first()
        .map(|segment| segment.id.clone())
        .unwrap_or_else(|| "line".to_owned());
    line.path = BezierPath {
        start: dart.apex,
        segments: vec![PathSegment {
            id: segment_id,
            geometry: SegmentGeometry::Line { to: mouth },
        }],
        closed: false,
    };
}

fn dart_mut<'a>(
    pattern: &'a mut Pattern,
    piece_id: &str,
    line_id: &str,
) -> Result<&'a mut InternalLine> {
    let index = piece_index(pattern, piece_id)?;
    let piece = &mut pattern.pieces[index];
    let line = piece
        .internal_lines
        .iter_mut()
        .find(|line| line.id == line_id)
        .ok_or_else(|| {
            edit_error(format!(
                "piece '{piece_id}' has no internal line '{line_id}'"
            ))
        })?;
    if line.kind != InternalLineKind::Dart {
        return Err(dart_error(format!(
            "internal line '{line_id}' on '{piece_id}' is not a dart"
        )));
    }
    Ok(line)
}

fn leg_lengths(dart: DartSpec) -> (Vec2, Vec2, f64) {
    let axis = dart.mouth_center() - dart.apex;
    let length = axis.length().max(1e-9);
    let dir = axis * (1.0 / length);
    let normal = Vec2::new(-dir.y, dir.x);
    (dir, normal, length)
}

/// Add a full two-leg dart with a cone apex, two leg ends, and intake width derived from the legs.
pub fn add_dart(
    pattern: &mut Pattern,
    piece_id: &str,
    line_id: &str,
    name: &str,
    apex: Vec2,
    leg_a: Vec2,
    leg_b: Vec2,
) -> Result<()> {
    if line_id.trim().is_empty() {
        return Err(edit_error("dart id must not be empty"));
    }
    finite_point("dart apex", apex)?;
    finite_point("dart leg A", leg_a)?;
    finite_point("dart leg B", leg_b)?;
    let spec = DartSpec { apex, leg_a, leg_b };
    spec.validate("new")?;
    apply_edit(pattern, |candidate| {
        let index = piece_index(candidate, piece_id)?;
        let piece = &mut candidate.pieces[index];
        if piece.internal_lines.iter().any(|line| line.id == line_id) {
            return Err(edit_error(format!(
                "piece '{piece_id}' already has an internal line '{line_id}'"
            )));
        }
        let mut line = InternalLine {
            id: line_id.to_owned(),
            name: if name.trim().is_empty() {
                line_id.to_owned()
            } else {
                name.to_owned()
            },
            kind: InternalLineKind::Dart,
            path: BezierPath {
                start: apex,
                segments: vec![PathSegment {
                    id: "line".to_owned(),
                    geometry: SegmentGeometry::Line {
                        to: spec.mouth_center(),
                    },
                }],
                closed: false,
            },
            dart: Some(spec),
        };
        sync_dart_line(&mut line);
        piece.internal_lines.push(line);
        Ok(())
    })
}

/// Update one or more points of a full dart. Omitted points keep their current value.
pub fn update_dart(
    pattern: &mut Pattern,
    piece_id: &str,
    line_id: &str,
    apex: Option<Vec2>,
    leg_a: Option<Vec2>,
    leg_b: Option<Vec2>,
) -> Result<()> {
    if let Some(point) = apex {
        finite_point("dart apex", point)?;
    }
    if let Some(point) = leg_a {
        finite_point("dart leg A", point)?;
    }
    if let Some(point) = leg_b {
        finite_point("dart leg B", point)?;
    }
    apply_edit(pattern, |candidate| {
        let line = dart_mut(candidate, piece_id, line_id)?;
        let Some(mut dart) = line.dart else {
            return Err(dart_error(format!(
                "dart '{line_id}' on '{piece_id}' has no full dart geometry; use add-dart"
            )));
        };
        if let Some(point) = apex {
            dart.apex = point;
        }
        if let Some(point) = leg_a {
            dart.leg_a = point;
        }
        if let Some(point) = leg_b {
            dart.leg_b = point;
        }
        line.dart = Some(dart);
        sync_dart_line(line);
        Ok(())
    })
}

/// Set the intake width of a full dart, keeping the apex and mouth length. The legs are placed
/// symmetrically on either side of the dart axis at the mouth centre.
pub fn set_dart_intake(
    pattern: &mut Pattern,
    piece_id: &str,
    line_id: &str,
    intake_mm: f64,
) -> Result<()> {
    if !intake_mm.is_finite() || intake_mm < 1.0 {
        return Err(edit_error("dart intake must be at least 1 mm"));
    }
    apply_edit(pattern, |candidate| {
        let line = dart_mut(candidate, piece_id, line_id)?;
        let Some(mut dart) = line.dart else {
            return Err(dart_error(format!(
                "dart '{line_id}' on '{piece_id}' has no full dart geometry; use add-dart"
            )));
        };
        let (_, normal, _) = leg_lengths(dart);
        let mouth = dart.mouth_center();
        dart.leg_a = mouth + normal * (intake_mm * 0.5);
        dart.leg_b = mouth - normal * (intake_mm * 0.5);
        line.dart = Some(dart);
        sync_dart_line(line);
        Ok(())
    })
}

/// Rotate a full dart around its apex by `degrees` (positive is counter-clockwise in pattern
/// space). The intake width and leg lengths are preserved.
pub fn rotate_dart(
    pattern: &mut Pattern,
    piece_id: &str,
    line_id: &str,
    degrees: f64,
) -> Result<()> {
    if !degrees.is_finite() {
        return Err(edit_error("dart rotation angle must be finite"));
    }
    let (sin, cos) = degrees.to_radians().sin_cos();
    let rotate = |point: Vec2, apex: Vec2| -> Vec2 {
        let rel = point - apex;
        apex + Vec2::new(rel.x * cos - rel.y * sin, rel.x * sin + rel.y * cos)
    };
    apply_edit(pattern, |candidate| {
        let line = dart_mut(candidate, piece_id, line_id)?;
        let Some(mut dart) = line.dart else {
            return Err(dart_error(format!(
                "dart '{line_id}' on '{piece_id}' has no full dart geometry; use add-dart"
            )));
        };
        dart.leg_a = rotate(dart.leg_a, dart.apex);
        dart.leg_b = rotate(dart.leg_b, dart.apex);
        line.dart = Some(dart);
        sync_dart_line(line);
        Ok(())
    })
}

/// Move a full dart to a new apex and mouth centre, preserving the intake width. The legs are
/// rebuilt perpendicular to the new dart axis at the new mouth centre.
pub fn transfer_dart(
    pattern: &mut Pattern,
    piece_id: &str,
    line_id: &str,
    apex: Vec2,
    mouth_center: Vec2,
) -> Result<()> {
    finite_point("dart apex", apex)?;
    finite_point("dart mouth", mouth_center)?;
    apply_edit(pattern, |candidate| {
        let line = dart_mut(candidate, piece_id, line_id)?;
        let Some(mut dart) = line.dart else {
            return Err(dart_error(format!(
                "dart '{line_id}' on '{piece_id}' has no full dart geometry; use add-dart"
            )));
        };
        let intake = dart.intake_mm();
        let axis = mouth_center - apex;
        if axis.length() < 1.0 {
            return Err(edit_error("dart mouth must be at least 1 mm from the apex"));
        }
        let dir = axis.normalize_or_zero();
        let normal = Vec2::new(-dir.y, dir.x);
        dart.apex = apex;
        dart.leg_a = mouth_center + normal * (intake * 0.5);
        dart.leg_b = mouth_center - normal * (intake * 0.5);
        line.dart = Some(dart);
        sync_dart_line(line);
        Ok(())
    })
}

/// Translate a full dart by `(dx, dy)` millimetres, keeping its shape, intake, and length.
pub fn move_dart(
    pattern: &mut Pattern,
    piece_id: &str,
    line_id: &str,
    dx: f64,
    dy: f64,
) -> Result<()> {
    if !dx.is_finite() || !dy.is_finite() {
        return Err(edit_error("dart offset must be finite"));
    }
    let delta = Vec2::new(dx, dy);
    apply_edit(pattern, |candidate| {
        let line = dart_mut(candidate, piece_id, line_id)?;
        let Some(mut dart) = line.dart else {
            return Err(dart_error(format!(
                "dart '{line_id}' on '{piece_id}' has no full dart geometry; use add-dart"
            )));
        };
        dart.apex = dart.apex + delta;
        dart.leg_a = dart.leg_a + delta;
        dart.leg_b = dart.leg_b + delta;
        dart.validate("moved")?;
        line.dart = Some(dart);
        sync_dart_line(line);
        Ok(())
    })
}

/// Resize a full dart: set a new intake width and/or a new length. The apex stays fixed; the
/// mouth centre moves along the current dart axis, and the legs are rebuilt symmetrically
/// around the new mouth centre.
pub fn resize_dart(
    pattern: &mut Pattern,
    piece_id: &str,
    line_id: &str,
    intake_mm: Option<f64>,
    length_mm: Option<f64>,
) -> Result<()> {
    if let Some(intake) = intake_mm {
        if !intake.is_finite() || intake < 1.0 {
            return Err(edit_error("dart intake must be at least 1 mm"));
        }
    }
    if let Some(length) = length_mm {
        if !length.is_finite() || length < 1.0 {
            return Err(edit_error("dart length must be at least 1 mm"));
        }
    }
    if intake_mm.is_none() && length_mm.is_none() {
        return Err(edit_error(
            "resize-dart needs a new intake and/or a new length",
        ));
    }
    apply_edit(pattern, |candidate| {
        let line = dart_mut(candidate, piece_id, line_id)?;
        let Some(mut dart) = line.dart else {
            return Err(dart_error(format!(
                "dart '{line_id}' on '{piece_id}' has no full dart geometry; use add-dart"
            )));
        };
        let axis = dart.mouth_center() - dart.apex;
        let current_length = axis.length();
        if current_length < 1.0 {
            return Err(dart_error(format!(
                "dart '{line_id}' on '{piece_id}' has no usable axis"
            )));
        }
        let dir = axis * (1.0 / current_length);
        let normal = Vec2::new(-dir.y, dir.x);
        let intake = intake_mm.unwrap_or_else(|| dart.intake_mm());
        let length = length_mm.unwrap_or(current_length);
        let mouth = dart.apex + dir * length;
        dart.leg_a = mouth + normal * (intake * 0.5);
        dart.leg_b = mouth - normal * (intake * 0.5);
        dart.validate("resized")?;
        line.dart = Some(dart);
        sync_dart_line(line);
        Ok(())
    })
}

/// Remove a full two-leg dart from a piece. Fails when the line is missing or is not a dart.
pub fn remove_dart(pattern: &mut Pattern, piece_id: &str, line_id: &str) -> Result<()> {
    apply_edit(pattern, |candidate| {
        let line = dart_mut(candidate, piece_id, line_id)?;
        if line.dart.is_none() {
            return Err(dart_error(format!(
                "dart '{line_id}' on '{piece_id}' has no full dart geometry; use remove-internal-line"
            )));
        }
        let index = piece_index(candidate, piece_id)?;
        let piece = &mut candidate.pieces[index];
        piece.internal_lines.retain(|line| line.id != line_id);
        Ok(())
    })
}

/// Remove an internal line from a piece.
pub fn remove_internal_line(pattern: &mut Pattern, piece_id: &str, line_id: &str) -> Result<()> {
    apply_edit(pattern, |candidate| {
        let index = piece_index(candidate, piece_id)?;
        let piece = &mut candidate.pieces[index];
        let position = piece
            .internal_lines
            .iter()
            .position(|line| line.id == line_id)
            .ok_or_else(|| {
                edit_error(format!(
                    "piece '{piece_id}' has no internal line '{line_id}'"
                ))
            })?;
        piece.internal_lines.remove(position);
        Ok(())
    })
}

/// Add a sewing relation and return it after validation.
pub fn add_sewing(
    pattern: &mut Pattern,
    relation: crate::pattern::SewingRelation,
) -> Result<crate::pattern::SewingRelation> {
    if relation.id.trim().is_empty() {
        return Err(edit_error("sewing relation id must not be empty"));
    }
    apply_edit(pattern, |candidate| {
        if candidate
            .sewing
            .iter()
            .any(|existing| existing.id == relation.id)
        {
            return Err(edit_error(format!(
                "a sewing relation with id '{}' already exists",
                relation.id
            )));
        }
        candidate.sewing.push(relation.clone());
        Ok(())
    })?;
    Ok(relation)
}

/// Sew any seam line to any other seam line, regardless of piece roles. Creates a new
/// [`SewingRelation`] with a unique id and returns it after validation.
pub fn sew_seams(
    pattern: &mut Pattern,
    piece_a: &str,
    seam_a: &str,
    piece_b: &str,
    seam_b: &str,
    name: Option<&str>,
    reverse_b: bool,
) -> Result<crate::pattern::SewingRelation> {
    let check = |piece_id: &str, seam_id: &str| -> Result<()> {
        let piece = pattern
            .pieces
            .iter()
            .find(|piece| piece.id == piece_id)
            .ok_or_else(|| edit_error(format!("piece '{piece_id}' not found")))?;
        if !piece.seam_lines.iter().any(|seam| seam.id == seam_id) {
            return Err(edit_error(format!(
                "piece '{piece_id}' has no seam line '{seam_id}'"
            )));
        }
        Ok(())
    };
    check(piece_a, seam_a)?;
    check(piece_b, seam_b)?;
    if piece_a == piece_b && seam_a == seam_b {
        return Err(edit_error("a seam cannot be sewn to itself"));
    }
    let mut suffix = 1usize;
    let id = loop {
        let candidate = format!("seam_{suffix}");
        if !pattern
            .sewing
            .iter()
            .any(|relation| relation.id == candidate)
        {
            break candidate;
        }
        suffix += 1;
    };
    let relation = crate::pattern::SewingRelation {
        id,
        name: name
            .filter(|name| !name.trim().is_empty())
            .map(str::to_owned)
            .unwrap_or_else(|| format!("{piece_a}.{seam_a} to {piece_b}.{seam_b}")),
        a: crate::pattern::SeamRef {
            piece: piece_a.to_owned(),
            seam: seam_a.to_owned(),
        },
        b: crate::pattern::SeamRef {
            piece: piece_b.to_owned(),
            seam: seam_b.to_owned(),
        },
        reverse_b,
        ease: None,
        stage: 0,
        start_step: None,
        release_step: None,
    };
    add_sewing(pattern, relation)
}

/// Unsew a seam relation created by [`sew_seams`] (or any sewing relation id).
pub fn unsew_seams(pattern: &mut Pattern, relation_id: &str) -> Result<()> {
    remove_sewing(pattern, relation_id)
}

/// Add a plain piece drawn from scratch as a closed polygon of straight outline segments.
///
/// `outline` holds at least three points in pattern millimetres, in outline order; the closing
/// segment back to the first point is added automatically. Segment ids are `edge_1`..`edge_n`.
/// The candidate pattern is validated before it replaces the original, so duplicate ids,
/// repeated points, zero area and self-intersections are rejected.
pub fn add_blank_piece(
    pattern: &mut Pattern,
    id: &str,
    name: &str,
    outline: &[Vec2],
    layer: i32,
) -> Result<()> {
    if id.trim().is_empty() {
        return Err(edit_error("piece id must not be empty"));
    }
    if outline.len() < 3 {
        return Err(edit_error("a blank piece needs at least 3 outline points"));
    }
    if outline.iter().any(|point| !point.is_finite()) {
        return Err(edit_error("blank piece points must be finite"));
    }
    apply_edit(pattern, |candidate| {
        if candidate.pieces.iter().any(|piece| piece.id == id) {
            return Err(edit_error(format!("piece '{id}' already exists")));
        }
        let mut segments = Vec::with_capacity(outline.len());
        for (index, _to) in outline.iter().enumerate() {
            let next = outline[(index + 1) % outline.len()];
            segments.push(PathSegment {
                id: format!("edge_{}", index + 1),
                geometry: SegmentGeometry::Line { to: next },
            });
        }
        let piece = PatternPiece {
            id: id.to_owned(),
            name: if name.trim().is_empty() {
                id.to_owned()
            } else {
                name.to_owned()
            },
            layer,
            outline: BezierPath {
                start: outline[0],
                segments,
                closed: true,
            },
            seam_lines: Vec::new(),
            internal_lines: Vec::new(),
        };
        candidate.pieces.push(piece);
        Ok(())
    })
}

/// Replace one piece with a new piece definition, keeping the same id, or append when new.
///
/// This is used by the editor for rectangle/polygon tools and rollback-safe whole-piece edits.
pub fn upsert_piece(pattern: &mut Pattern, piece: PatternPiece) -> Result<()> {
    apply_edit(pattern, |candidate| {
        if let Some(existing) = candidate.pieces.iter_mut().find(|p| p.id == piece.id) {
            *existing = piece.clone();
        } else {
            candidate.pieces.push(piece.clone());
        }
        Ok(())
    })
}

/// Set the sewing stage of a relation. Stage 0 is sewn first; higher stages are sewn later
/// during a staged simulation.
pub fn set_sewing_stage(pattern: &mut Pattern, sewing_id: &str, stage: u32) -> Result<()> {
    if stage > 999 {
        return Err(edit_error("sewing stage must be at most 999"));
    }
    apply_edit(pattern, |candidate| {
        let relation = candidate
            .sewing
            .iter_mut()
            .find(|relation| relation.id == sewing_id)
            .ok_or_else(|| edit_error(format!("sewing relation '{sewing_id}' not found")))?;
        relation.stage = stage;
        Ok(())
    })
}

/// Set explicit sewing timing for a relation. `start_step` overrides the stage schedule when
/// set; `release_step` removes the stitches after that step. Pass `None` to clear a bound.
/// Set or clear the release step of a pin group.
pub fn set_pin_release(
    pattern: &mut Pattern,
    pin_id: &str,
    release_step: Option<usize>,
) -> Result<()> {
    if release_step == Some(0) {
        return Err(edit_error("pin release_step must be at least 1"));
    }
    apply_edit(pattern, |candidate| {
        let pin = candidate
            .pins
            .iter_mut()
            .find(|pin| pin.id == pin_id)
            .ok_or_else(|| edit_error(format!("pin group '{pin_id}' not found")))?;
        pin.release_step = release_step;
        Ok(())
    })
}

/// Add a pin group to a piece. `PinGroup` targets a seam line on the piece or a point in the
/// piece's pattern millimetres; the pattern validation checks the piece, seam and point.
pub fn add_pin(pattern: &mut Pattern, pin: PinGroup) -> Result<PinGroup> {
    if pin.id.trim().is_empty() {
        return Err(edit_error("pin group id must not be empty"));
    }
    if pin.release_step == Some(0) {
        return Err(edit_error("pin release_step must be at least 1"));
    }
    apply_edit(pattern, |candidate| {
        if candidate.pins.iter().any(|existing| existing.id == pin.id) {
            return Err(edit_error(format!(
                "a pin group with id '{}' already exists",
                pin.id
            )));
        }
        candidate.pins.push(pin.clone());
        Ok(())
    })?;
    Ok(pin)
}

/// Replace an existing pin group (matched by id) with updated piece, target and release step.
pub fn set_pin(pattern: &mut Pattern, pin: PinGroup) -> Result<()> {
    if pin.id.trim().is_empty() {
        return Err(edit_error("pin group id must not be empty"));
    }
    if pin.release_step == Some(0) {
        return Err(edit_error("pin release_step must be at least 1"));
    }
    apply_edit(pattern, |candidate| {
        let position = candidate
            .pins
            .iter()
            .position(|existing| existing.id == pin.id)
            .ok_or_else(|| edit_error(format!("pin group '{}' not found", pin.id)))?;
        candidate.pins[position] = pin.clone();
        Ok(())
    })
}

/// Remove a pin group by identifier.
pub fn remove_pin(pattern: &mut Pattern, pin_id: &str) -> Result<()> {
    apply_edit(pattern, |candidate| {
        let position = candidate
            .pins
            .iter()
            .position(|pin| pin.id == pin_id)
            .ok_or_else(|| edit_error(format!("pin group '{pin_id}' not found")))?;
        candidate.pins.remove(position);
        Ok(())
    })
}

/// Set or clear the release step of a tack.
pub fn set_tack_release(
    pattern: &mut Pattern,
    tack_id: &str,
    release_step: Option<usize>,
) -> Result<()> {
    if release_step == Some(0) {
        return Err(edit_error("tack release_step must be at least 1"));
    }
    apply_edit(pattern, |candidate| {
        let tack = candidate
            .tacks
            .iter_mut()
            .find(|tack| tack.id == tack_id)
            .ok_or_else(|| edit_error(format!("tack '{tack_id}' not found")))?;
        tack.release_step = release_step;
        Ok(())
    })
}

pub fn set_sewing_timing(
    pattern: &mut Pattern,
    sewing_id: &str,
    start_step: Option<usize>,
    release_step: Option<usize>,
) -> Result<()> {
    if start_step == Some(0) {
        return Err(edit_error("sewing start_step must be at least 1"));
    }
    if release_step == Some(0) {
        return Err(edit_error("sewing release_step must be at least 1"));
    }
    if let (Some(start), Some(release)) = (start_step, release_step) {
        if release <= start {
            return Err(edit_error(
                "sewing release_step must be greater than start_step",
            ));
        }
    }
    apply_edit(pattern, |candidate| {
        let relation = candidate
            .sewing
            .iter_mut()
            .find(|relation| relation.id == sewing_id)
            .ok_or_else(|| edit_error(format!("sewing relation '{sewing_id}' not found")))?;
        relation.start_step = start_step;
        relation.release_step = release_step;
        Ok(())
    })
}

/// Remove a sewing relation by identifier. Fails when the id is unknown.
pub fn remove_sewing(pattern: &mut Pattern, sewing_id: &str) -> Result<()> {
    apply_edit(pattern, |candidate| {
        let before = candidate.sewing.len();
        candidate.sewing.retain(|relation| relation.id != sewing_id);
        if candidate.sewing.len() == before {
            return Err(edit_error(format!(
                "sewing relation '{sewing_id}' not found"
            )));
        }
        Ok(())
    })
}

/// Remove a piece and every sewing relation, pin, tack, and pleat that references it.
///
/// Fails when the piece is unknown or when it is the last piece in the pattern.
pub fn remove_piece(pattern: &mut Pattern, piece_id: &str) -> Result<()> {
    apply_edit(pattern, |candidate| {
        let index = piece_index(candidate, piece_id)?;
        if candidate.pieces.len() <= 1 {
            return Err(edit_error(
                "cannot remove the last piece: a pattern needs at least one piece",
            ));
        }
        candidate.pieces.remove(index);
        candidate
            .sewing
            .retain(|relation| relation.a.piece != piece_id && relation.b.piece != piece_id);
        candidate.pins.retain(|pin| pin.piece != piece_id);
        candidate.pleats.retain(|pleat| pleat.piece != piece_id);
        candidate.tacks.retain(|tack| {
            if tack.piece_a == piece_id {
                return false;
            }
            match &tack.target {
                TackTarget::Point { piece, .. }
                | TackTarget::Line { piece, .. }
                | TackTarget::Edge { piece, .. } => piece != piece_id,
            }
        });
        Ok(())
    })
}

/// Set the collision layer order of a piece. Higher numbers sit outside lower numbers.
pub fn set_piece_layer(pattern: &mut Pattern, piece_id: &str, layer: i32) -> Result<()> {
    if !(-1000..=1000).contains(&layer) {
        return Err(edit_error("layer must be between -1000 and 1000"));
    }
    apply_edit(pattern, |candidate| {
        let index = piece_index(candidate, piece_id)?;
        candidate.pieces[index].layer = layer;
        Ok(())
    })
}

/// Add a tack that pins a point on one piece to a point or line on another.
pub fn add_tack(pattern: &mut Pattern, tack: Tack) -> Result<Tack> {
    if tack.id.trim().is_empty() {
        return Err(edit_error("tack id must not be empty"));
    }
    apply_edit(pattern, |candidate| {
        if candidate
            .tacks
            .iter()
            .any(|existing| existing.id == tack.id)
        {
            return Err(edit_error(format!(
                "a tack with id '{}' already exists",
                tack.id
            )));
        }
        candidate.tacks.push(tack.clone());
        Ok(())
    })?;
    Ok(tack)
}

/// Remove a tack by identifier.
pub fn remove_tack(pattern: &mut Pattern, tack_id: &str) -> Result<()> {
    apply_edit(pattern, |candidate| {
        let position = candidate
            .tacks
            .iter()
            .position(|tack| tack.id == tack_id)
            .ok_or_else(|| edit_error(format!("tack '{tack_id}' not found")))?;
        candidate.tacks.remove(position);
        Ok(())
    })
}

/// Replace an existing tack (matched by id) with updated geometry.
pub fn set_tack(pattern: &mut Pattern, tack: Tack) -> Result<()> {
    apply_edit(pattern, |candidate| {
        let position = candidate
            .tacks
            .iter()
            .position(|existing| existing.id == tack.id)
            .ok_or_else(|| edit_error(format!("tack '{}' not found", tack.id)))?;
        candidate.tacks[position] = tack.clone();
        Ok(())
    })
}

fn segment_start_point(piece: &PatternPiece, segment_id: &str) -> Option<Vec2> {
    let index = piece.outline.segment_index(segment_id)?;
    if index == 0 {
        Some(piece.outline.start)
    } else {
        Some(piece.outline.segments[index - 1].geometry.to())
    }
}

/// Pattern-millimetre endpoints of a tack target line: a point target returns the point twice, a
/// line target returns its stored endpoints, and an edge target returns the start and end of the
/// target outline segment or seam line chain on its piece. Returns `None` when an edge target does
/// not resolve to a segment or seam.
pub fn tack_target_polyline(pattern: &Pattern, target: &TackTarget) -> Option<(Vec2, Vec2)> {
    match target {
        TackTarget::Point { at, .. } => Some((*at, *at)),
        TackTarget::Line { start, end, .. } => Some((*start, *end)),
        TackTarget::Edge {
            piece,
            segment,
            seam,
        } => {
            let target_piece = pattern.piece(piece)?;
            if let Some(segment_id) = segment {
                let start = segment_start_point(target_piece, segment_id)?;
                let index = target_piece.outline.segment_index(segment_id)?;
                let end = target_piece.outline.segments[index].geometry.to();
                Some((start, end))
            } else if let Some(seam_id) = seam {
                let line = target_piece.seam(seam_id)?;
                let first = line.segment_ids.first()?;
                let last = line.segment_ids.last()?;
                let start = segment_start_point(target_piece, first)?;
                let last_index = target_piece.outline.segment_index(last)?;
                let end = target_piece.outline.segments[last_index].geometry.to();
                Some((start, end))
            } else {
                None
            }
        }
    }
}

/// Point a tack at a whole outline edge or seam line of `piece`, as one validated edit. Pass
/// exactly one of `segment` (an outline segment id) or `seam` (a seam line id); the other must
/// be `None`. The point on piece A (`at_a`) and the release step are kept.
pub fn set_tack_edge_target(
    pattern: &mut Pattern,
    tack_id: &str,
    piece: &str,
    segment: Option<&str>,
    seam: Option<&str>,
) -> Result<()> {
    if segment.is_some() == seam.is_some() {
        return Err(edit_error(
            "an edge-target tack needs exactly one of an outline segment or a seam line",
        ));
    }
    apply_edit(pattern, |candidate| {
        let tack = candidate
            .tacks
            .iter_mut()
            .find(|tack| tack.id == tack_id)
            .ok_or_else(|| edit_error(format!("tack '{tack_id}' not found")))?;
        tack.target = TackTarget::Edge {
            piece: piece.to_owned(),
            segment: segment.map(str::to_owned),
            seam: seam.map(str::to_owned),
        };
        Ok(())
    })
}

/// Replace an existing pleat (matched by id) with updated geometry.
pub fn set_pleat(pattern: &mut Pattern, pleat: Pleat) -> Result<()> {
    apply_edit(pattern, |candidate| {
        let position = candidate
            .pleats
            .iter()
            .position(|existing| existing.id == pleat.id)
            .ok_or_else(|| edit_error(format!("pleat '{}' not found", pleat.id)))?;
        candidate.pleats[position] = pleat.clone();
        Ok(())
    })
}

/// Add a pleat fold line to a piece.
pub fn add_pleat(pattern: &mut Pattern, pleat: Pleat) -> Result<Pleat> {
    if pleat.id.trim().is_empty() {
        return Err(edit_error("pleat id must not be empty"));
    }
    apply_edit(pattern, |candidate| {
        if candidate
            .pleats
            .iter()
            .any(|existing| existing.id == pleat.id)
        {
            return Err(edit_error(format!(
                "a pleat with id '{}' already exists",
                pleat.id
            )));
        }
        candidate.pleats.push(pleat.clone());
        Ok(())
    })?;
    Ok(pleat)
}

/// Validate trim placement, size and reference data before it is stored in the pattern.
fn validate_trim(pattern: &Pattern, trim: &Trim) -> Result<()> {
    if !trim.spacing_mm.is_finite() || trim.spacing_mm <= 0.0 {
        return Err(edit_error(format!(
            "trim '{}': spacing must be a finite number of millimetres above 0",
            trim.id
        )));
    }
    if !trim.size_mm.is_finite() || trim.size_mm <= 0.0 {
        return Err(edit_error(format!(
            "trim '{}': size must be a finite number of millimetres above 0",
            trim.id
        )));
    }
    if !trim.offset_mm.is_finite() || !trim.start_mm.is_finite() {
        return Err(edit_error(format!(
            "trim '{}': offset and start must be finite millimetres",
            trim.id
        )));
    }
    if !trim.open_fraction.is_finite() || !(0.0..=1.0).contains(&trim.open_fraction) {
        return Err(edit_error(format!(
            "trim '{}': open fraction must be in [0, 1]",
            trim.id
        )));
    }
    if let Some(hole) = &trim.buttonhole {
        if !pattern.buttonholes.iter().any(|h| h.id == *hole) {
            return Err(edit_error(format!(
                "trim '{}': buttonhole '{hole}' not found",
                trim.id
            )));
        }
    }
    let piece = pattern.piece(&trim.piece).ok_or_else(|| {
        edit_error(format!(
            "trim '{}' references unknown piece '{}'",
            trim.id, trim.piece
        ))
    })?;
    crate::trims::trim_edge_polyline(piece, trim)?;
    Ok(())
}

/// Validate a buttonhole's piece, centre, angle and length before it is stored in the pattern.
fn validate_buttonhole(pattern: &Pattern, hole: &Buttonhole) -> Result<()> {
    if hole.id.trim().is_empty() {
        return Err(edit_error("buttonhole id must not be empty"));
    }
    pattern.piece(&hole.piece).ok_or_else(|| {
        edit_error(format!(
            "buttonhole '{}' references unknown piece '{}'",
            hole.id, hole.piece
        ))
    })?;
    if !hole.at.x.is_finite() || !hole.at.y.is_finite() || !hole.angle_deg.is_finite() {
        return Err(edit_error(format!(
            "buttonhole '{}': position and angle must be finite",
            hole.id
        )));
    }
    if !hole.length_mm.is_finite() || hole.length_mm <= 0.0 || hole.length_mm > 500.0 {
        return Err(edit_error(format!(
            "buttonhole '{}': length must be a finite number in (0, 500] millimetres",
            hole.id
        )));
    }
    Ok(())
}

/// Add a trim (button, zipper, or piping) attached to a seam or internal line.
pub fn add_trim(pattern: &mut Pattern, trim: Trim) -> Result<Trim> {
    if trim.id.trim().is_empty() {
        return Err(edit_error("trim id must not be empty"));
    }
    apply_edit(pattern, |candidate| {
        if candidate
            .trims
            .iter()
            .any(|existing| existing.id == trim.id)
        {
            return Err(edit_error(format!(
                "a trim with id '{}' already exists",
                trim.id
            )));
        }
        validate_trim(candidate, &trim)?;
        candidate.trims.push(trim.clone());
        Ok(())
    })?;
    Ok(trim)
}

/// Replace an existing trim (matched by id) with its new placement parameters.
pub fn set_trim(pattern: &mut Pattern, trim: Trim) -> Result<()> {
    apply_edit(pattern, |candidate| {
        let position = candidate
            .trims
            .iter()
            .position(|existing| existing.id == trim.id)
            .ok_or_else(|| edit_error(format!("trim '{}' not found", trim.id)))?;
        validate_trim(candidate, &trim)?;
        candidate.trims[position] = trim.clone();
        Ok(())
    })
}

/// Remove a trim by identifier.
pub fn remove_trim(pattern: &mut Pattern, trim_id: &str) -> Result<()> {
    apply_edit(pattern, |candidate| {
        let position = candidate
            .trims
            .iter()
            .position(|trim| trim.id == trim_id)
            .ok_or_else(|| edit_error(format!("trim '{trim_id}' not found")))?;
        candidate.trims.remove(position);
        Ok(())
    })
}

/// Add a buttonhole to a pattern piece.
pub fn add_buttonhole(pattern: &mut Pattern, buttonhole: Buttonhole) -> Result<Buttonhole> {
    if buttonhole.id.trim().is_empty() {
        return Err(edit_error("buttonhole id must not be empty"));
    }
    apply_edit(pattern, |candidate| {
        if candidate
            .buttonholes
            .iter()
            .any(|existing| existing.id == buttonhole.id)
        {
            return Err(edit_error(format!(
                "a buttonhole with id '{}' already exists",
                buttonhole.id
            )));
        }
        validate_buttonhole(candidate, &buttonhole)?;
        candidate.buttonholes.push(buttonhole.clone());
        Ok(())
    })?;
    Ok(buttonhole)
}

/// Replace an existing buttonhole (matched by id) with updated piece, centre, angle or length.
pub fn set_buttonhole(pattern: &mut Pattern, buttonhole: Buttonhole) -> Result<()> {
    if buttonhole.id.trim().is_empty() {
        return Err(edit_error("buttonhole id must not be empty"));
    }
    apply_edit(pattern, |candidate| {
        let position = candidate
            .buttonholes
            .iter()
            .position(|existing| existing.id == buttonhole.id)
            .ok_or_else(|| edit_error(format!("buttonhole '{}' not found", buttonhole.id)))?;
        validate_buttonhole(candidate, &buttonhole)?;
        candidate.buttonholes[position] = buttonhole.clone();
        Ok(())
    })
}

/// Remove a buttonhole by identifier.
pub fn remove_buttonhole(pattern: &mut Pattern, buttonhole_id: &str) -> Result<()> {
    apply_edit(pattern, |candidate| {
        let position = candidate
            .buttonholes
            .iter()
            .position(|hole| hole.id == buttonhole_id)
            .ok_or_else(|| edit_error(format!("buttonhole '{buttonhole_id}' not found")))?;
        let hole = candidate.buttonholes.remove(position);
        for trim in &mut candidate.trims {
            if trim.buttonhole.as_deref() == Some(hole.id.as_str()) {
                trim.buttonhole = None;
                trim.fastened = false;
            }
        }
        Ok(())
    })
}

/// Fasten a button trim through a buttonhole, or unfasten it.
///
/// `buttonhole` must name the buttonhole to fasten through when `fastened` is true. When
/// `fastened` is false the existing buttonhole link is kept but the button no longer holds the
/// cloth. Returns the updated trim.
pub fn fasten_button(
    pattern: &mut Pattern,
    trim_id: &str,
    buttonhole: Option<&str>,
    fastened: bool,
) -> Result<Trim> {
    let mut updated: Option<Trim> = None;
    apply_edit(pattern, |candidate| {
        let position = candidate
            .trims
            .iter()
            .position(|trim| trim.id == trim_id)
            .ok_or_else(|| edit_error(format!("trim '{trim_id}' not found")))?;
        if candidate.trims[position].kind != TrimKind::Button {
            return Err(edit_error(format!(
                "trim '{trim_id}' is not a button and cannot fasten through a buttonhole"
            )));
        }
        if let Some(hole) = buttonhole {
            if !candidate.buttonholes.iter().any(|h| h.id == hole) {
                return Err(edit_error(format!("buttonhole '{hole}' not found")));
            }
            candidate.trims[position].buttonhole = Some(hole.to_owned());
        }
        if fastened && candidate.trims[position].buttonhole.is_none() {
            return Err(edit_error(format!(
                "button '{trim_id}' needs a buttonhole before it can be fastened"
            )));
        }
        candidate.trims[position].fastened = fastened;
        updated = Some(candidate.trims[position].clone());
        Ok(())
    })?;
    Ok(updated.expect("successful fasten_button sets updated trim"))
}

/// Set how far a zipper is open, from 0 (closed) to 1 (fully open).
pub fn set_zipper_open(pattern: &mut Pattern, trim_id: &str, open_fraction: f64) -> Result<Trim> {
    if !open_fraction.is_finite() || !(0.0..=1.0).contains(&open_fraction) {
        return Err(edit_error(
            "zipper open_fraction must be finite and in [0, 1]",
        ));
    }
    let mut updated: Option<Trim> = None;
    apply_edit(pattern, |candidate| {
        let position = candidate
            .trims
            .iter()
            .position(|trim| trim.id == trim_id)
            .ok_or_else(|| edit_error(format!("trim '{trim_id}' not found")))?;
        if candidate.trims[position].kind != TrimKind::Zipper {
            return Err(edit_error(format!(
                "trim '{trim_id}' is not a zipper and cannot open or close"
            )));
        }
        candidate.trims[position].open_fraction = open_fraction;
        updated = Some(candidate.trims[position].clone());
        Ok(())
    })?;
    Ok(updated.expect("successful set_zipper_open sets updated trim"))
}

fn pleat_mut<'a>(pattern: &'a mut Pattern, pleat_id: &str) -> Result<&'a mut Pleat> {
    pattern
        .pleats
        .iter_mut()
        .find(|pleat| pleat.id == pleat_id)
        .ok_or_else(|| edit_error(format!("pleat '{pleat_id}' not found")))
}

/// Translate a pleat fold line by `(dx, dy)` millimetres, keeping width, depth, count, spacing,
/// and fold direction.
pub fn move_pleat(pattern: &mut Pattern, pleat_id: &str, dx: f64, dy: f64) -> Result<()> {
    if !dx.is_finite() || !dy.is_finite() {
        return Err(edit_error("pleat offset must be finite"));
    }
    let delta = Vec2::new(dx, dy);
    apply_edit(pattern, |candidate| {
        let pleat = pleat_mut(candidate, pleat_id)?;
        pleat.start = pleat.start + delta;
        pleat.end = pleat.end + delta;
        Ok(())
    })
}

/// Resize a pleat: set a new band width and/or fold depth in millimetres.
pub fn resize_pleat(
    pattern: &mut Pattern,
    pleat_id: &str,
    width_mm: Option<f64>,
    depth_mm: Option<f64>,
) -> Result<()> {
    if let Some(width) = width_mm {
        if !width.is_finite() || width <= 0.0 || width > 500.0 {
            return Err(edit_error("pleat width must be finite and in (0, 500] mm"));
        }
    }
    if let Some(depth) = depth_mm {
        if !depth.is_finite() || depth <= 0.0 || depth > 200.0 {
            return Err(edit_error("pleat depth must be finite and in (0, 200] mm"));
        }
    }
    if width_mm.is_none() && depth_mm.is_none() {
        return Err(edit_error(
            "resize-pleat needs a new width and/or a new depth",
        ));
    }
    apply_edit(pattern, |candidate| {
        let pleat = pleat_mut(candidate, pleat_id)?;
        if let Some(width) = width_mm {
            pleat.width_mm = width;
        }
        if let Some(depth) = depth_mm {
            pleat.depth_mm = depth;
        }
        Ok(())
    })
}

/// Set the pitch between repeated pleats in millimetres. Pass `0` to reset the pitch to the
/// pleat band width.
pub fn set_pleat_spacing(pattern: &mut Pattern, pleat_id: &str, spacing_mm: f64) -> Result<()> {
    if !spacing_mm.is_finite() || !(0.0..=500.0).contains(&spacing_mm) {
        return Err(edit_error(
            "pleat spacing must be finite and in [0, 500] mm",
        ));
    }
    apply_edit(pattern, |candidate| {
        let pleat = pleat_mut(candidate, pleat_id)?;
        pleat.spacing_mm = spacing_mm;
        Ok(())
    })
}

/// Set a pleat's kind and fold side. `fold_direction` is `+1` or `-1` for the knife fold side and
/// `0` for the default side; box pleats fold on both sides and ignore the sign.
pub fn set_pleat_fold(
    pattern: &mut Pattern,
    pleat_id: &str,
    kind: crate::pattern::PleatKind,
    fold_direction: i32,
) -> Result<()> {
    if !(-1..=1).contains(&fold_direction) {
        return Err(edit_error("pleat fold direction must be -1, 0, or 1"));
    }
    apply_edit(pattern, |candidate| {
        let pleat = pleat_mut(candidate, pleat_id)?;
        pleat.kind = kind;
        pleat.fold_direction = if kind == crate::pattern::PleatKind::Box && fold_direction < 0 {
            0
        } else {
            fold_direction
        };
        Ok(())
    })
}

/// Remove a pleat by identifier.
pub fn remove_pleat(pattern: &mut Pattern, pleat_id: &str) -> Result<()> {
    apply_edit(pattern, |candidate| {
        let position = candidate
            .pleats
            .iter()
            .position(|pleat| pleat.id == pleat_id)
            .ok_or_else(|| edit_error(format!("pleat '{pleat_id}' not found")))?;
        candidate.pleats.remove(position);
        Ok(())
    })
}

/// One selectable item for a group transform or a group delete in the 2D pattern editor.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SelectionItem {
    /// One outline point: the outline start, a segment end, or a cubic control point.
    Point {
        /// Piece that owns the outline.
        piece: String,
        /// Segment that owns the point; ignored for the outline start.
        segment: Option<String>,
        /// Which point of the outline to transform.
        field: PointField,
    },
    /// A whole piece: outline, internal lines, darts and its buttonholes.
    Piece {
        /// Piece identifier.
        piece: String,
    },
    /// One full dart.
    Dart {
        /// Piece that owns the dart.
        piece: String,
        /// Internal line identifier of the dart.
        line: String,
    },
    /// One trim. When its piece is also selected, the trim follows the piece.
    Trim {
        /// Trim identifier.
        trim: String,
    },
    /// One buttonhole.
    Buttonhole {
        /// Buttonhole identifier.
        buttonhole: String,
    },
    /// One pin group.
    Pin {
        /// Pin group identifier.
        pin: String,
    },
    /// One tack.
    Tack {
        /// Tack identifier.
        tack: String,
    },
    /// One pleat fold line.
    Pleat {
        /// Pleat identifier.
        pleat: String,
    },
    /// The seam allowance rules of one piece (the piece default and every per-edge override).
    SeamAllowance {
        /// Piece identifier.
        piece: String,
    },
}

fn mesh_center(mesh: &crate::trims::TrimMesh) -> Option<Vec2> {
    if mesh.vertices.is_empty() {
        return None;
    }
    let mut sx = 0.0;
    let mut sy = 0.0;
    for vertex in &mesh.vertices {
        sx += vertex.pos.x;
        sy += vertex.pos.y;
    }
    let n = mesh.vertices.len() as f64;
    Some(Vec2::new(sx / n, sy / n))
}

/// Primary handle position of a selection item in pattern millimetres, when it has one. A trim
/// returns the centre of its 2D mesh and a buttonhole returns its centre. A seam-target pin group
/// and a seam allowance rule have no single free point and return `None`.
pub fn selection_item_anchor(pattern: &Pattern, item: &SelectionItem) -> Option<Vec2> {
    match item {
        SelectionItem::Point {
            piece,
            segment,
            field,
        } => {
            let piece = pattern.piece(piece)?;
            match field {
                PointField::Start => Some(piece.outline.start),
                PointField::To | PointField::C1 | PointField::C2 => {
                    let seg = segment
                        .as_deref()
                        .and_then(|id| piece.outline.segment_index(id))
                        .and_then(|i| piece.outline.segments.get(i))?;
                    match field {
                        PointField::To => Some(seg.geometry.to()),
                        PointField::C1 => match &seg.geometry {
                            SegmentGeometry::Cubic { c1, .. } => Some(*c1),
                            SegmentGeometry::Line { .. } => None,
                        },
                        PointField::C2 => match &seg.geometry {
                            SegmentGeometry::Cubic { c2, .. } => Some(*c2),
                            SegmentGeometry::Line { .. } => None,
                        },
                        PointField::Start => Some(piece.outline.start),
                    }
                }
            }
        }
        SelectionItem::Piece { piece } => pattern.piece(piece).map(|p| p.outline.start),
        SelectionItem::Dart { piece, line } => pattern
            .piece(piece)?
            .internal_lines
            .iter()
            .find(|internal| internal.id == *line)
            .and_then(|internal| internal.dart)
            .map(|dart| dart.apex),
        SelectionItem::Trim { trim } => {
            let trim = pattern.trims.iter().find(|t| t.id == *trim)?;
            let piece = pattern.piece(&trim.piece)?;
            mesh_center(&crate::trims::build_trim_mesh(piece, trim).ok()?)
        }
        SelectionItem::Buttonhole { buttonhole } => {
            let hole = pattern.buttonholes.iter().find(|h| h.id == *buttonhole)?;
            let piece = pattern.piece(&hole.piece)?;
            mesh_center(&crate::trims::build_buttonhole_mesh(piece, hole).ok()?)
        }
        SelectionItem::Pin { pin } => {
            let pin = pattern.pins.iter().find(|p| p.id == *pin)?;
            match &pin.target {
                PinTarget::Point { at } => Some(*at),
                PinTarget::Seam { .. } => None,
            }
        }
        SelectionItem::Tack { tack } => {
            pattern.tacks.iter().find(|t| t.id == *tack).map(|t| t.at_a)
        }
        SelectionItem::Pleat { pleat } => pattern
            .pleats
            .iter()
            .find(|p| p.id == *pleat)
            .map(|p| (p.start + p.end) * 0.5),
        SelectionItem::SeamAllowance { .. } => None,
    }
}

/// Rotation and translation for a group transform, around `pivot` in pattern millimetres.
/// Positive rotation is counter-clockwise in pattern space, the same sign as `rotate_dart`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SelectionTransform {
    /// Centre of rotation in pattern millimetres.
    pub pivot: Vec2,
    /// Translation added after the rotation, in pattern millimetres.
    pub translation: Vec2,
    /// Rotation in degrees, counter-clockwise.
    pub rotation_deg: f64,
}

impl SelectionTransform {
    /// A transform that changes nothing.
    pub fn identity() -> Self {
        Self {
            pivot: Vec2::new(0.0, 0.0),
            translation: Vec2::new(0.0, 0.0),
            rotation_deg: 0.0,
        }
    }

    /// True when the rotation and translation are both zero.
    pub fn is_identity(&self) -> bool {
        self.rotation_deg.abs() < 1e-12
            && self.translation.x.abs() < 1e-12
            && self.translation.y.abs() < 1e-12
    }

    /// Map one point through the rotation about `pivot`, then the translation.
    pub fn apply(&self, point: Vec2) -> Vec2 {
        let (sin, cos) = self.rotation_deg.to_radians().sin_cos();
        let rel = point - self.pivot;
        self.pivot
            + Vec2::new(rel.x * cos - rel.y * sin, rel.x * sin + rel.y * cos)
            + self.translation
    }
}

fn map_path(path: &mut BezierPath, map: &impl Fn(Vec2) -> Vec2) {
    path.start = map(path.start);
    for segment in &mut path.segments {
        match &mut segment.geometry {
            SegmentGeometry::Line { to } => *to = map(*to),
            SegmentGeometry::Cubic { c1, c2, to } => {
                *c1 = map(*c1);
                *c2 = map(*c2);
                *to = map(*to);
            }
        }
    }
}

fn map_dart(dart: &mut DartSpec, map: &impl Fn(Vec2) -> Vec2) {
    dart.apex = map(dart.apex);
    dart.leg_a = map(dart.leg_a);
    dart.leg_b = map(dart.leg_b);
}

/// Nearest point on a 2D polyline: arc length from the start and signed left offset.
fn project_on_polyline(points: &[Vec2], point: Vec2) -> (f64, f64) {
    let mut best: Option<(f64, f64, f64)> = None;
    let mut acc = 0.0;
    for pair in points.windows(2) {
        let (a, b) = (pair[0], pair[1]);
        let segment = b - a;
        let len = segment.length();
        if len <= 1e-9 {
            continue;
        }
        let tangent = segment * (1.0 / len);
        let along = ((point.x - a.x) * tangent.x + (point.y - a.y) * tangent.y).clamp(0.0, len);
        let nearest = a + tangent * along;
        let left = Vec2::new(-tangent.y, tangent.x);
        let rel = point - nearest;
        let side = rel.x * left.x + rel.y * left.y;
        let distance = rel.length();
        if best.is_none_or(|current| distance < current.2) {
            best = Some((acc + along, side, distance));
        }
        acc += len;
    }
    best.map(|(s, side, _)| (s, side)).unwrap_or((0.0, 0.0))
}

fn polyline_length_of(points: &[Vec2]) -> f64 {
    points
        .windows(2)
        .map(|pair| pair[0].distance(pair[1]))
        .sum()
}

/// Rotate and translate a selected set of points, pieces, darts, trims, buttonholes, pins, tacks
/// and pleats as one validated edit. The result is one undo step in the editor. Returns the
/// number of items moved. A seam-target pin group, an edge-target tack and a seam allowance rule
/// have no free 2D position and stay unchanged by a rigid transform.
///
/// A trim is attached to a piece edge by `start_mm` and `offset_mm`; when its piece is also in the
/// selection the trim follows the piece unchanged. A trim selected on its own is moved along its
/// edge: the transformed trim centre is projected back onto the edge to give the new start and
/// offset. Its orientation stays along the edge because the pattern model stores no free trim
/// angle. Buttonholes on a selected piece transform with the piece unless they are listed too.
pub fn transform_selection(
    pattern: &mut Pattern,
    items: &[SelectionItem],
    transform: &SelectionTransform,
) -> Result<usize> {
    if !transform.rotation_deg.is_finite()
        || !transform.translation.x.is_finite()
        || !transform.translation.y.is_finite()
        || !transform.pivot.x.is_finite()
        || !transform.pivot.y.is_finite()
    {
        return Err(edit_error("selection transform must be finite"));
    }
    if transform.is_identity() || items.is_empty() {
        return Ok(0);
    }
    let map = |point: Vec2| transform.apply(point);
    let selected_pieces: Vec<&str> = items
        .iter()
        .filter_map(|item| match item {
            SelectionItem::Piece { piece } => Some(piece.as_str()),
            _ => None,
        })
        .collect();
    let selected_holes: Vec<&str> = items
        .iter()
        .filter_map(|item| match item {
            SelectionItem::Buttonhole { buttonhole } => Some(buttonhole.as_str()),
            _ => None,
        })
        .collect();
    let selected_pins: Vec<&str> = items
        .iter()
        .filter_map(|item| match item {
            SelectionItem::Pin { pin } => Some(pin.as_str()),
            _ => None,
        })
        .collect();
    let selected_tacks: Vec<&str> = items
        .iter()
        .filter_map(|item| match item {
            SelectionItem::Tack { tack } => Some(tack.as_str()),
            _ => None,
        })
        .collect();
    let selected_pleats: Vec<&str> = items
        .iter()
        .filter_map(|item| match item {
            SelectionItem::Pleat { pleat } => Some(pleat.as_str()),
            _ => None,
        })
        .collect();
    let mut moved = 0usize;
    apply_edit(pattern, |candidate| {
        for item in items {
            match item {
                SelectionItem::Point {
                    piece,
                    segment,
                    field,
                } => {
                    let index = piece_index(candidate, piece)?;
                    let outline = &mut candidate.pieces[index].outline;
                    match field {
                        PointField::Start => {
                            let position = map(outline.start);
                            outline.start = position;
                            if outline.closed {
                                if let Some(last) = outline.segments.last_mut() {
                                    match &mut last.geometry {
                                        SegmentGeometry::Line { to } => *to = position,
                                        SegmentGeometry::Cubic { to, .. } => *to = position,
                                    }
                                }
                            }
                        }
                        PointField::To => {
                            let segment_id = segment.as_deref().ok_or_else(|| {
                                edit_error("a segment id is required for a segment end point")
                            })?;
                            let segment_index =
                                outline.segment_index(segment_id).ok_or_else(|| {
                                    edit_error(format!(
                                        "piece '{piece}' has no outline segment '{segment_id}'"
                                    ))
                                })?;
                            let is_last = segment_index + 1 == outline.segments.len();
                            let to = &mut outline.segments[segment_index].geometry;
                            match to {
                                SegmentGeometry::Line { to } => *to = map(*to),
                                SegmentGeometry::Cubic { to, .. } => *to = map(*to),
                            }
                            let new_end = outline.segments[segment_index].geometry.to();
                            if outline.closed && is_last {
                                outline.start = new_end;
                            }
                        }
                        PointField::C1 | PointField::C2 => {
                            let segment_id = segment.as_deref().ok_or_else(|| {
                                edit_error("a segment id is required for a control point")
                            })?;
                            let segment_index =
                                outline.segment_index(segment_id).ok_or_else(|| {
                                    edit_error(format!(
                                        "piece '{piece}' has no outline segment '{segment_id}'"
                                    ))
                                })?;
                            match &mut outline.segments[segment_index].geometry {
                                SegmentGeometry::Cubic { c1, c2, .. } => {
                                    if *field == PointField::C1 {
                                        *c1 = map(*c1);
                                    } else {
                                        *c2 = map(*c2);
                                    }
                                }
                                SegmentGeometry::Line { .. } => {
                                    return Err(edit_error(format!(
                                        "segment '{segment_id}' is a line; convert it to cubic before moving control points"
                                    )))
                                }
                            }
                        }
                    }
                    moved += 1;
                }
                SelectionItem::Piece { piece } => {
                    let index = piece_index(candidate, piece)?;
                    let target = &mut candidate.pieces[index];
                    map_path(&mut target.outline, &map);
                    for line in &mut target.internal_lines {
                        map_path(&mut line.path, &map);
                        if let Some(dart) = &mut line.dart {
                            map_dart(dart, &map);
                            sync_dart_line(line);
                        }
                    }
                    let piece_id = target.id.clone();
                    // Notches stay attached: their segment id and parameter t do not change.
                    for hole in &mut candidate.buttonholes {
                        if hole.piece == piece_id && !selected_holes.contains(&hole.id.as_str()) {
                            hole.at = map(hole.at);
                            hole.angle_deg += transform.rotation_deg;
                        }
                    }
                    // Pins, tacks and pleats on the piece follow the piece unless they are
                    // listed in the selection too (then their own arm moves them once).
                    for pin in &mut candidate.pins {
                        if pin.piece == piece_id && !selected_pins.contains(&pin.id.as_str()) {
                            if let PinTarget::Point { at } = &mut pin.target {
                                *at = map(*at);
                            }
                        }
                    }
                    for pleat in &mut candidate.pleats {
                        if pleat.piece == piece_id && !selected_pleats.contains(&pleat.id.as_str())
                        {
                            pleat.start = map(pleat.start);
                            pleat.end = map(pleat.end);
                        }
                    }
                    for tack in &mut candidate.tacks {
                        if selected_tacks.contains(&tack.id.as_str()) {
                            continue;
                        }
                        if tack.piece_a == piece_id {
                            tack.at_a = map(tack.at_a);
                        }
                        match &mut tack.target {
                            TackTarget::Point { piece, at } if *piece == piece_id => {
                                *at = map(*at);
                            }
                            TackTarget::Line { piece, start, end } if *piece == piece_id => {
                                *start = map(*start);
                                *end = map(*end);
                            }
                            _ => {}
                        }
                    }
                    moved += 1;
                }
                SelectionItem::Dart { piece, line } => {
                    let target = dart_mut(candidate, piece, line)?;
                    let Some(mut dart) = target.dart else {
                        return Err(dart_error(format!(
                            "dart '{line}' on '{piece}' has no full dart geometry; use add-dart"
                        )));
                    };
                    map_dart(&mut dart, &map);
                    target.dart = Some(dart);
                    sync_dart_line(target);
                    moved += 1;
                }
                SelectionItem::Trim { trim } => {
                    let position = candidate
                        .trims
                        .iter()
                        .position(|existing| existing.id == *trim)
                        .ok_or_else(|| edit_error(format!("trim '{trim}' not found")))?;
                    let current = candidate.trims[position].clone();
                    if selected_pieces.contains(&current.piece.as_str()) {
                        continue;
                    }
                    let piece = candidate
                        .piece(&current.piece)
                        .ok_or_else(|| {
                            edit_error(format!(
                                "trim '{}' references unknown piece '{}'",
                                current.id, current.piece
                            ))
                        })?
                        .clone();
                    let edge = crate::trims::trim_edge_polyline(&piece, &current)?;
                    let mesh = crate::trims::build_trim_mesh(&piece, &current)?;
                    let anchor = if mesh.vertices.is_empty() {
                        edge[0]
                    } else {
                        let sum = mesh
                            .vertices
                            .iter()
                            .fold(Vec2::new(0.0, 0.0), |acc, v| acc + v.pos);
                        sum * (1.0 / mesh.vertices.len() as f64)
                    };
                    let target = map(anchor);
                    let (base_s, base_side) = project_on_polyline(&edge, anchor);
                    let (new_s, new_side) = project_on_polyline(&edge, target);
                    let total = polyline_length_of(&edge);
                    let mut updated = current.clone();
                    updated.start_mm = (current.start_mm + (new_s - base_s)).clamp(0.0, total);
                    updated.offset_mm = current.offset_mm + (new_side - base_side);
                    candidate.trims[position] = updated;
                    moved += 1;
                }
                SelectionItem::Buttonhole { buttonhole } => {
                    let hole = candidate
                        .buttonholes
                        .iter_mut()
                        .find(|hole| hole.id == *buttonhole)
                        .ok_or_else(|| {
                            edit_error(format!("buttonhole '{buttonhole}' not found"))
                        })?;
                    hole.at = map(hole.at);
                    hole.angle_deg += transform.rotation_deg;
                    moved += 1;
                }
                SelectionItem::Pin { pin } => {
                    let group = candidate
                        .pins
                        .iter_mut()
                        .find(|group| group.id == *pin)
                        .ok_or_else(|| edit_error(format!("pin group '{pin}' not found")))?;
                    // A seam-target pin group follows the seam; only a point pin has a free
                    // position to transform.
                    if let PinTarget::Point { at } = &mut group.target {
                        *at = map(*at);
                        moved += 1;
                    }
                }
                SelectionItem::Tack { tack } => {
                    let position = candidate
                        .tacks
                        .iter()
                        .position(|existing| existing.id == *tack)
                        .ok_or_else(|| edit_error(format!("tack '{tack}' not found")))?;
                    let current = &mut candidate.tacks[position];
                    current.at_a = map(current.at_a);
                    match &mut current.target {
                        TackTarget::Point { at, .. } => {
                            *at = map(*at);
                        }
                        TackTarget::Line { start, end, .. } => {
                            *start = map(*start);
                            *end = map(*end);
                        }
                        // An edge or seam target follows its piece; nothing free to move.
                        TackTarget::Edge { .. } => {}
                    }
                    moved += 1;
                }
                SelectionItem::Pleat { pleat } => {
                    let position = candidate
                        .pleats
                        .iter()
                        .position(|existing| existing.id == *pleat)
                        .ok_or_else(|| edit_error(format!("pleat '{pleat}' not found")))?;
                    let start = map(candidate.pleats[position].start);
                    let end = map(candidate.pleats[position].end);
                    candidate.pleats[position].start = start;
                    candidate.pleats[position].end = end;
                    moved += 1;
                }
                SelectionItem::SeamAllowance { piece } => {
                    // A seam allowance rule has no 2D position; it follows its piece. Validate
                    // that the piece still exists.
                    piece_index(candidate, piece)?;
                }
            }
        }
        Ok(())
    })?;
    Ok(moved)
}

/// Delete a selected set of points, pieces, darts, trims, buttonholes, pins, tacks, pleats and
/// seam allowance rules as one validated edit. Returns the number of items removed. A deleted piece also removes the sewing, pins, pleats,
/// tacks, notches, seam-allowance rules, trims and buttonholes that belong to it. A deleted
/// buttonhole clears the button trim link to it. Deleting the last piece is refused.
pub fn delete_selection(pattern: &mut Pattern, items: &[SelectionItem]) -> Result<usize> {
    if items.is_empty() {
        return Ok(0);
    }
    let selected_pieces: Vec<&str> = items
        .iter()
        .filter_map(|item| match item {
            SelectionItem::Piece { piece } => Some(piece.as_str()),
            _ => None,
        })
        .collect();
    let mut removed = 0usize;
    apply_edit(pattern, |candidate| {
        // Outline points first, while every segment still exists.
        for item in items {
            if let SelectionItem::Point {
                piece,
                segment: Some(segment),
                field: PointField::To,
            } = item
            {
                if selected_pieces.contains(&piece.as_str()) {
                    continue;
                }
                let index = piece_index(candidate, piece)?;
                let target = &mut candidate.pieces[index];
                if target.outline.segments.len() <= 3 {
                    return Err(edit_error(
                        "cannot remove a point: a closed outline needs at least 3 segments",
                    ));
                }
                if target
                    .seam_lines
                    .iter()
                    .any(|seam| seam.segment_ids.iter().any(|id| id == segment))
                {
                    return Err(edit_error(format!(
                        "segment '{segment}' is used by a seam line; remove or change the seam first"
                    )));
                }
                let segment_index = target.outline.segment_index(segment).ok_or_else(|| {
                    edit_error(format!(
                        "piece '{piece}' has no outline segment '{segment}'"
                    ))
                })?;
                let end = target.outline.segments[segment_index].geometry.to();
                if segment_index == 0 {
                    target.outline.start = end;
                    target.outline.segments.remove(0);
                    if target.outline.closed {
                        if let Some(last) = target.outline.segments.last_mut() {
                            match &mut last.geometry {
                                SegmentGeometry::Line { to } => *to = end,
                                SegmentGeometry::Cubic { to, .. } => *to = end,
                            }
                        }
                    }
                } else {
                    let previous = segment_index - 1;
                    match &mut target.outline.segments[previous].geometry {
                        SegmentGeometry::Line { to } => *to = end,
                        SegmentGeometry::Cubic { to, .. } => *to = end,
                    }
                    target.outline.segments.remove(segment_index);
                }
                removed += 1;
            } else if let SelectionItem::Point { field, .. } = item {
                if *field != PointField::To {
                    return Err(edit_error(
                        "only outline segment end points can be deleted; control points and the outline start stay",
                    ));
                }
            }
        }
        // Darts on pieces that stay.
        for item in items {
            if let SelectionItem::Dart { piece, line } = item {
                if selected_pieces.contains(&piece.as_str()) {
                    continue;
                }
                let index = piece_index(candidate, piece)?;
                let target = &mut candidate.pieces[index];
                let position = target
                    .internal_lines
                    .iter()
                    .position(|candidate| candidate.id == *line && candidate.dart.is_some())
                    .ok_or_else(|| {
                        edit_error(format!("dart '{line}' on piece '{piece}' not found"))
                    })?;
                target.internal_lines.remove(position);
                removed += 1;
            }
        }
        // Trims.
        for item in items {
            if let SelectionItem::Trim { trim } = item {
                let position = candidate
                    .trims
                    .iter()
                    .position(|existing| existing.id == *trim)
                    .ok_or_else(|| edit_error(format!("trim '{trim}' not found")))?;
                candidate.trims.remove(position);
                removed += 1;
            }
        }
        // Buttonholes, clearing the button trim links.
        for item in items {
            if let SelectionItem::Buttonhole { buttonhole } = item {
                let position = candidate
                    .buttonholes
                    .iter()
                    .position(|existing| existing.id == *buttonhole)
                    .ok_or_else(|| edit_error(format!("buttonhole '{buttonhole}' not found")))?;
                let hole = candidate.buttonholes.remove(position);
                for trim in &mut candidate.trims {
                    if trim.buttonhole.as_deref() == Some(hole.id.as_str()) {
                        trim.buttonhole = None;
                        trim.fastened = false;
                    }
                }
                removed += 1;
            }
        }
        // Pin groups.
        for item in items {
            if let SelectionItem::Pin { pin } = item {
                let position = candidate
                    .pins
                    .iter()
                    .position(|existing| existing.id == *pin)
                    .ok_or_else(|| edit_error(format!("pin group '{pin}' not found")))?;
                candidate.pins.remove(position);
                removed += 1;
            }
        }
        // Tacks.
        for item in items {
            if let SelectionItem::Tack { tack } = item {
                let position = candidate
                    .tacks
                    .iter()
                    .position(|existing| existing.id == *tack)
                    .ok_or_else(|| edit_error(format!("tack '{tack}' not found")))?;
                candidate.tacks.remove(position);
                removed += 1;
            }
        }
        // Pleats.
        for item in items {
            if let SelectionItem::Pleat { pleat } = item {
                let position = candidate
                    .pleats
                    .iter()
                    .position(|existing| existing.id == *pleat)
                    .ok_or_else(|| edit_error(format!("pleat '{pleat}' not found")))?;
                candidate.pleats.remove(position);
                removed += 1;
            }
        }
        // Seam allowance rules of a selected piece: the piece default and every per-edge rule.
        for item in items {
            if let SelectionItem::SeamAllowance { piece } = item {
                piece_index(candidate, piece)?;
                let before = candidate.seam_allowances.len();
                candidate
                    .seam_allowances
                    .retain(|rule| rule.piece != *piece);
                if candidate.seam_allowances.len() == before {
                    return Err(edit_error(format!(
                        "piece '{piece}' has no seam allowance rules to delete"
                    )));
                }
                removed += 1;
            }
        }
        // Pieces last, with every rule that references them.
        for item in items {
            if let SelectionItem::Piece { piece } = item {
                let index = piece_index(candidate, piece)?;
                if candidate.pieces.len() <= 1 {
                    return Err(edit_error(
                        "cannot remove the last piece: a pattern needs at least one piece",
                    ));
                }
                candidate.pieces.remove(index);
                candidate
                    .sewing
                    .retain(|relation| relation.a.piece != *piece && relation.b.piece != *piece);
                candidate.pins.retain(|pin| pin.piece != *piece);
                candidate.pleats.retain(|pleat| pleat.piece != *piece);
                candidate.tacks.retain(|tack| {
                    if tack.piece_a == *piece {
                        return false;
                    }
                    match &tack.target {
                        TackTarget::Point { piece: p, .. }
                        | TackTarget::Line { piece: p, .. }
                        | TackTarget::Edge { piece: p, .. } => p != piece,
                    }
                });
                candidate.notches.retain(|notch| notch.piece != *piece);
                candidate
                    .seam_allowances
                    .retain(|rule| rule.piece != *piece);
                candidate.trims.retain(|trim| trim.piece != *piece);
                candidate.buttonholes.retain(|hole| hole.piece != *piece);
                removed += 1;
            }
        }
        Ok(())
    })?;
    Ok(removed)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::templates::{create_pattern, TemplateKind};

    #[test]
    fn set_point_and_undo_by_clone_is_safe_on_error() {
        let mut pattern = create_pattern(TemplateKind::Panel, None);
        let before = pattern.clone();
        set_outline_point(
            &mut pattern,
            "panel",
            Some("top"),
            PointField::To,
            Vec2::new(-150.0, 420.0),
        )
        .unwrap();
        assert_ne!(pattern, before);
        assert_eq!(pattern.pieces[0].outline.segments[2].geometry.to().y, 420.0);

        let snapshot = pattern.clone();
        // A non-finite or self-intersecting edit must fail and leave the pattern untouched.
        let err = set_outline_point(
            &mut pattern,
            "panel",
            Some("top"),
            PointField::To,
            Vec2::new(f64::NAN, 0.0),
        );
        assert!(err.is_err());
        assert_eq!(pattern, snapshot);
    }

    #[test]
    fn split_line_and_cubic_adds_points_and_keeps_seam_valid() {
        let mut pattern = create_pattern(TemplateKind::Panel, None);
        let before_segments = pattern.pieces[0].outline.segments.len();
        let new_id = add_point(&mut pattern, "panel", "bottom", 0.5).unwrap();
        assert_eq!(new_id, "bottom_1");
        assert_eq!(
            pattern.pieces[0].outline.segments.len(),
            before_segments + 1
        );
        assert!((pattern.pieces[0].outline.segments[0].geometry.to().x - 0.0).abs() < 1e-9);
        // Split a cubic: convert top, then split it.
        set_segment_kind(&mut pattern, "panel", "top", SegmentKind::Cubic).unwrap();
        let curve_id = add_point(&mut pattern, "panel", "top", 0.5).unwrap();
        assert!(pattern.pieces[0].outline.segment_index(&curve_id).is_some());
        pattern.validate().unwrap();
    }

    #[test]
    fn remove_point_rejects_seam_used_segment_and_works_otherwise() {
        let mut pattern = create_pattern(TemplateKind::Panel, None);
        let err = remove_point(&mut pattern, "panel", "top").unwrap_err();
        assert!(err.to_string().contains("used by a seam line"), "{err}");
        // Add an extra point on the bottom edge, then remove it.
        let new_id = add_point(&mut pattern, "panel", "bottom", 0.5).unwrap();
        remove_point(&mut pattern, "panel", &new_id).unwrap();
        assert_eq!(pattern.pieces[0].outline.segments.len(), 4);
        pattern.validate().unwrap();
    }

    #[test]
    fn seam_and_internal_line_crud_validates() {
        let mut pattern = create_pattern(TemplateKind::Panel, None);
        add_seam(
            &mut pattern,
            "panel",
            "hem",
            "Hem",
            vec!["bottom".to_owned()],
        )
        .unwrap();
        assert!(pattern.pieces[0].seam("hem").is_some());
        remove_seam(&mut pattern, "panel", "hem").unwrap();
        assert!(remove_seam(&mut pattern, "panel", "top").is_err());

        add_internal_line(
            &mut pattern,
            "panel",
            "dart-1",
            "Waist dart",
            InternalLineKind::Dart,
            Vec2::new(0.0, 100.0),
            Vec2::new(0.0, 220.0),
        )
        .unwrap();
        assert_eq!(pattern.pieces[0].internal_lines.len(), 1);
        remove_internal_line(&mut pattern, "panel", "dart-1").unwrap();
        assert!(pattern.pieces[0].internal_lines.is_empty());
    }

    #[test]
    fn remove_piece_cleans_references_and_protects_last_piece() {
        let mut pattern = create_pattern(TemplateKind::Layered, None);
        remove_piece(&mut pattern, "collar_front").unwrap();
        assert!(pattern.piece("collar_front").is_none());
        assert!(pattern
            .sewing
            .iter()
            .all(|rel| rel.a.piece != "collar_front" && rel.b.piece != "collar_front"));
        assert!(pattern
            .tacks
            .iter()
            .all(|tack| tack.piece_a != "collar_front"
                && !matches!(&tack.target,
                    TackTarget::Point { piece, .. }
                        | TackTarget::Line { piece, .. }
                        | TackTarget::Edge { piece, .. }
                        if piece == "collar_front")));
        pattern.validate().unwrap();

        let mut single = create_pattern(TemplateKind::Panel, None);
        assert!(remove_piece(&mut single, "panel").is_err());
        assert_eq!(single.pieces.len(), 1);
    }

    #[test]
    fn layer_tack_and_pleat_edits_validate() {
        let mut pattern = create_pattern(TemplateKind::Panel, None);
        set_piece_layer(&mut pattern, "panel", 2).unwrap();
        assert_eq!(pattern.pieces[0].layer, 2);
        let tack = Tack {
            id: "tack-1".to_owned(),
            name: "Pin to self".to_owned(),
            piece_a: "panel".to_owned(),
            at_a: Vec2::new(0.0, 0.0),
            target: TackTarget::Point {
                piece: "panel".to_owned(),
                at: Vec2::new(0.0, 0.0),
            },
            release_step: None,
        };
        add_tack(&mut pattern, tack).unwrap();
        assert_eq!(pattern.tacks.len(), 1);
        assert!(add_tack(
            &mut pattern,
            Tack {
                id: "tack-1".to_owned(),
                name: "duplicate".to_owned(),
                piece_a: "panel".to_owned(),
                at_a: Vec2::new(0.0, 0.0),
                target: TackTarget::Point {
                    piece: "panel".to_owned(),
                    at: Vec2::new(0.0, 0.0)
                },
                release_step: None,
            }
        )
        .is_err());
        remove_tack(&mut pattern, "tack-1").unwrap();
        assert!(pattern.tacks.is_empty());
        let pleat = Pleat {
            id: "pleat-1".to_owned(),
            name: "Pleat".to_owned(),
            piece: "panel".to_owned(),
            start: Vec2::new(0.0, 100.0),
            end: Vec2::new(0.0, 300.0),
            width_mm: 30.0,
            depth_mm: 10.0,
            kind: crate::pattern::PleatKind::Knife,
            count: 1,
            spacing_mm: 0.0,
            fold_direction: 1,
        };
        add_pleat(&mut pattern, pleat).unwrap();
        assert_eq!(pattern.pleats.len(), 1);
        remove_pleat(&mut pattern, "pleat-1").unwrap();
        assert!(pattern.pleats.is_empty());
        pattern.validate().unwrap();
    }

    #[test]
    fn set_sewing_stage_validates_and_updates() {
        let mut pattern = create_pattern(TemplateKind::Drape, None);
        set_sewing_stage(&mut pattern, "centre-seam", 2).unwrap();
        assert_eq!(pattern.sewing[0].stage, 2);
        assert_eq!(pattern.summary().unwrap().sewing_stage_count, 1);
        let err = set_sewing_stage(&mut pattern, "missing", 1).unwrap_err();
        assert!(err.to_string().contains("not found"), "{err}");
        let err = set_sewing_stage(&mut pattern, "centre-seam", 1000).unwrap_err();
        assert!(err.to_string().contains("at most 999"), "{err}");
        assert_eq!(pattern.sewing[0].stage, 2);
        pattern.validate().unwrap();
    }

    #[test]
    fn full_dart_edits_validate_and_manipulate() {
        let mut pattern = create_pattern(TemplateKind::Panel, None);
        let apex = Vec2::new(0.0, 150.0);
        let leg_a = Vec2::new(-15.0, 300.0);
        let leg_b = Vec2::new(15.0, 300.0);
        add_dart(
            &mut pattern,
            "panel",
            "dart-1",
            "Waist dart",
            apex,
            leg_a,
            leg_b,
        )
        .unwrap();
        let line = pattern.pieces[0]
            .internal_lines
            .iter()
            .find(|line| line.id == "dart-1")
            .unwrap();
        let dart = line.dart.unwrap();
        assert!((dart.intake_mm() - 30.0).abs() < 1e-6);
        assert!((dart.length_mm() - 150.0).abs() < 1e-6);
        assert!(line.path.start.distance(apex) < 1e-9);
        assert!(
            line.path.segments[0]
                .geometry
                .to()
                .distance(dart.mouth_center())
                < 1e-9
        );

        set_dart_intake(&mut pattern, "panel", "dart-1", 40.0).unwrap();
        let dart = pattern.pieces[0].internal_lines[0].dart.unwrap();
        assert!((dart.intake_mm() - 40.0).abs() < 1e-6);
        assert!((dart.length_mm() - 150.0).abs() < 1e-6);

        let leg_a_len = dart.apex.distance(dart.leg_a);
        let leg_b_len = dart.apex.distance(dart.leg_b);
        rotate_dart(&mut pattern, "panel", "dart-1", 90.0).unwrap();
        let rotated = pattern.pieces[0].internal_lines[0].dart.unwrap();
        assert!((rotated.intake_mm() - 40.0).abs() < 1e-6);
        assert!((rotated.apex.distance(rotated.leg_a) - leg_a_len).abs() < 1e-6);
        assert!((rotated.apex.distance(rotated.leg_b) - leg_b_len).abs() < 1e-6);
        assert!(rotated.mouth_center().distance(Vec2::new(-150.0, 150.0)) < 1e-6);

        transfer_dart(
            &mut pattern,
            "panel",
            "dart-1",
            Vec2::new(0.0, 100.0),
            Vec2::new(0.0, 250.0),
        )
        .unwrap();
        let moved = pattern.pieces[0].internal_lines[0].dart.unwrap();
        assert!(moved.apex.distance(Vec2::new(0.0, 100.0)) < 1e-6);
        assert!(moved.mouth_center().distance(Vec2::new(0.0, 250.0)) < 1e-6);
        assert!((moved.intake_mm() - 40.0).abs() < 1e-6);

        update_dart(
            &mut pattern,
            "panel",
            "dart-1",
            Some(Vec2::new(2.0, 120.0)),
            None,
            Some(Vec2::new(25.0, 240.0)),
        )
        .unwrap();
        let edited = pattern.pieces[0].internal_lines[0].dart.unwrap();
        assert!(edited.apex.distance(Vec2::new(2.0, 120.0)) < 1e-6);
        assert!(edited.leg_b.distance(Vec2::new(25.0, 240.0)) < 1e-6);

        let before = pattern.clone();
        assert!(update_dart(
            &mut pattern,
            "panel",
            "dart-1",
            None,
            Some(Vec2::new(0.0, 0.0)),
            Some(Vec2::new(0.0, 0.0))
        )
        .is_err());
        assert_eq!(
            pattern, before,
            "rejected dart edit must not change the pattern"
        );
        assert!(add_dart(&mut pattern, "panel", "dart-2", "", apex, leg_a, leg_a).is_err());
        assert_eq!(pattern, before);

        let json = serde_json::to_string(&pattern).unwrap();
        let parsed: Pattern = serde_json::from_str(&json).unwrap();
        assert_eq!(parsed, pattern);
        pattern.validate().unwrap();
    }

    #[test]
    fn sewing_timing_validates_and_updates() {
        let mut pattern = create_pattern(TemplateKind::Drape, None);
        set_sewing_timing(&mut pattern, "centre-seam", Some(2), Some(6)).unwrap();
        assert_eq!(pattern.sewing[0].start_step, Some(2));
        assert_eq!(pattern.sewing[0].release_step, Some(6));
        assert!(set_sewing_timing(&mut pattern, "centre-seam", Some(6), Some(6)).is_err());
        assert!(set_sewing_timing(&mut pattern, "centre-seam", Some(0), None).is_err());
        assert!(set_sewing_timing(&mut pattern, "missing", Some(1), None).is_err());
        assert_eq!(pattern.sewing[0].start_step, Some(2));
        set_sewing_timing(&mut pattern, "centre-seam", None, None).unwrap();
        assert_eq!(pattern.sewing[0].start_step, None);
        assert_eq!(pattern.sewing[0].release_step, None);
        pattern.validate().unwrap();
    }

    #[test]
    fn pin_and_tack_release_timing_validates_and_roundtrips() {
        let mut pattern = create_pattern(TemplateKind::Drape, None);
        assert_eq!(pattern.pins.len(), 2);
        set_pin_release(&mut pattern, "pin-front-top", Some(4)).unwrap();
        assert_eq!(pattern.pins[0].release_step, Some(4));
        assert!(set_pin_release(&mut pattern, "pin-front-top", Some(0)).is_err());
        assert!(set_pin_release(&mut pattern, "missing", Some(2)).is_err());
        let json = serde_json::to_string(&pattern).unwrap();
        assert!(json.contains("\"release_step\":4"));
        let parsed: Pattern = serde_json::from_str(&json).unwrap();
        assert_eq!(parsed.pins[0].release_step, Some(4));

        let mut layered = create_pattern(TemplateKind::Layered, None);
        assert!(!layered.tacks.is_empty());
        let tack_id = layered.tacks[0].id.clone();
        set_tack_release(&mut layered, &tack_id, Some(6)).unwrap();
        assert_eq!(layered.tacks[0].release_step, Some(6));
        assert!(set_tack_release(&mut layered, &tack_id, Some(0)).is_err());
        assert!(set_tack_release(&mut layered, "missing", Some(2)).is_err());
        layered.validate().unwrap();
        set_pin_release(&mut pattern, "pin-front-top", None).unwrap();
        assert_eq!(pattern.pins[0].release_step, None);
        set_tack_release(&mut layered, &tack_id, None).unwrap();
        assert_eq!(layered.tacks[0].release_step, None);

        let mut invalid = pattern.clone();
        invalid.pins[0].release_step = Some(0);
        assert!(invalid.validate().is_err());
        let mut invalid_tack = layered.clone();
        invalid_tack.tacks[0].release_step = Some(0);
        assert!(invalid_tack.validate().is_err());
    }

    #[test]
    fn pin_groups_are_added_removed_and_validated() {
        use crate::pattern::PinTarget;
        let mut pattern = create_pattern(TemplateKind::Drape, None);
        let before = pattern.pins.len();
        let pin = PinGroup {
            id: "pin-extra".to_owned(),
            piece: "front".to_owned(),
            target: PinTarget::Point {
                at: Vec2::new(0.0, 0.0),
            },
            release_step: Some(3),
        };
        add_pin(&mut pattern, pin).unwrap();
        assert_eq!(pattern.pins.len(), before + 1);
        assert_eq!(pattern.pins.last().unwrap().release_step, Some(3));
        assert!(add_pin(
            &mut pattern,
            PinGroup {
                id: "pin-extra".to_owned(),
                piece: "front".to_owned(),
                target: PinTarget::Point {
                    at: Vec2::new(0.0, 0.0),
                },
                release_step: None,
            }
        )
        .is_err());
        let bad = PinGroup {
            id: "pin-bad".to_owned(),
            piece: "missing".to_owned(),
            target: PinTarget::Point {
                at: Vec2::new(0.0, 0.0),
            },
            release_step: None,
        };
        assert!(add_pin(&mut pattern, bad).is_err());
        assert!(pattern.pins.iter().all(|p| p.id != "pin-bad"));
        let bad_release = PinGroup {
            id: "pin-zero".to_owned(),
            piece: "front".to_owned(),
            target: PinTarget::Point {
                at: Vec2::new(0.0, 0.0),
            },
            release_step: Some(0),
        };
        assert!(add_pin(&mut pattern, bad_release).is_err());
        let json = pattern.to_json().unwrap();
        let back = Pattern::from_json(&json).unwrap();
        assert_eq!(back.pins.len(), before + 1);
        remove_pin(&mut pattern, "pin-extra").unwrap();
        assert_eq!(pattern.pins.len(), before);
        assert!(remove_pin(&mut pattern, "pin-extra").is_err());
    }

    #[test]
    fn trim_buttonhole_pin_and_tack_can_be_edited_and_removed() {
        use crate::pattern::{PinTarget, Tack, TackTarget, TrimAttachment, TrimKind};
        let mut pattern = create_pattern(TemplateKind::Drape, None);
        let piece = pattern.pieces[0].id.clone();
        let seam = pattern.pieces[0].seam_lines[0].id.clone();

        // Buttonhole add, edit and remove.
        let mut hole = Buttonhole {
            id: "hole-edit".to_owned(),
            name: "Buttonhole".to_owned(),
            piece: piece.clone(),
            at: Vec2::new(10.0, 20.0),
            angle_deg: 0.0,
            length_mm: 18.0,
        };
        add_buttonhole(&mut pattern, hole.clone()).unwrap();
        hole.at = Vec2::new(30.0, 40.0);
        hole.angle_deg = 30.0;
        hole.length_mm = 22.0;
        set_buttonhole(&mut pattern, hole.clone()).unwrap();
        let stored = pattern
            .buttonholes
            .iter()
            .find(|h| h.id == "hole-edit")
            .unwrap();
        assert_eq!(stored.at, Vec2::new(30.0, 40.0));
        assert_eq!(stored.angle_deg, 30.0);
        assert_eq!(stored.length_mm, 22.0);
        assert!(set_buttonhole(
            &mut pattern,
            Buttonhole {
                id: "missing".to_owned(),
                ..hole.clone()
            }
        )
        .is_err());
        let mut bad_hole = hole.clone();
        bad_hole.length_mm = 0.0;
        assert!(set_buttonhole(&mut pattern, bad_hole).is_err());
        bad_hole = hole.clone();
        bad_hole.piece = "missing".to_owned();
        assert!(set_buttonhole(&mut pattern, bad_hole).is_err());

        // Trim add, edit, invalid edit and remove.
        let mut trim = Trim {
            id: "trim-edit".to_owned(),
            name: "Button".to_owned(),
            piece: piece.clone(),
            kind: TrimKind::Button,
            attachment: TrimAttachment::Seam { seam: seam.clone() },
            spacing_mm: 60.0,
            size_mm: 18.0,
            offset_mm: 0.0,
            start_mm: 0.0,
            material: Default::default(),
            buttonhole: Some("hole-edit".to_owned()),
            fastened: false,
            open_fraction: 0.0,
        };
        add_trim(&mut pattern, trim.clone()).unwrap();
        trim.spacing_mm = 35.0;
        trim.size_mm = 14.0;
        trim.offset_mm = 2.5;
        trim.start_mm = 5.0;
        set_trim(&mut pattern, trim.clone()).unwrap();
        let stored = pattern.trims.iter().find(|t| t.id == "trim-edit").unwrap();
        assert_eq!(stored.spacing_mm, 35.0);
        assert_eq!(stored.size_mm, 14.0);
        assert_eq!(stored.offset_mm, 2.5);
        assert_eq!(stored.start_mm, 5.0);
        assert!(set_trim(
            &mut pattern,
            Trim {
                id: "missing".to_owned(),
                ..trim.clone()
            }
        )
        .is_err());
        let mut bad_trim = trim.clone();
        bad_trim.spacing_mm = 0.0;
        assert!(set_trim(&mut pattern, bad_trim).is_err());
        let mut bad_link = trim.clone();
        bad_link.buttonhole = Some("missing-hole".to_owned());
        assert!(set_trim(&mut pattern, bad_link).is_err());

        // Pin group add, edit (piece/target/release) and remove.
        let before_pins = pattern.pins.len();
        let mut pin = PinGroup {
            id: "pin-edit".to_owned(),
            piece: piece.clone(),
            target: PinTarget::Seam { seam: seam.clone() },
            release_step: Some(4),
        };
        add_pin(&mut pattern, pin.clone()).unwrap();
        pin.target = PinTarget::Point {
            at: Vec2::new(12.0, -8.0),
        };
        pin.release_step = Some(9);
        set_pin(&mut pattern, pin.clone()).unwrap();
        let stored = pattern.pins.iter().find(|p| p.id == "pin-edit").unwrap();
        assert!(matches!(stored.target, PinTarget::Point { .. }));
        assert_eq!(stored.release_step, Some(9));
        assert!(set_pin(
            &mut pattern,
            PinGroup {
                id: "missing".to_owned(),
                ..pin.clone()
            }
        )
        .is_err());
        let mut bad_pin = pin.clone();
        bad_pin.release_step = Some(0);
        assert!(set_pin(&mut pattern, bad_pin).is_err());
        let mut bad_pin_piece = pin.clone();
        bad_pin_piece.piece = "missing".to_owned();
        assert!(set_pin(&mut pattern, bad_pin_piece).is_err());
        remove_pin(&mut pattern, "pin-edit").unwrap();
        assert_eq!(pattern.pins.len(), before_pins);

        // Tack add, edit target/release and remove.
        let before_tacks = pattern.tacks.len();
        let other = pattern
            .pieces
            .iter()
            .find(|p| p.id != piece)
            .map(|p| p.id.clone())
            .unwrap_or_else(|| piece.clone());
        let mut tack = Tack {
            id: "tack-edit".to_owned(),
            name: "Tack".to_owned(),
            piece_a: piece.clone(),
            at_a: Vec2::new(5.0, 5.0),
            target: TackTarget::Point {
                piece: other.clone(),
                at: Vec2::new(0.0, 0.0),
            },
            release_step: Some(3),
        };
        add_tack(&mut pattern, tack.clone()).unwrap();
        tack.target = TackTarget::Point {
            piece: other.clone(),
            at: Vec2::new(25.0, -12.0),
        };
        tack.release_step = Some(11);
        set_tack(&mut pattern, tack.clone()).unwrap();
        let stored = pattern.tacks.iter().find(|t| t.id == "tack-edit").unwrap();
        assert_eq!(stored.release_step, Some(11));
        assert!(
            matches!(&stored.target, TackTarget::Point { at, .. } if *at == Vec2::new(25.0, -12.0))
        );
        assert!(set_tack(
            &mut pattern,
            Tack {
                id: "missing".to_owned(),
                ..tack.clone()
            }
        )
        .is_err());
        let mut bad_tack = tack.clone();
        bad_tack.release_step = Some(0);
        assert!(set_tack(&mut pattern, bad_tack).is_err());

        let json = pattern.to_json().unwrap();
        let back = Pattern::from_json(&json).unwrap();
        assert_eq!(back.trims.len(), pattern.trims.len());
        assert_eq!(back.buttonholes.len(), pattern.buttonholes.len());
        assert_eq!(back.tacks.len(), pattern.tacks.len());
        remove_trim(&mut pattern, "trim-edit").unwrap();
        remove_buttonhole(&mut pattern, "hole-edit").unwrap();
        remove_tack(&mut pattern, "tack-edit").unwrap();
        assert_eq!(pattern.tacks.len(), before_tacks);
        pattern.validate().unwrap();
    }

    #[test]
    fn blank_piece_is_added_from_a_polygon_and_validated() {
        let mut pattern = create_pattern(TemplateKind::Panel, None);
        let outline = [
            Vec2::new(0.0, 0.0),
            Vec2::new(120.0, 0.0),
            Vec2::new(120.0, 160.0),
            Vec2::new(0.0, 160.0),
        ];
        add_blank_piece(&mut pattern, "pocket", "Pocket", &outline, 1).unwrap();
        let piece = pattern.piece("pocket").expect("blank piece exists");
        assert_eq!(piece.name, "Pocket");
        assert_eq!(piece.layer, 1);
        assert_eq!(piece.outline.segments.len(), 4);
        assert!(piece.outline.closed);
        assert_eq!(piece.outline.segments[0].id, "edge_1");
        assert_eq!(piece.outline.segments[3].geometry.to(), outline[0]);
        let json = pattern.to_json().unwrap();
        let back = Pattern::from_json(&json).unwrap();
        assert_eq!(back.piece("pocket").unwrap().outline.segments.len(), 4);
        // Duplicate ids, too few points and self-intersecting outlines are rejected.
        assert!(add_blank_piece(&mut pattern, "pocket", "Again", &outline, 0).is_err());
        assert!(add_blank_piece(&mut pattern, "tiny", "Tiny", &outline[..2], 0).is_err());
        let bowtie = [
            Vec2::new(0.0, 0.0),
            Vec2::new(100.0, 100.0),
            Vec2::new(100.0, 0.0),
            Vec2::new(0.0, 100.0),
        ];
        assert!(add_blank_piece(&mut pattern, "bowtie", "Bowtie", &bowtie, 0).is_err());
        assert!(pattern.piece("bowtie").is_none());
    }
}
