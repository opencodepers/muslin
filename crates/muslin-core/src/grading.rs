//! Pattern grading: standard size table and per-size grading rules.
//!
//! The table holds one real body measurement row per size (XS, S, M, L, XL, XXL) with bust,
//! waist, hip, shoulder, and back length. A grading rule scales a base pattern from one size
//! to another proportionally: X coordinates scale by the bust ratio and Y coordinates scale by
//! the back-length ratio about each piece's outline bounding-box centre. Darts, internal lines,
//! pleats, tacks, pins, trims, and buttonholes move and scale with their piece. This is
//! proportional grading, not a factory rule book with separate per-point grade increments.
//!
//! [`grade_pattern`] makes one graded pattern for a target size. [`grade_nest`] lays one copy
//! per size side by side for the graded nest shown in the editor and exported as SVG/DXF.

use crate::error::{MuslinError, Result};
use crate::math::Vec2;
use crate::pattern::{BezierPath, DartSpec, Pattern, PinTarget, SegmentGeometry, TackTarget};
use serde::{Deserialize, Serialize};
use std::fmt;
use std::str::FromStr;

/// Standard garment size label, from smallest (XS) to largest (XXL).
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum GradeSize {
    /// Extra small.
    Xs,
    /// Small.
    S,
    /// Medium.
    M,
    /// Large.
    L,
    /// Extra large.
    Xl,
    /// Double extra large.
    Xxl,
}

impl GradeSize {
    /// All sizes from smallest to largest.
    pub const ALL: [GradeSize; 6] = [
        GradeSize::Xs,
        GradeSize::S,
        GradeSize::M,
        GradeSize::L,
        GradeSize::Xl,
        GradeSize::Xxl,
    ];

    /// Identifier used in files, CLI, and MCP.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Xs => "xs",
            Self::S => "s",
            Self::M => "m",
            Self::L => "l",
            Self::Xl => "xl",
            Self::Xxl => "xxl",
        }
    }

    /// Human-readable size label.
    pub fn label(self) -> &'static str {
        match self {
            Self::Xs => "XS",
            Self::S => "S",
            Self::M => "M",
            Self::L => "L",
            Self::Xl => "XL",
            Self::Xxl => "XXL",
        }
    }
}

impl fmt::Display for GradeSize {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

impl FromStr for GradeSize {
    type Err = MuslinError;

    fn from_str(value: &str) -> Result<Self> {
        match value
            .trim()
            .to_ascii_lowercase()
            .replace(['-', '_'], "")
            .as_str()
        {
            "xs" | "xsmall" => Ok(Self::Xs),
            "s" | "small" => Ok(Self::S),
            "m" | "medium" => Ok(Self::M),
            "l" | "large" => Ok(Self::L),
            "xl" | "xlarge" => Ok(Self::Xl),
            "xxl" | "2xl" | "xxlarge" => Ok(Self::Xxl),
            other => Err(MuslinError::InvalidPattern(format!(
                "unknown grade size '{other}' (expected xs, s, m, l, xl or xxl)"
            ))),
        }
    }
}

/// Body measurements for one size, in centimetres.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct GradeMeasurements {
    /// Bust circumference in centimetres.
    pub bust_cm: f64,
    /// Waist circumference in centimetres.
    pub waist_cm: f64,
    /// Hip circumference in centimetres.
    pub hip_cm: f64,
    /// Shoulder width in centimetres.
    pub shoulder_cm: f64,
    /// Back length from shoulder to waist in centimetres.
    pub back_length_cm: f64,
}

const SIZE_TABLE: [(GradeSize, GradeMeasurements); 6] = [
    (
        GradeSize::Xs,
        GradeMeasurements {
            bust_cm: 82.0,
            waist_cm: 64.0,
            hip_cm: 88.0,
            shoulder_cm: 38.0,
            back_length_cm: 39.0,
        },
    ),
    (
        GradeSize::S,
        GradeMeasurements {
            bust_cm: 88.0,
            waist_cm: 70.0,
            hip_cm: 94.0,
            shoulder_cm: 39.5,
            back_length_cm: 40.0,
        },
    ),
    (
        GradeSize::M,
        GradeMeasurements {
            bust_cm: 94.0,
            waist_cm: 76.0,
            hip_cm: 100.0,
            shoulder_cm: 41.0,
            back_length_cm: 41.0,
        },
    ),
    (
        GradeSize::L,
        GradeMeasurements {
            bust_cm: 102.0,
            waist_cm: 84.0,
            hip_cm: 108.0,
            shoulder_cm: 43.0,
            back_length_cm: 42.0,
        },
    ),
    (
        GradeSize::Xl,
        GradeMeasurements {
            bust_cm: 110.0,
            waist_cm: 92.0,
            hip_cm: 116.0,
            shoulder_cm: 45.0,
            back_length_cm: 43.0,
        },
    ),
    (
        GradeSize::Xxl,
        GradeMeasurements {
            bust_cm: 118.0,
            waist_cm: 100.0,
            hip_cm: 124.0,
            shoulder_cm: 47.0,
            back_length_cm: 44.0,
        },
    ),
];

/// Measurements for one size from the built-in table.
pub fn measurements_for(size: GradeSize) -> GradeMeasurements {
    SIZE_TABLE
        .iter()
        .find(|(candidate, _)| *candidate == size)
        .map(|(_, measurements)| *measurements)
        .expect("every GradeSize has a measurement row")
}

/// One row of the size table, ready for display and JSON output.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SizeMeasurementRow {
    /// Size enum value.
    pub size: GradeSize,
    /// Size label (XS..XXL).
    pub label: String,
    /// Bust circumference in centimetres.
    pub bust_cm: f64,
    /// Waist circumference in centimetres.
    pub waist_cm: f64,
    /// Hip circumference in centimetres.
    pub hip_cm: f64,
    /// Shoulder width in centimetres.
    pub shoulder_cm: f64,
    /// Back length in centimetres.
    pub back_length_cm: f64,
}

/// The full size table in display order (XS, S, M, L, XL, XXL).
pub fn measurement_table() -> Vec<SizeMeasurementRow> {
    SIZE_TABLE
        .iter()
        .map(|(size, m)| SizeMeasurementRow {
            size: *size,
            label: size.label().to_owned(),
            bust_cm: m.bust_cm,
            waist_cm: m.waist_cm,
            hip_cm: m.hip_cm,
            shoulder_cm: m.shoulder_cm,
            back_length_cm: m.back_length_cm,
        })
        .collect()
}

/// Per-size grading rule from a base size to a target size.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct GradingRule {
    /// Base size the rule grades from.
    pub from: GradeSize,
    /// Target size the rule grades to.
    pub to: GradeSize,
    /// Bust difference (target minus base), in centimetres.
    pub bust_delta_cm: f64,
    /// Waist difference (target minus base), in centimetres.
    pub waist_delta_cm: f64,
    /// Hip difference (target minus base), in centimetres.
    pub hip_delta_cm: f64,
    /// Shoulder difference (target minus base), in centimetres.
    pub shoulder_delta_cm: f64,
    /// Back-length difference (target minus base), in centimetres.
    pub back_length_delta_cm: f64,
    /// X scale factor applied about each piece's bounding-box centre (bust ratio).
    pub scale_x: f64,
    /// Y scale factor applied about each piece's bounding-box centre (back-length ratio).
    pub scale_y: f64,
}

/// Build the grading rule from `base` to `target`.
pub fn grading_rule(base: GradeSize, target: GradeSize) -> Result<GradingRule> {
    let from = measurements_for(base);
    let to = measurements_for(target);
    if !from.bust_cm.is_finite()
        || from.bust_cm <= 0.0
        || !from.back_length_cm.is_finite()
        || from.back_length_cm <= 0.0
    {
        return Err(MuslinError::InvalidPattern(
            "grading base size has invalid measurements".to_owned(),
        ));
    }
    Ok(GradingRule {
        from: base,
        to: target,
        bust_delta_cm: to.bust_cm - from.bust_cm,
        waist_delta_cm: to.waist_cm - from.waist_cm,
        hip_delta_cm: to.hip_cm - from.hip_cm,
        shoulder_delta_cm: to.shoulder_cm - from.shoulder_cm,
        back_length_delta_cm: to.back_length_cm - from.back_length_cm,
        scale_x: to.bust_cm / from.bust_cm,
        scale_y: to.back_length_cm / from.back_length_cm,
    })
}

/// Grading rules from `base` to every size in display order (XS..XXL).
pub fn grading_rules(base: GradeSize) -> Vec<GradingRule> {
    GradeSize::ALL
        .iter()
        .map(|target| grading_rule(base, *target).expect("built-in size table is valid"))
        .collect()
}

fn transform_path(path: &mut BezierPath, center: Vec2, scale_x: f64, scale_y: f64) {
    transform_point(&mut path.start, center, scale_x, scale_y);
    for segment in &mut path.segments {
        match &mut segment.geometry {
            SegmentGeometry::Line { to } => transform_point(to, center, scale_x, scale_y),
            SegmentGeometry::Cubic { c1, c2, to } => {
                transform_point(c1, center, scale_x, scale_y);
                transform_point(c2, center, scale_x, scale_y);
                transform_point(to, center, scale_x, scale_y);
            }
        }
    }
}

fn transform_point(point: &mut Vec2, center: Vec2, scale_x: f64, scale_y: f64) {
    point.x = center.x + (point.x - center.x) * scale_x;
    point.y = center.y + (point.y - center.y) * scale_y;
}

fn transform_dart(dart: &mut DartSpec, center: Vec2, scale_x: f64, scale_y: f64) {
    transform_point(&mut dart.apex, center, scale_x, scale_y);
    transform_point(&mut dart.leg_a, center, scale_x, scale_y);
    transform_point(&mut dart.leg_b, center, scale_x, scale_y);
}

fn piece_centers(pattern: &Pattern) -> Vec<Vec2> {
    pattern
        .pieces
        .iter()
        .map(|piece| {
            let mut min_x = f64::INFINITY;
            let mut min_y = f64::INFINITY;
            let mut max_x = f64::NEG_INFINITY;
            let mut max_y = f64::NEG_INFINITY;
            for point in piece.outline.flatten(0.5) {
                min_x = min_x.min(point.x);
                max_x = max_x.max(point.x);
                min_y = min_y.min(point.y);
                max_y = max_y.max(point.y);
            }
            if !min_x.is_finite() || !max_x.is_finite() || !min_y.is_finite() || !max_y.is_finite()
            {
                return Vec2::zero();
            }
            Vec2::new((min_x + max_x) * 0.5, (min_y + max_y) * 0.5)
        })
        .collect()
}

fn center_of(piece_ids: &[String], centers: &[Vec2], piece_id: &str) -> Vec2 {
    piece_ids
        .iter()
        .position(|id| id == piece_id)
        .and_then(|index| centers.get(index).copied())
        .unwrap_or_else(Vec2::zero)
}

/// Apply a grading rule to every piece and attached entity of `pattern` in place.
pub fn grade_in_place(pattern: &mut Pattern, rule: &GradingRule) -> Result<()> {
    if !rule.scale_x.is_finite()
        || rule.scale_x <= 0.0
        || !rule.scale_y.is_finite()
        || rule.scale_y <= 0.0
    {
        return Err(MuslinError::InvalidPattern(
            "grading scale factors must be finite and positive".to_owned(),
        ));
    }
    let scale_x = rule.scale_x;
    let scale_y = rule.scale_y;
    if scale_x == 1.0 && scale_y == 1.0 {
        return Ok(());
    }
    let centers = piece_centers(pattern);
    let piece_ids: Vec<String> = pattern
        .pieces
        .iter()
        .map(|piece| piece.id.clone())
        .collect();

    for (index, piece) in pattern.pieces.iter_mut().enumerate() {
        let center = centers.get(index).copied().unwrap_or_else(Vec2::zero);
        transform_path(&mut piece.outline, center, scale_x, scale_y);
        for line in &mut piece.internal_lines {
            transform_path(&mut line.path, center, scale_x, scale_y);
            if let Some(dart) = &mut line.dart {
                transform_dart(dart, center, scale_x, scale_y);
            }
        }
    }

    for pin in &mut pattern.pins {
        if let PinTarget::Point { at } = &mut pin.target {
            let center = center_of(&piece_ids, &centers, &pin.piece);
            transform_point(at, center, scale_x, scale_y);
        }
    }

    for tack in &mut pattern.tacks {
        let center_a = center_of(&piece_ids, &centers, &tack.piece_a);
        transform_point(&mut tack.at_a, center_a, scale_x, scale_y);
        match &mut tack.target {
            TackTarget::Point { piece, at } => {
                let center = center_of(&piece_ids, &centers, piece);
                transform_point(at, center, scale_x, scale_y);
            }
            TackTarget::Line { piece, start, end } => {
                let center = center_of(&piece_ids, &centers, piece);
                transform_point(start, center, scale_x, scale_y);
                transform_point(end, center, scale_x, scale_y);
            }
            // An edge or seam target belongs to a piece and scales with that piece.
            TackTarget::Edge { .. } => {}
        }
    }

    for pleat in &mut pattern.pleats {
        let center = center_of(&piece_ids, &centers, &pleat.piece);
        transform_point(&mut pleat.start, center, scale_x, scale_y);
        transform_point(&mut pleat.end, center, scale_x, scale_y);
        pleat.width_mm *= scale_x;
        pleat.depth_mm *= scale_y;
    }

    let mean_scale = (scale_x * scale_y).sqrt();
    for trim in &mut pattern.trims {
        trim.spacing_mm *= mean_scale;
        trim.size_mm *= mean_scale;
        trim.offset_mm *= mean_scale;
        trim.start_mm *= scale_x;
    }

    for hole in &mut pattern.buttonholes {
        let center = center_of(&piece_ids, &centers, &hole.piece);
        transform_point(&mut hole.at, center, scale_x, scale_y);
        hole.length_mm *= scale_x;
    }

    Ok(())
}

/// Grade a pattern from `base` size to `target` size and return a validated copy.
///
/// The base pattern is not changed. Base and target equal returns a validated clone.
pub fn grade_pattern(pattern: &Pattern, base: GradeSize, target: GradeSize) -> Result<Pattern> {
    pattern.validate()?;
    if base == target {
        return Ok(pattern.clone());
    }
    let rule = grading_rule(base, target)?;
    let mut graded = pattern.clone();
    grade_in_place(&mut graded, &rule)?;
    graded.validate()?;
    Ok(graded)
}

fn translate_pattern_in_place(pattern: &mut Pattern, dx: f64, dy: f64) {
    for piece in &mut pattern.pieces {
        let translate_path = |path: &mut BezierPath| {
            path.start.x += dx;
            path.start.y += dy;
            for segment in &mut path.segments {
                match &mut segment.geometry {
                    SegmentGeometry::Line { to } => {
                        to.x += dx;
                        to.y += dy;
                    }
                    SegmentGeometry::Cubic { c1, c2, to } => {
                        c1.x += dx;
                        c1.y += dy;
                        c2.x += dx;
                        c2.y += dy;
                        to.x += dx;
                        to.y += dy;
                    }
                }
            }
        };
        translate_path(&mut piece.outline);
        for line in &mut piece.internal_lines {
            translate_path(&mut line.path);
            if let Some(dart) = &mut line.dart {
                for point in [&mut dart.apex, &mut dart.leg_a, &mut dart.leg_b] {
                    point.x += dx;
                    point.y += dy;
                }
            }
        }
    }
    for pin in &mut pattern.pins {
        if let PinTarget::Point { at } = &mut pin.target {
            at.x += dx;
            at.y += dy;
        }
    }
    for tack in &mut pattern.tacks {
        tack.at_a.x += dx;
        tack.at_a.y += dy;
        match &mut tack.target {
            TackTarget::Point { at, .. } => {
                at.x += dx;
                at.y += dy;
            }
            TackTarget::Line { start, end, .. } => {
                start.x += dx;
                start.y += dy;
                end.x += dx;
                end.y += dy;
            }
            // An edge or seam target moves with its piece through its id.
            TackTarget::Edge { .. } => {}
        }
    }
    for pleat in &mut pattern.pleats {
        pleat.start.x += dx;
        pleat.start.y += dy;
        pleat.end.x += dx;
        pleat.end.y += dy;
    }
    for hole in &mut pattern.buttonholes {
        hole.at.x += dx;
        hole.at.y += dy;
    }
}

fn pattern_bounds_x(pattern: &Pattern) -> (f64, f64) {
    let mut min_x = f64::INFINITY;
    let mut max_x = f64::NEG_INFINITY;
    for piece in &pattern.pieces {
        for point in piece.outline.flatten(0.5) {
            min_x = min_x.min(point.x);
            max_x = max_x.max(point.x);
        }
    }
    if !min_x.is_finite() || !max_x.is_finite() {
        (0.0, 0.0)
    } else {
        (min_x, max_x)
    }
}

/// Grade one copy per size and lay the copies side by side along X as a graded nest.
///
/// Piece ids become `{id}@{size}`, and sewing relations, pins, tacks, pleats, trims, and
/// buttonholes are duplicated per size with `@{size}` suffixes and remapped piece references.
/// Each copy starts at the previous copy's right edge plus `spacing_mm`.
pub fn grade_nest(
    pattern: &Pattern,
    base: GradeSize,
    sizes: &[GradeSize],
    spacing_mm: f64,
) -> Result<Pattern> {
    pattern.validate()?;
    if !spacing_mm.is_finite() || spacing_mm < 0.0 {
        return Err(MuslinError::InvalidPattern(
            "grading nest spacing must be finite and non-negative".to_owned(),
        ));
    }
    if sizes.is_empty() {
        return Err(MuslinError::InvalidPattern(
            "grading nest needs at least one size".to_owned(),
        ));
    }
    let mut first = true;
    let mut out: Option<Pattern> = None;
    let mut cursor = 0.0f64;
    for size in sizes {
        let rule = grading_rule(base, *size)?;
        let mut copy = pattern.clone();
        grade_in_place(&mut copy, &rule)?;
        let suffix = format!("@{}", size.as_str());
        let (min_x, max_x) = pattern_bounds_x(&copy);
        let dx = cursor - min_x;
        translate_pattern_in_place(&mut copy, dx, 0.0);
        cursor += (max_x - min_x) + spacing_mm;

        for piece in &mut copy.pieces {
            piece.id = format!("{}{suffix}", piece.id);
            piece.name = format!("{} [{}]", piece.name, size.label());
        }
        for relation in &mut copy.sewing {
            relation.id = format!("{}{suffix}", relation.id);
            relation.name = format!("{} [{}]", relation.name, size.label());
            relation.a.piece = format!("{}{suffix}", relation.a.piece);
            relation.b.piece = format!("{}{suffix}", relation.b.piece);
        }
        for pin in &mut copy.pins {
            pin.id = format!("{}{suffix}", pin.id);
            pin.piece = format!("{}{suffix}", pin.piece);
        }
        for tack in &mut copy.tacks {
            tack.id = format!("{}{suffix}", tack.id);
            tack.name = format!("{} [{}]", tack.name, size.label());
            tack.piece_a = format!("{}{suffix}", tack.piece_a);
            match &mut tack.target {
                TackTarget::Point { piece, .. }
                | TackTarget::Line { piece, .. }
                | TackTarget::Edge { piece, .. } => {
                    *piece = format!("{}{suffix}", piece);
                }
            }
        }
        for pleat in &mut copy.pleats {
            pleat.id = format!("{}{suffix}", pleat.id);
            pleat.name = format!("{} [{}]", pleat.name, size.label());
            pleat.piece = format!("{}{suffix}", pleat.piece);
        }
        for trim in &mut copy.trims {
            trim.id = format!("{}{suffix}", trim.id);
            trim.name = format!("{} [{}]", trim.name, size.label());
            trim.piece = format!("{}{suffix}", trim.piece);
            if let Some(hole) = &mut trim.buttonhole {
                *hole = format!("{hole}{suffix}");
            }
        }
        for hole in &mut copy.buttonholes {
            hole.id = format!("{}{suffix}", hole.id);
            hole.name = format!("{} [{}]", hole.name, size.label());
            hole.piece = format!("{}{suffix}", hole.piece);
        }
        copy.validate()?;

        if first {
            copy.name = format!("{} graded nest", pattern.name);
            out = Some(copy);
            first = false;
        } else if let Some(nest) = &mut out {
            nest.pieces.extend(copy.pieces);
            nest.sewing.extend(copy.sewing);
            nest.pins.extend(copy.pins);
            nest.tacks.extend(copy.tacks);
            nest.pleats.extend(copy.pleats);
            nest.trims.extend(copy.trims);
            nest.buttonholes.extend(copy.buttonholes);
        }
    }
    let nest = out.expect("non-empty sizes produce a nest");
    nest.validate()?;
    Ok(nest)
}
