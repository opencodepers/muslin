//! Automatic sewing proposal.
//!
//! Matches seam lines by label category, boundary length, and traversal direction. Produces a
//! proposal with a length-mismatch report that can be inspected before it is applied to a
//! pattern.

use crate::error::{MuslinError, Result};
use crate::geom2d::{polygon_centroid, polyline_length, signed_area};
use crate::math::Vec2;
use crate::pattern::{Pattern, PatternPiece, SeamRef, SegmentGeometry, SewingRelation};
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;

/// Length mismatch tolerance as a percentage of the longer seam.
pub const DEFAULT_TOLERANCE_PERCENT: f64 = 15.0;

/// One proposed sewing relation with measured seam lengths.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SewingProposal {
    /// Proposed relation identifier.
    pub id: String,
    /// Proposed display name.
    pub name: String,
    /// First seam.
    pub a: SeamRef,
    /// Second seam.
    pub b: SeamRef,
    /// Whether seam B is reversed before pairing points.
    pub reverse_b: bool,
    /// Length of seam A in millimetres.
    pub length_a_mm: f64,
    /// Length of seam B in millimetres.
    pub length_b_mm: f64,
    /// Signed length difference (A minus B) in millimetres.
    pub length_diff_mm: f64,
    /// Signed length difference as a percentage of the longer seam.
    pub length_diff_percent: f64,
}

/// A label-compatible seam pair whose lengths differ by more than the tolerance.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct LengthMismatch {
    /// First seam.
    pub a: SeamRef,
    /// Second seam.
    pub b: SeamRef,
    /// Length of seam A in millimetres.
    pub length_a_mm: f64,
    /// Length of seam B in millimetres.
    pub length_b_mm: f64,
    /// Signed length difference (A minus B) in millimetres.
    pub length_diff_mm: f64,
    /// Signed difference as a percentage of the longer seam.
    pub length_diff_percent: f64,
    /// Suggested action.
    pub note: String,
}

/// A seam line that had no compatible partner.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct UnpairedSeam {
    /// Piece identifier.
    pub piece: String,
    /// Seam identifier.
    pub seam: String,
    /// Seam display name.
    pub name: String,
    /// Length in millimetres.
    pub length_mm: f64,
    /// Label category recognised by the matcher.
    pub category: String,
}

/// Result of the automatic sewing proposal.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SewingPlan {
    /// Tolerance used for the length check, in percent.
    pub tolerance_percent: f64,
    /// Proposed sewing relations ready to apply.
    pub pairs: Vec<SewingProposal>,
    /// Label-compatible pairs that failed the length tolerance.
    pub mismatches: Vec<LengthMismatch>,
    /// Sewable seams that had no compatible partner.
    pub unpaired: Vec<UnpairedSeam>,
    /// Hem, waist, neck and top edges intentionally left open.
    pub open_edges: Vec<UnpairedSeam>,
}

/// Flatten one seam line into a polyline and return its length in millimetres.
pub fn seam_length_mm(piece: &PatternPiece, seam_id: &str) -> Option<f64> {
    let seam = piece.seam(seam_id)?;
    let mut total = 0.0;
    for segment_id in &seam.segment_ids {
        let index = piece.outline.segment_index(segment_id)?;
        let from = piece.outline.segment_start(index)?;
        let points = crate::pattern::BezierPath::flatten_segment(
            from,
            &piece.outline.segments[index].geometry,
            0.5,
        );
        let mut previous = from;
        for point in points {
            total += previous.distance(point);
            previous = point;
        }
    }
    Some(total)
}

/// Flatten one seam line into a polyline in pattern millimetres.
pub fn seam_polyline(piece: &PatternPiece, seam_id: &str) -> Option<Vec<Vec2>> {
    let seam = piece.seam(seam_id)?;
    let mut out = Vec::new();
    let mut started = false;
    for segment_id in &seam.segment_ids {
        let index = piece.outline.segment_index(segment_id)?;
        let from = piece.outline.segment_start(index)?;
        if !started {
            out.push(from);
            started = true;
        }
        let points = crate::pattern::BezierPath::flatten_segment(
            from,
            &piece.outline.segments[index].geometry,
            0.5,
        );
        out.extend(points);
    }
    Some(out)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Side {
    Left,
    Right,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum FrontBack {
    Front,
    Back,
}

#[derive(Clone, Debug, PartialEq, Eq)]
enum Category {
    Side(Option<Side>),
    Shoulder(Option<Side>),
    Armhole(Option<Side>),
    Cap(Option<FrontBack>),
    Underarm(Option<Side>),
    Outseam(Option<Side>),
    Inseam(Option<Side>),
    GenericSide(Option<Side>),
    OpenEdge,
    Other,
}

impl Category {
    fn label(&self) -> &'static str {
        match self {
            Category::Side(_) => "side",
            Category::Shoulder(_) => "shoulder",
            Category::Armhole(_) => "armhole",
            Category::Cap(_) => "cap",
            Category::Underarm(_) => "underarm",
            Category::Outseam(_) => "outseam",
            Category::Inseam(_) => "inseam",
            Category::GenericSide(_) => "side",
            Category::OpenEdge => "open_edge",
            Category::Other => "other",
        }
    }

    fn sewable(&self) -> bool {
        !matches!(self, Category::OpenEdge | Category::Other)
    }
}

#[derive(Clone, Debug)]
struct SeamInfo {
    piece: String,
    piece_name: String,
    seam: String,
    name: String,
    length: f64,
    category: Category,
    normalized_start: Vec2,
    normalized_end: Vec2,
}

fn side_token(text: &str) -> Option<Side> {
    let tokens: Vec<&str> = text
        .split(|c: char| !c.is_ascii_alphanumeric())
        .filter(|t| !t.is_empty())
        .collect();
    if tokens.contains(&"left") {
        Some(Side::Left)
    } else if tokens.contains(&"right") {
        Some(Side::Right)
    } else {
        None
    }
}

fn front_back_token(text: &str) -> Option<FrontBack> {
    let tokens: Vec<&str> = text
        .split(|c: char| !c.is_ascii_alphanumeric())
        .filter(|t| !t.is_empty())
        .collect();
    if tokens.contains(&"front") {
        Some(FrontBack::Front)
    } else if tokens.contains(&"back") || tokens.contains(&"rear") {
        Some(FrontBack::Back)
    } else {
        None
    }
}

fn classify(seam_id: &str, name: &str) -> Category {
    let hay = format!(
        "{} {}",
        seam_id.to_ascii_lowercase(),
        name.to_ascii_lowercase()
    )
    .replace('_', " ");
    let has = |word: &str| {
        hay.split(|c: char| !c.is_ascii_alphanumeric())
            .any(|t| t == word)
    };
    let side = side_token(&hay);
    if has("armhole") || has("armscye") {
        Category::Armhole(side)
    } else if has("cap") && (has("sleeve") || seam_id.contains("cap")) {
        Category::Cap(front_back_token(&hay))
    } else if has("underarm") {
        Category::Underarm(side)
    } else if has("shoulder") {
        Category::Shoulder(side)
    } else if has("outseam") {
        Category::Outseam(side)
    } else if has("inseam") {
        Category::Inseam(side)
    } else if has("side") {
        Category::Side(side)
    } else if has("hem")
        || has("waist")
        || has("neck")
        || has("neckline")
        || has("top")
        || has("bottom")
        || has("collar")
    {
        Category::OpenEdge
    } else if side.is_some() {
        Category::GenericSide(side)
    } else {
        Category::Other
    }
}

fn collect_seams(pattern: &Pattern) -> Vec<SeamInfo> {
    let mut infos = Vec::new();
    for piece in &pattern.pieces {
        let outline = piece.outline.flatten(0.5);
        let centroid = if outline.is_empty() {
            Vec2::zero()
        } else {
            polygon_centroid(&outline)
        };
        let _ = signed_area(&outline);
        for seam in &piece.seam_lines {
            let Some(points) = seam_polyline(piece, &seam.id) else {
                continue;
            };
            if points.len() < 2 {
                continue;
            }
            let start = *points.first().unwrap();
            let end = *points.last().unwrap();
            let length = polyline_length(&points);
            if !length.is_finite() || length <= 1e-6 {
                continue;
            }
            infos.push(SeamInfo {
                piece: piece.id.clone(),
                piece_name: piece.name.clone(),
                seam: seam.id.clone(),
                name: seam.name.clone(),
                length,
                category: classify(&seam.id, &seam.name),
                normalized_start: start - centroid,
                normalized_end: end - centroid,
            });
        }
    }
    infos
}

fn piece_side(piece_id: &str) -> Option<Side> {
    side_token(&piece_id.to_ascii_lowercase())
}

fn piece_is_front(piece_id: &str) -> Option<FrontBack> {
    front_back_token(&piece_id.to_ascii_lowercase())
}

fn physical_side(piece_id: &str, seam_side: Option<Side>) -> Option<Side> {
    // Back pattern pieces are placed in the same outline orientation as front pieces, so their
    // left and right edges map to the opposite physical side of the body.
    let side = seam_side?;
    match piece_is_front(piece_id) {
        Some(FrontBack::Back) => Some(match side {
            Side::Left => Side::Right,
            Side::Right => Side::Left,
        }),
        _ => Some(side),
    }
}

fn compatibility(a: &SeamInfo, b: &SeamInfo) -> Option<f64> {
    let different_piece = a.piece != b.piece;
    match (&a.category, &b.category) {
        (Category::Side(sa), Category::Side(sb))
        | (Category::Shoulder(sa), Category::Shoulder(sb)) => {
            if !different_piece {
                return None;
            }
            match (sa, sb) {
                (Some(left), Some(right)) if left != right => Some(2.0),
                (None, None) => Some(1.5),
                _ => None,
            }
        }
        (Category::GenericSide(sa), Category::GenericSide(sb)) => {
            if !different_piece {
                return None;
            }
            match (sa, sb) {
                (Some(left), Some(right)) if left != right => Some(1.7),
                (None, None) => Some(1.4),
                _ => None,
            }
        }
        (Category::Armhole(armhole_side), Category::Cap(cap_fb))
        | (Category::Cap(cap_fb), Category::Armhole(armhole_side)) => {
            if !different_piece {
                return None;
            }
            let (armhole, cap) = if matches!(a.category, Category::Armhole(_)) {
                (a, b)
            } else {
                (b, a)
            };
            let _ = armhole;
            let armhole_side = *armhole_side;
            let cap_fb = *cap_fb;
            let sleeve_piece = if matches!(a.category, Category::Cap(_)) {
                &a.piece
            } else {
                &b.piece
            };
            let body_piece = if matches!(a.category, Category::Armhole(_)) {
                &a.piece
            } else {
                &b.piece
            };
            let sleeve_side = piece_side(sleeve_piece)?;
            let body_physical = physical_side(body_piece, armhole_side)?;
            let body_fb = piece_is_front(body_piece);
            if sleeve_side != body_physical {
                return None;
            }
            if let (Some(expected), Some(actual)) = (body_fb, cap_fb) {
                if expected != actual {
                    return None;
                }
            }
            let _ = cap;
            Some(2.5)
        }
        (Category::Underarm(sa), Category::Underarm(sb)) => {
            if different_piece {
                return None;
            }
            match (sa, sb) {
                (Some(left), Some(right)) if left != right => Some(1.5),
                _ => None,
            }
        }
        (Category::Outseam(sa), Category::Outseam(sb)) => {
            // Each trouser leg piece wraps a full tube; sewing its own left and right seams
            // closes the tube along one line.
            if different_piece {
                return None;
            }
            match (sa, sb) {
                (Some(left), Some(right)) if left != right => Some(1.5),
                _ => None,
            }
        }
        (Category::Inseam(sa), Category::Inseam(sb)) => {
            if !different_piece {
                return None;
            }
            match (sa, sb) {
                (Some(left), Some(right)) if left != right => Some(1.0),
                _ => None,
            }
        }
        _ => None,
    }
}

fn reverse_for(a: &SeamInfo, b: &SeamInfo, swapped: bool) -> bool {
    // The armhole/cap pairing follows the sleeve side convention used by the avatar wrap:
    // right sleeves pair reversed, left sleeves pair direct.
    let armhole_cap = matches!(
        (&a.category, &b.category),
        (Category::Armhole(_), Category::Cap(_)) | (Category::Cap(_), Category::Armhole(_))
    );
    if armhole_cap {
        let sleeve = if matches!(a.category, Category::Cap(_)) {
            a
        } else {
            b
        };
        return matches!(piece_side(&sleeve.piece), Some(Side::Right));
    }
    match (&a.category, &b.category) {
        (Category::Side(Some(sa)), Category::Side(Some(sb)))
        | (Category::Shoulder(Some(sa)), Category::Shoulder(Some(sb)))
        | (Category::GenericSide(Some(sa)), Category::GenericSide(Some(sb)))
        | (Category::Underarm(Some(sa)), Category::Underarm(Some(sb)))
        | (Category::Outseam(Some(sa)), Category::Outseam(Some(sb))) => sa != sb,
        _ => {
            // Fall back to endpoints after centring each piece.
            let (a_start, a_end, b_start, b_end) = if swapped {
                (
                    b.normalized_start,
                    b.normalized_end,
                    a.normalized_start,
                    a.normalized_end,
                )
            } else {
                (
                    a.normalized_start,
                    a.normalized_end,
                    b.normalized_start,
                    b.normalized_end,
                )
            };
            let direct = a_start.distance(b_start) + a_end.distance(b_end);
            let reversed = a_start.distance(b_end) + a_end.distance(b_start);
            reversed < direct
        }
    }
}

fn seam_ref(info: &SeamInfo) -> SeamRef {
    SeamRef {
        piece: info.piece.clone(),
        seam: info.seam.clone(),
    }
}

fn diff_percent(la: f64, lb: f64) -> f64 {
    let longer = la.max(lb).max(1e-9);
    (la - lb) / longer * 100.0
}

fn sanitize_id(text: &str) -> String {
    text.chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() {
                c.to_ascii_lowercase()
            } else {
                '-'
            }
        })
        .collect::<String>()
        .split('-')
        .filter(|part| !part.is_empty())
        .collect::<Vec<_>>()
        .join("-")
}

/// Propose sewing relations for all seam lines in a pattern with a length-mismatch report.
pub fn propose_sewing(pattern: &Pattern) -> SewingPlan {
    propose_sewing_with_tolerance(pattern, DEFAULT_TOLERANCE_PERCENT)
}

/// Propose sewing relations with a custom length tolerance percentage.
pub fn propose_sewing_with_tolerance(pattern: &Pattern, tolerance_percent: f64) -> SewingPlan {
    let tolerance_percent = tolerance_percent.clamp(0.0, 100.0);
    let seams = collect_seams(pattern);
    let mut candidates: Vec<(f64, f64, usize, usize, bool)> = Vec::new();
    for i in 0..seams.len() {
        for j in (i + 1)..seams.len() {
            let Some(base) = compatibility(&seams[i], &seams[j]) else {
                continue;
            };
            let diff = diff_percent(seams[i].length, seams[j].length).abs();
            if diff > tolerance_percent {
                continue;
            }
            let score = base + (1.0 - diff / tolerance_percent.max(1.0));
            candidates.push((score, -diff, i, j, false));
        }
    }
    candidates.sort_by(|x, y| {
        y.0.partial_cmp(&x.0)
            .unwrap_or(std::cmp::Ordering::Equal)
            .then(y.1.partial_cmp(&x.1).unwrap_or(std::cmp::Ordering::Equal))
            .then(x.2.cmp(&y.2))
            .then(x.3.cmp(&y.3))
    });
    let mut used = vec![false; seams.len()];
    let mut pairs = Vec::new();
    let mut pair_indices: Vec<(usize, usize)> = Vec::new();
    for (_score, _diff, i, j, _) in candidates {
        if used[i] || used[j] {
            continue;
        }
        used[i] = true;
        used[j] = true;
        let swapped = matches!(seams[i].category, Category::Cap(_))
            && matches!(seams[j].category, Category::Armhole(_));
        let reverse_b = reverse_for(&seams[i], &seams[j], swapped);
        let (a, b) = (&seams[i], &seams[j]);
        let diff_mm = a.length - b.length;
        let pct = diff_percent(a.length, b.length);
        pairs.push(SewingProposal {
            id: format!(
                "sew-{}-{}-to-{}-{}",
                sanitize_id(&a.piece),
                sanitize_id(&a.seam),
                sanitize_id(&b.piece),
                sanitize_id(&b.seam)
            ),
            name: format!(
                "{} {}.{} to {}.{}",
                a.piece_name, a.piece, a.seam, b.piece, b.seam
            ),
            a: seam_ref(a),
            b: seam_ref(b),
            reverse_b,
            length_a_mm: a.length,
            length_b_mm: b.length,
            length_diff_mm: diff_mm,
            length_diff_percent: pct,
        });
        pair_indices.push((i, j));
    }

    // Mismatches: label-compatible seams left over whose lengths differ beyond tolerance.
    let mut mismatches = Vec::new();
    let mut consumed = used.clone();
    for i in 0..seams.len() {
        if consumed[i] || !seams[i].category.sewable() {
            continue;
        }
        let mut best: Option<(usize, f64)> = None;
        for j in 0..seams.len() {
            if i == j || consumed[j] || !seams[j].category.sewable() {
                continue;
            }
            if compatibility(&seams[i], &seams[j]).is_none() {
                continue;
            }
            let diff = diff_percent(seams[i].length, seams[j].length);
            if diff.abs() > tolerance_percent
                && best.is_none_or(|(_, existing)| diff.abs() < existing)
            {
                best = Some((j, diff.abs()));
            }
        }
        if let Some((j, _)) = best {
            consumed[i] = true;
            consumed[j] = true;
            let a = &seams[i];
            let b = &seams[j];
            let pct = diff_percent(a.length, b.length);
            mismatches.push(LengthMismatch {
                a: seam_ref(a),
                b: seam_ref(b),
                length_a_mm: a.length,
                length_b_mm: b.length,
                length_diff_mm: a.length - b.length,
                length_diff_percent: pct,
                note: format!(
                    "seams differ by {:.1} mm ({:+.1}%, tolerance {:.0}%); adjust length, ease, or seam before sewing",
                    a.length - b.length,
                    pct,
                    tolerance_percent
                ),
            });
        }
    }

    let mut unpaired = Vec::new();
    let mut open_edges = Vec::new();
    for (index, info) in seams.iter().enumerate() {
        if consumed[index] {
            continue;
        }
        let entry = UnpairedSeam {
            piece: info.piece.clone(),
            seam: info.seam.clone(),
            name: info.name.clone(),
            length_mm: info.length,
            category: info.category.label().to_owned(),
        };
        if info.category.sewable() {
            unpaired.push(entry);
        } else {
            open_edges.push(entry);
        }
    }
    pairs.sort_by(|a, b| a.id.cmp(&b.id));
    let _ = pair_indices;

    SewingPlan {
        tolerance_percent,
        pairs,
        mismatches,
        unpaired,
        open_edges,
    }
}

/// Apply a proposal to a pattern, adding sewing relations that are not already present.
/// Returns the number of relations added. Validates the resulting pattern.
pub fn apply_sewing_plan(pattern: &mut Pattern, plan: &SewingPlan) -> Result<usize> {
    let mut existing: BTreeSet<(String, String, String, String)> = BTreeSet::new();
    for relation in &pattern.sewing {
        existing.insert((
            relation.a.piece.clone(),
            relation.a.seam.clone(),
            relation.b.piece.clone(),
            relation.b.seam.clone(),
        ));
        existing.insert((
            relation.b.piece.clone(),
            relation.b.seam.clone(),
            relation.a.piece.clone(),
            relation.a.seam.clone(),
        ));
    }
    let mut added = 0usize;
    let mut used_ids: BTreeSet<String> = pattern.sewing.iter().map(|s| s.id.clone()).collect();
    for pair in &plan.pairs {
        let key = (
            pair.a.piece.clone(),
            pair.a.seam.clone(),
            pair.b.piece.clone(),
            pair.b.seam.clone(),
        );
        if existing.contains(&key) {
            continue;
        }
        let mut id = pair.id.clone();
        let mut suffix = 2usize;
        while used_ids.contains(&id) {
            id = format!("{}-{}", pair.id, suffix);
            suffix += 1;
        }
        let relation = SewingRelation {
            id: id.clone(),
            name: pair.name.clone(),
            a: pair.a.clone(),
            b: pair.b.clone(),
            reverse_b: pair.reverse_b,
            ease: None,
            stage: 0,
            start_step: None,
            release_step: None,
        };
        pattern.sewing.push(relation);
        if let Err(err) = pattern.validate() {
            pattern.sewing.pop();
            return Err(MuslinError::InvalidPattern(format!(
                "proposed sewing relation '{}' is invalid: {err}",
                pair.id
            )));
        }
        used_ids.insert(id);
        existing.insert(key);
        added += 1;
    }
    Ok(added)
}

/// Live seam-length check result for one sewing relation.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SeamLengthReport {
    /// Sewing relation identifier.
    pub id: String,
    /// Relation display name.
    pub name: String,
    /// First seam.
    pub a: SeamRef,
    /// Second seam.
    pub b: SeamRef,
    /// Length of seam A in millimetres.
    pub length_a_mm: f64,
    /// Length of seam B in millimetres.
    pub length_b_mm: f64,
    /// Signed difference (A minus B) in millimetres.
    pub diff_mm: f64,
    /// Signed difference as a percentage of the longer seam.
    pub diff_percent: f64,
    /// True when absolute difference exceeds the tolerance.
    pub over_tolerance: bool,
}

/// Live preview of one seam mapping before the sewing relation is added.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SeamMappingPreview {
    /// First seam reference.
    pub a: SeamRef,
    /// Second seam reference.
    pub b: SeamRef,
    /// Length of seam A in millimetres.
    pub length_a_mm: f64,
    /// Length of seam B in millimetres.
    pub length_b_mm: f64,
    /// Signed difference (A minus B) in millimetres.
    pub diff_mm: f64,
    /// Signed difference as a percentage of the longer seam.
    pub diff_percent: f64,
    /// Tolerance used for the warning, in percent.
    pub tolerance_percent: f64,
    /// True when the absolute difference is past the tolerance.
    pub over_tolerance: bool,
    /// Longer seam (`"a"` or `"b"`), the natural gathering side.
    pub longer_side: String,
    /// Warning or confirmation text shown before the relation is added.
    pub warning: String,
}

/// Measure both seams and warn about a length mismatch before the relation exists.
pub fn preview_seam_mapping(
    pattern: &Pattern,
    a: &SeamRef,
    b: &SeamRef,
    tolerance_percent: f64,
) -> crate::error::Result<SeamMappingPreview> {
    let length = |seam_ref: &SeamRef| -> crate::error::Result<f64> {
        let piece = pattern.piece(&seam_ref.piece).ok_or_else(|| {
            MuslinError::InvalidPattern(format!(
                "piece '{}' not found for seam '{}'",
                seam_ref.piece, seam_ref.seam
            ))
        })?;
        seam_length_mm(piece, &seam_ref.seam).ok_or_else(|| {
            MuslinError::InvalidPattern(format!(
                "piece '{}' has no seam line '{}'",
                seam_ref.piece, seam_ref.seam
            ))
        })
    };
    let length_a = length(a)?;
    let length_b = length(b)?;
    let tolerance = tolerance_percent.abs();
    let diff = length_a - length_b;
    let longer = length_a.abs().max(length_b.abs()).max(1e-9);
    let diff_percent = diff / longer * 100.0;
    let over_tolerance = diff.abs() / longer * 100.0 > tolerance;
    let longer_side = if diff >= 0.0 { "a" } else { "b" };
    let longer_name = if diff >= 0.0 { "A" } else { "B" };
    let warning = if over_tolerance {
        format!(
            "Seams differ by {:.1} mm ({:+.1}%, tolerance {:.0}%). Seam {} is longer; pick which side absorbs the difference (ease or gathering) before adding the relation.",
            diff.abs(),
            diff_percent,
            tolerance,
            longer_name
        )
    } else {
        format!(
            "Seams match within {:.0}% (A {:.1} mm, B {:.1} mm, difference {:.1} mm).",
            tolerance,
            length_a,
            length_b,
            diff.abs()
        )
    };
    Ok(SeamMappingPreview {
        a: a.clone(),
        b: b.clone(),
        length_a_mm: length_a,
        length_b_mm: length_b,
        diff_mm: diff,
        diff_percent,
        tolerance_percent: tolerance,
        over_tolerance,
        longer_side: longer_side.to_owned(),
        warning,
    })
}

/// Interactive seam mismatch report for all sewing relations in a pattern.
pub fn seam_length_report(pattern: &Pattern, tolerance_percent: f64) -> Vec<SeamLengthReport> {
    let tolerance = tolerance_percent.abs();
    pattern
        .sewing
        .iter()
        .map(|relation| {
            let length = |seam_ref: &SeamRef| -> Option<f64> {
                pattern
                    .pieces
                    .iter()
                    .find(|piece| piece.id == seam_ref.piece)
                    .and_then(|piece| seam_length_mm(piece, &seam_ref.seam))
            };
            let length_a = length(&relation.a).unwrap_or(0.0);
            let length_b = length(&relation.b).unwrap_or(0.0);
            let diff = length_a - length_b;
            let longer = length_a.abs().max(length_b.abs()).max(1e-9);
            let diff_percent = diff / longer * 100.0;
            SeamLengthReport {
                id: relation.id.clone(),
                name: relation.name.clone(),
                a: relation.a.clone(),
                b: relation.b.clone(),
                length_a_mm: length_a,
                length_b_mm: length_b,
                diff_mm: diff,
                diff_percent,
                over_tolerance: diff.abs() / longer * 100.0 > tolerance,
            }
        })
        .collect()
}

/// Return the seam geometry kind for a seam line, if it is a single cubic Bezier.
pub fn first_segment_kind(piece: &PatternPiece, seam_id: &str) -> Option<&'static str> {
    let seam = piece.seam(seam_id)?;
    let first = seam.segment_ids.first()?;
    let index = piece.outline.segment_index(first)?;
    match &piece.outline.segments[index].geometry {
        SegmentGeometry::Line { .. } => Some("line"),
        SegmentGeometry::Cubic { .. } => Some("cubic"),
    }
}
