//! Garment block library: bodice, sleeve, and skirt blocks in standard sizes.
//!
//! Blocks are ordinary pattern pieces with seams, grainline, and darts. Once inserted into a
//! pattern they are edited with the same tools as any other piece. Sizes are simplified
//! standard body measurements; the blocks are starting points for drafting, not graded
//! production patterns from a factory pattern set.

use crate::error::{MuslinError, Result};
use crate::math::Vec2;
use crate::pattern::{
    BezierPath, DartSpec, InternalLine, InternalLineKind, PathSegment, Pattern, PatternPiece,
    SeamLine, SegmentGeometry,
};
use serde::{Deserialize, Serialize};
use std::fmt;
use std::str::FromStr;

/// Kind of garment block.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BlockKind {
    /// Bodice front and back with neckline, armhole, shoulder, side seams, and waist darts.
    Bodice,
    /// One sleeve with a curved cap, underarm seams, and hem.
    Sleeve,
    /// Skirt front and back with side seams, waist darts, and hem.
    Skirt,
}

impl BlockKind {
    /// All block kinds in display order.
    pub const ALL: [BlockKind; 3] = [BlockKind::Bodice, BlockKind::Sleeve, BlockKind::Skirt];

    /// Identifier used in files, CLI, and MCP.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Bodice => "bodice",
            Self::Sleeve => "sleeve",
            Self::Skirt => "skirt",
        }
    }

    /// Human-readable name.
    pub fn label(self) -> &'static str {
        match self {
            Self::Bodice => "Bodice",
            Self::Sleeve => "Sleeve",
            Self::Skirt => "Skirt",
        }
    }

    /// One-line description shown in the editor and CLI.
    pub fn description(self) -> &'static str {
        match self {
            Self::Bodice => "Front and back body block with neckline, armhole, shoulder, side seams, and waist darts",
            Self::Sleeve => "Sleeve block with curved cap, underarm seams, hem, and grainline",
            Self::Skirt => "Front and back skirt block with side seams, waist darts, and hem",
        }
    }
}

impl fmt::Display for BlockKind {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

impl FromStr for BlockKind {
    type Err = MuslinError;

    fn from_str(value: &str) -> Result<Self> {
        match value.trim().to_ascii_lowercase().as_str() {
            "bodice" => Ok(Self::Bodice),
            "sleeve" | "sleeves" => Ok(Self::Sleeve),
            "skirt" => Ok(Self::Skirt),
            other => Err(MuslinError::InvalidPattern(format!(
                "unknown block kind '{other}' (expected 'bodice', 'sleeve' or 'skirt')"
            ))),
        }
    }
}

/// Standard block size label.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BlockSize {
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
}

impl BlockSize {
    /// All sizes from smallest to largest.
    pub const ALL: [BlockSize; 5] = [
        BlockSize::Xs,
        BlockSize::S,
        BlockSize::M,
        BlockSize::L,
        BlockSize::Xl,
    ];

    /// Identifier used in files, CLI, and MCP.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Xs => "xs",
            Self::S => "s",
            Self::M => "m",
            Self::L => "l",
            Self::Xl => "xl",
        }
    }

    /// Human-readable label.
    pub fn label(self) -> &'static str {
        match self {
            Self::Xs => "XS",
            Self::S => "S",
            Self::M => "M",
            Self::L => "L",
            Self::Xl => "XL",
        }
    }
}

impl fmt::Display for BlockSize {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

impl FromStr for BlockSize {
    type Err = MuslinError;

    fn from_str(value: &str) -> Result<Self> {
        match value.trim().to_ascii_lowercase().as_str() {
            "xs" | "x-small" | "xsmall" => Ok(Self::Xs),
            "s" | "small" => Ok(Self::S),
            "m" | "medium" => Ok(Self::M),
            "l" | "large" => Ok(Self::L),
            "xl" | "x-large" | "xlarge" => Ok(Self::Xl),
            other => Err(MuslinError::InvalidPattern(format!(
                "unknown block size '{other}' (expected 'xs', 's', 'm', 'l' or 'xl')"
            ))),
        }
    }
}

/// Body measurements that drive the block draft, in centimetres or millimetres.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct BlockMeasurements {
    /// Chest circumference in centimetres.
    pub chest_cm: f64,
    /// Waist circumference in centimetres.
    pub waist_cm: f64,
    /// Hip circumference in centimetres.
    pub hip_cm: f64,
    /// Bodice length from waist to shoulder in millimetres.
    pub bodice_length_mm: f64,
    /// Sleeve length from shoulder to hem in millimetres.
    pub sleeve_length_mm: f64,
    /// Skirt length from waist to hem in millimetres.
    pub skirt_length_mm: f64,
}

const SIZE_CHART: [(BlockMeasurements, &str); 5] = [
    (
        BlockMeasurements {
            chest_cm: 82.0,
            waist_cm: 64.0,
            hip_cm: 88.0,
            bodice_length_mm: 400.0,
            sleeve_length_mm: 555.0,
            skirt_length_mm: 560.0,
        },
        "XS",
    ),
    (
        BlockMeasurements {
            chest_cm: 88.0,
            waist_cm: 70.0,
            hip_cm: 94.0,
            bodice_length_mm: 410.0,
            sleeve_length_mm: 575.0,
            skirt_length_mm: 590.0,
        },
        "S",
    ),
    (
        BlockMeasurements {
            chest_cm: 94.0,
            waist_cm: 76.0,
            hip_cm: 100.0,
            bodice_length_mm: 420.0,
            sleeve_length_mm: 590.0,
            skirt_length_mm: 620.0,
        },
        "M",
    ),
    (
        BlockMeasurements {
            chest_cm: 102.0,
            waist_cm: 84.0,
            hip_cm: 108.0,
            bodice_length_mm: 430.0,
            sleeve_length_mm: 605.0,
            skirt_length_mm: 650.0,
        },
        "L",
    ),
    (
        BlockMeasurements {
            chest_cm: 110.0,
            waist_cm: 92.0,
            hip_cm: 116.0,
            bodice_length_mm: 440.0,
            sleeve_length_mm: 620.0,
            skirt_length_mm: 680.0,
        },
        "XL",
    ),
];

/// Measurements for one block size.
pub fn block_measurements(size: BlockSize) -> BlockMeasurements {
    match size {
        BlockSize::Xs => SIZE_CHART[0].0,
        BlockSize::S => SIZE_CHART[1].0,
        BlockSize::M => SIZE_CHART[2].0,
        BlockSize::L => SIZE_CHART[3].0,
        BlockSize::Xl => SIZE_CHART[4].0,
    }
}

/// One searchable row in the block library.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct BlockInfo {
    /// Block kind.
    pub kind: BlockKind,
    /// Size label.
    pub size: BlockSize,
    /// Display name.
    pub name: String,
    /// One-line description.
    pub description: &'static str,
    /// Piece identifiers created by this block (before an optional prefix).
    pub pieces: Vec<String>,
    /// Number of pieces.
    pub piece_count: usize,
    /// Bounding width of the drafted pieces in millimetres.
    pub width_mm: f64,
    /// Bounding height of the drafted pieces in millimetres.
    pub height_mm: f64,
    /// Measurements used to draft the block.
    pub measurements: BlockMeasurements,
}

fn block_info(kind: BlockKind, size: BlockSize) -> BlockInfo {
    let pieces = block_pieces(kind, size);
    let mut min_x = f64::INFINITY;
    let mut min_y = f64::INFINITY;
    let mut max_x = f64::NEG_INFINITY;
    let mut max_y = f64::NEG_INFINITY;
    let mut piece_ids = Vec::new();
    for piece in &pieces {
        piece_ids.push(piece.id.clone());
        for point in piece.outline.flatten(0.5) {
            min_x = min_x.min(point.x);
            max_x = max_x.max(point.x);
            min_y = min_y.min(point.y);
            max_y = max_y.max(point.y);
        }
    }
    BlockInfo {
        kind,
        size,
        name: format!("{} block · {}", kind.label(), size.label()),
        description: kind.description(),
        pieces: piece_ids,
        piece_count: pieces.len(),
        width_mm: max_x - min_x,
        height_mm: max_y - min_y,
        measurements: block_measurements(size),
    }
}

/// List blocks filtered by optional kind and size.
pub fn list_blocks(kind: Option<BlockKind>, size: Option<BlockSize>) -> Vec<BlockInfo> {
    let mut out = Vec::new();
    for candidate_kind in BlockKind::ALL {
        for candidate_size in BlockSize::ALL {
            if kind.is_some_and(|wanted| wanted != candidate_kind) {
                continue;
            }
            if size.is_some_and(|wanted| wanted != candidate_size) {
                continue;
            }
            out.push(block_info(candidate_kind, candidate_size));
        }
    }
    out
}

/// Information for one block kind and size.
pub fn get_block(kind: BlockKind, size: BlockSize) -> BlockInfo {
    block_info(kind, size)
}

fn segment(id: &str, geometry: SegmentGeometry) -> PathSegment {
    PathSegment {
        id: id.to_owned(),
        geometry,
    }
}

fn seam(id: &str, name: &str, segments: &[&str]) -> SeamLine {
    SeamLine {
        id: id.to_owned(),
        name: name.to_owned(),
        segment_ids: segments.iter().map(|s| (*s).to_owned()).collect(),
    }
}

fn line(to: Vec2) -> SegmentGeometry {
    SegmentGeometry::Line { to }
}

fn cubic(c1: Vec2, c2: Vec2, to: Vec2) -> SegmentGeometry {
    SegmentGeometry::Cubic { c1, c2, to }
}

fn dart_line(id: &str, name: &str, apex: Vec2, leg_a: Vec2, leg_b: Vec2) -> InternalLine {
    let mouth = leg_a.lerp(leg_b, 0.5);
    InternalLine {
        id: id.to_owned(),
        name: name.to_owned(),
        kind: InternalLineKind::Dart,
        path: BezierPath {
            start: mouth,
            segments: vec![segment("line", line(apex))],
            closed: false,
        },
        dart: Some(DartSpec { apex, leg_a, leg_b }),
    }
}

fn grainline(id: &str, x: f64, y0: f64, y1: f64) -> InternalLine {
    InternalLine {
        id: id.to_owned(),
        name: "Grain line".to_owned(),
        kind: InternalLineKind::Grainline,
        path: BezierPath {
            start: Vec2::new(x, y0),
            segments: vec![segment("line", line(Vec2::new(x, y1)))],
            closed: false,
        },
        dart: None,
    }
}

fn bodice_piece(id: &str, name: &str, w: f64, h: f64, front: bool) -> PatternPiece {
    let side_top = 0.62 * h;
    let shoulder_y = 0.88 * h;
    let neck_half = w * 0.16;
    let neck_xr = w * 0.5 + neck_half;
    let neck_xl = w * 0.5 - neck_half;
    let neck_shoulder_y = 0.90 * h;
    let neck_drop = if front { 0.80 * h } else { 0.85 * h };
    let armhole_inset = 0.06 * w;
    let outline = BezierPath {
        start: Vec2::new(0.0, 0.0),
        segments: vec![
            segment("hem", line(Vec2::new(w, 0.0))),
            segment("side_right", line(Vec2::new(w, side_top))),
            segment(
                "armhole_right",
                cubic(
                    Vec2::new(w, 0.75 * h),
                    Vec2::new(w - 4.0, 0.84 * h),
                    Vec2::new(w - armhole_inset, shoulder_y),
                ),
            ),
            segment("shoulder_right", line(Vec2::new(neck_xr, neck_shoulder_y))),
            segment(
                "neckline",
                cubic(
                    Vec2::new(w * 0.5 + neck_half * 0.55, neck_drop),
                    Vec2::new(w * 0.5 - neck_half * 0.55, neck_drop),
                    Vec2::new(neck_xl, neck_shoulder_y),
                ),
            ),
            segment("shoulder_left", line(Vec2::new(armhole_inset, shoulder_y))),
            segment(
                "armhole_left",
                cubic(
                    Vec2::new(4.0, 0.84 * h),
                    Vec2::new(0.0, 0.75 * h),
                    Vec2::new(0.0, side_top),
                ),
            ),
            segment("side_left", line(Vec2::new(0.0, 0.0))),
        ],
        closed: true,
    };
    let mut internal = Vec::new();
    let dart_xs: &[f64] = if front { &[0.30, 0.70] } else { &[0.32, 0.68] };
    for (index, fraction) in dart_xs.iter().enumerate() {
        let cx = fraction * w;
        let half = if front { 12.0 } else { 10.0 };
        internal.push(dart_line(
            &format!("waist_dart_{}", index + 1),
            &format!("Waist dart {}", index + 1),
            Vec2::new(cx, 0.56 * h),
            Vec2::new(cx - half, 0.02 * h),
            Vec2::new(cx + half, 0.02 * h),
        ));
    }
    internal.push(grainline("grainline", 0.5 * w, 0.15 * h, 0.45 * h));
    PatternPiece {
        id: id.to_owned(),
        name: name.to_owned(),
        layer: 0,
        outline,
        seam_lines: vec![
            seam("hem", "Hem", &["hem"]),
            seam("side_right", "Right side seam", &["side_right"]),
            seam("side_left", "Left side seam", &["side_left"]),
            seam("armhole_right", "Right armhole", &["armhole_right"]),
            seam("armhole_left", "Left armhole", &["armhole_left"]),
            seam("shoulder_right", "Right shoulder seam", &["shoulder_right"]),
            seam("shoulder_left", "Left shoulder seam", &["shoulder_left"]),
            seam("neckline", "Neckline", &["neckline"]),
        ],
        internal_lines: internal,
    }
}

fn bodice_pieces(size: BlockSize) -> Vec<PatternPiece> {
    let m = block_measurements(size);
    let w = m.chest_cm * 10.0 / 2.0 + 40.0;
    let h = m.bodice_length_mm;
    let mut front = bodice_piece("front", "Bodice front", w, h, true);
    let mut back = bodice_piece("back", "Bodice back", w, h, false);
    translate_piece(&mut front, 0.0, 0.0);
    translate_piece(&mut back, w, 0.0);
    vec![front, back]
}

fn sleeve_pieces(size: BlockSize) -> Vec<PatternPiece> {
    let m = block_measurements(size);
    let w = (m.chest_cm * 10.0 * 0.32).max(180.0);
    let h = m.sleeve_length_mm;
    let cap_h = (0.32 * h).max(90.0);
    let underarm_y = h - cap_h;
    let top = Vec2::new(w * 0.5, h);
    let right_underarm = Vec2::new(w, underarm_y);
    let left_underarm = Vec2::new(0.0, underarm_y);
    let outline = BezierPath {
        start: Vec2::new(0.0, 0.0),
        segments: vec![
            segment("hem", line(Vec2::new(w, 0.0))),
            segment("underarm_right", line(right_underarm)),
            segment(
                "cap_back",
                cubic(
                    Vec2::new(w, underarm_y + cap_h * 0.45),
                    Vec2::new(w * 0.78, h),
                    top,
                ),
            ),
            segment(
                "cap_front",
                cubic(
                    Vec2::new(w * 0.22, h),
                    Vec2::new(0.0, underarm_y + cap_h * 0.45),
                    left_underarm,
                ),
            ),
            segment("underarm_left", line(Vec2::new(0.0, 0.0))),
        ],
        closed: true,
    };
    vec![PatternPiece {
        id: "sleeve".to_owned(),
        name: "Sleeve".to_owned(),
        layer: 0,
        outline,
        seam_lines: vec![
            seam("hem", "Hem", &["hem"]),
            seam("underarm_left", "Left underarm seam", &["underarm_left"]),
            seam("underarm_right", "Right underarm seam", &["underarm_right"]),
            seam("cap_front", "Front sleeve cap", &["cap_front"]),
            seam("cap_back", "Back sleeve cap", &["cap_back"]),
        ],
        internal_lines: vec![grainline("grainline", 0.5 * w, 0.10 * h, 0.34 * h)],
    }]
}

fn skirt_piece(id: &str, name: &str, w_top: f64, w_bottom: f64, length: f64) -> PatternPiece {
    let left_top = (w_bottom - w_top).max(0.0) * 0.5;
    let right_top = w_bottom - left_top;
    let outline = BezierPath {
        start: Vec2::new(0.0, 0.0),
        segments: vec![
            segment("hem", line(Vec2::new(w_bottom, 0.0))),
            segment("side_right", line(Vec2::new(right_top, length))),
            segment("waist", line(Vec2::new(left_top, length))),
            segment("side_left", line(Vec2::new(0.0, 0.0))),
        ],
        closed: true,
    };
    let mut internal = Vec::new();
    for (index, fraction) in [0.32, 0.68].into_iter().enumerate() {
        let cx = w_top * fraction;
        let half = (w_top * 0.04).clamp(7.0, 12.0);
        internal.push(dart_line(
            &format!("waist_dart_{}", index + 1),
            &format!("Waist dart {}", index + 1),
            Vec2::new(left_top + cx, 0.44 * length),
            Vec2::new(left_top + cx - half, length - 4.0),
            Vec2::new(left_top + cx + half, length - 4.0),
        ));
    }
    internal.push(grainline(
        "grainline",
        w_bottom * 0.5,
        0.12 * length,
        0.40 * length,
    ));
    PatternPiece {
        id: id.to_owned(),
        name: name.to_owned(),
        layer: 0,
        outline,
        seam_lines: vec![
            seam("hem", "Hem", &["hem"]),
            seam("side_right", "Right side seam", &["side_right"]),
            seam("side_left", "Left side seam", &["side_left"]),
            seam("waist", "Waist seam", &["waist"]),
        ],
        internal_lines: internal,
    }
}

fn skirt_pieces(size: BlockSize) -> Vec<PatternPiece> {
    let m = block_measurements(size);
    let w_top = m.waist_cm * 10.0 / 2.0 + 16.0;
    let w_bottom = (m.hip_cm * 10.0 / 2.0 + 50.0).max(w_top);
    let length = m.skirt_length_mm;
    let mut front = skirt_piece("skirt_front", "Skirt front", w_top, w_bottom, length);
    let mut back = skirt_piece("skirt_back", "Skirt back", w_top, w_bottom, length);
    translate_piece(&mut front, 0.0, 0.0);
    translate_piece(&mut back, w_bottom, 0.0);
    vec![front, back]
}

/// Draft the pieces of a block at the origin, with front pieces left of back pieces where a
/// block has more than one piece.
pub fn block_pieces(kind: BlockKind, size: BlockSize) -> Vec<PatternPiece> {
    match kind {
        BlockKind::Bodice => bodice_pieces(size),
        BlockKind::Sleeve => sleeve_pieces(size),
        BlockKind::Skirt => skirt_pieces(size),
    }
}

/// Translate a piece, including internal lines and dart geometry.
pub fn translate_piece(piece: &mut PatternPiece, dx: f64, dy: f64) {
    let shift = |point: Vec2| Vec2::new(point.x + dx, point.y + dy);
    let shift_path = |path: &mut BezierPath| {
        path.start = shift(path.start);
        for segment in &mut path.segments {
            segment.geometry = match &segment.geometry {
                SegmentGeometry::Line { to } => SegmentGeometry::Line { to: shift(*to) },
                SegmentGeometry::Cubic { c1, c2, to } => SegmentGeometry::Cubic {
                    c1: shift(*c1),
                    c2: shift(*c2),
                    to: shift(*to),
                },
            };
        }
    };
    shift_path(&mut piece.outline);
    for line in &mut piece.internal_lines {
        shift_path(&mut line.path);
        if let Some(dart) = &mut line.dart {
            dart.apex = shift(dart.apex);
            dart.leg_a = shift(dart.leg_a);
            dart.leg_b = shift(dart.leg_b);
        }
    }
}

/// Insert a block into a pattern as normal pieces. Returns the new piece identifiers.
///
/// `prefix` overrides the piece identifier prefix; it defaults to the block kind
/// (`bodice_front`, `sleeve`, `skirt_front`, and so on). `x_mm` and `y_mm` place the block in
/// pattern space. On failure the pattern is unchanged.
pub fn insert_block(
    pattern: &mut Pattern,
    kind: BlockKind,
    size: BlockSize,
    x_mm: f64,
    y_mm: f64,
    prefix: Option<&str>,
) -> Result<Vec<String>> {
    if !x_mm.is_finite() || !y_mm.is_finite() {
        return Err(MuslinError::InvalidPattern(
            "block x_mm and y_mm must be finite numbers".to_owned(),
        ));
    }
    let prefix = prefix.unwrap_or_else(|| kind.as_str());
    if prefix.trim().is_empty() {
        return Err(MuslinError::InvalidPattern(
            "block prefix must not be empty".to_owned(),
        ));
    }
    let mut pieces = block_pieces(kind, size);
    let mut ids = Vec::with_capacity(pieces.len());
    for piece in &mut pieces {
        let id = match kind {
            BlockKind::Bodice => format!("{prefix}_{}", piece.id),
            BlockKind::Sleeve => {
                if prefix == "sleeve" {
                    "sleeve".to_owned()
                } else {
                    format!("{prefix}_sleeve")
                }
            }
            BlockKind::Skirt => {
                if prefix == "skirt" {
                    piece.id.clone()
                } else {
                    piece.id.replacen("skirt", prefix, 1)
                }
            }
        };
        if pattern.pieces.iter().any(|existing| existing.id == id) {
            return Err(MuslinError::InvalidPattern(format!(
                "a piece with id '{id}' already exists"
            )));
        }
        piece.id = id.clone();
        ids.push(id);
    }
    translate_pieces(&mut pieces, x_mm, y_mm);
    let previous = pattern.pieces.len();
    pattern.pieces.extend(pieces);
    if let Err(err) = pattern.validate() {
        pattern.pieces.truncate(previous);
        return Err(err);
    }
    Ok(ids)
}

fn translate_pieces(pieces: &mut [PatternPiece], dx: f64, dy: f64) {
    for piece in pieces {
        translate_piece(piece, dx, dy);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pattern::Pattern;
    use crate::templates::{create_pattern, TemplateKind};

    #[test]
    fn library_lists_every_kind_and_size() {
        let all = list_blocks(None, None);
        assert_eq!(all.len(), 15);
        let bodice = list_blocks(Some(BlockKind::Bodice), Some(BlockSize::M));
        assert_eq!(bodice.len(), 1);
        assert_eq!(bodice[0].pieces.len(), 2);
        assert!(bodice[0].measurements.chest_cm > 90.0);
        let sleeve = list_blocks(Some(BlockKind::Sleeve), None);
        assert_eq!(sleeve.len(), 5);
        assert_eq!(sleeve[0].piece_count, 1);
    }

    #[test]
    fn every_block_is_valid_and_sized_in_order() {
        for kind in BlockKind::ALL {
            let mut last_height = 0.0;
            for size in BlockSize::ALL {
                let pieces = block_pieces(kind, size);
                assert!(!pieces.is_empty());
                let mut pattern = create_pattern(TemplateKind::Panel, None);
                pattern.pieces = pieces;
                pattern.pins.clear();
                pattern
                    .validate()
                    .unwrap_or_else(|err| panic!("{kind:?} {size:?}: {err}"));
                let info = get_block(kind, size);
                assert!(info.height_mm > last_height, "{kind:?} {size:?}");
                last_height = info.height_mm;
            }
        }
    }

    #[test]
    fn insert_block_adds_editable_pieces_and_rejects_duplicates() {
        let mut pattern = Pattern {
            schema_version: crate::pattern::SCHEMA_VERSION,
            name: "Block test".to_owned(),
            units: crate::pattern::UNITS_MM.to_owned(),
            pieces: Vec::new(),
            sewing: Vec::new(),
            pins: Vec::new(),
            tacks: Vec::new(),
            pleats: Vec::new(),
            trims: Vec::new(),
        };
        let ids = insert_block(
            &mut pattern,
            BlockKind::Bodice,
            BlockSize::M,
            10.0,
            20.0,
            None,
        )
        .unwrap();
        assert_eq!(ids, vec!["bodice_front", "bodice_back"]);
        pattern.validate().unwrap();
        let err = insert_block(
            &mut pattern,
            BlockKind::Bodice,
            BlockSize::M,
            0.0,
            0.0,
            None,
        )
        .unwrap_err()
        .to_string();
        assert!(err.contains("already exists"), "{err}");
        // Inserted pieces are normal pieces: rename and edit their outline points.
        crate::edit::rename_piece(&mut pattern, "bodice_front", "Coat front").unwrap();
        assert_eq!(pattern.piece("bodice_front").unwrap().name, "Coat front");
    }
}
