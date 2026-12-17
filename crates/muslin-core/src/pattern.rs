//! Pattern data model: pieces, Bezier outlines, seam lines, internal lines, sewing, and pins.
//!
//! Pattern coordinates are in millimetres. The `.muslin` file is pretty-printed JSON with a
//! `schema_version` so future releases can migrate older files.

use crate::error::{MuslinError, Result};
use crate::geom2d::{clean_ring, is_simple_polygon, polygon_area, signed_area};
use crate::math::Vec2;
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;
use std::fs;
use std::path::Path;

/// Version of the `.muslin` pattern file schema.
pub const SCHEMA_VERSION: u32 = 1;
/// The only supported pattern unit in v0.1.0.
pub const UNITS_MM: &str = "mm";

fn default_units() -> String {
    UNITS_MM.to_owned()
}

/// A complete pattern project: pieces, seam lines, internal lines, sewing relations, and pins.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Pattern {
    /// File schema version. Must be [`SCHEMA_VERSION`].
    pub schema_version: u32,
    /// Human-readable pattern name.
    pub name: String,
    /// Length unit. Must be `"mm"` in v0.1.0.
    #[serde(default = "default_units")]
    pub units: String,
    /// Pattern pieces.
    pub pieces: Vec<PatternPiece>,
    /// Sewing relations between seam lines.
    #[serde(default)]
    pub sewing: Vec<SewingRelation>,
    /// Pin groups that hold cloth particles in place during simulation.
    #[serde(default)]
    pub pins: Vec<PinGroup>,
    /// Tacks that pin a point on one piece to a point or line on another piece.
    #[serde(default)]
    pub tacks: Vec<Tack>,
    /// Pleat fold lines that shape the cloth along a line.
    #[serde(default)]
    pub pleats: Vec<Pleat>,
}

/// A single pattern piece with a closed Bezier outline.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PatternPiece {
    /// Stable identifier, unique in the pattern.
    pub id: String,
    /// Display name.
    pub name: String,
    /// Layer order used by cloth collision. Higher numbers sit outside lower numbers.
    #[serde(default)]
    pub layer: i32,
    /// Closed outline, made of line and cubic Bezier segments.
    pub outline: BezierPath,
    /// Named chains of outline segments used as sewing edges.
    #[serde(default)]
    pub seam_lines: Vec<SeamLine>,
    /// Internal guide, dart, or grain lines. These do not affect the cloth mesh in v0.1.0.
    #[serde(default)]
    pub internal_lines: Vec<InternalLine>,
}

/// A path made of straight and cubic Bezier segments.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct BezierPath {
    /// Start point in pattern millimetres.
    pub start: Vec2,
    /// Ordered segments. Each segment starts at the previous segment's end.
    pub segments: Vec<PathSegment>,
    /// Closed paths must end at `start`.
    #[serde(default)]
    pub closed: bool,
}

/// One segment of a [`BezierPath`], with a stable identifier.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct PathSegment {
    /// Identifier, unique inside the path. Seam lines reference these identifiers.
    pub id: String,
    /// Geometry of the segment.
    #[serde(flatten)]
    pub geometry: SegmentGeometry,
}

/// Geometry of a path segment.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum SegmentGeometry {
    /// Straight line to `to`.
    Line {
        /// End point.
        to: Vec2,
    },
    /// Cubic Bezier curve with control points `c1` and `c2`, ending at `to`.
    Cubic {
        /// First control point.
        c1: Vec2,
        /// Second control point.
        c2: Vec2,
        /// End point.
        to: Vec2,
    },
}

impl SegmentGeometry {
    /// End point of the segment.
    pub fn to(&self) -> Vec2 {
        match self {
            Self::Line { to } | Self::Cubic { to, .. } => *to,
        }
    }

    /// True when every coordinate is finite.
    pub fn is_finite(&self) -> bool {
        match self {
            Self::Line { to } => to.is_finite(),
            Self::Cubic { c1, c2, to } => c1.is_finite() && c2.is_finite() && to.is_finite(),
        }
    }
}

/// A named, contiguous chain of outline segments used as a sewing edge.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SeamLine {
    /// Identifier, unique inside the piece.
    pub id: String,
    /// Display name.
    pub name: String,
    /// Outline segment identifiers, in outline order.
    pub segment_ids: Vec<String>,
}

/// Kind of an internal line.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum InternalLineKind {
    /// General construction guide.
    #[default]
    Guide,
    /// Dart leg or centre line.
    Dart,
    /// Grain line.
    Grainline,
}

/// A line drawn inside a pattern piece. Internal lines are stored and validated, but v0.1.0
/// does not cut or sew along them.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct InternalLine {
    /// Identifier, unique inside the piece.
    pub id: String,
    /// Display name.
    pub name: String,
    /// Kind of internal line.
    #[serde(default)]
    pub kind: InternalLineKind,
    /// Path in pattern millimetres.
    pub path: BezierPath,
}

/// A reference to a seam line on a piece.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SeamRef {
    /// Piece identifier.
    pub piece: String,
    /// Seam line identifier on that piece.
    pub seam: String,
}

/// A sewing relation joining two seam lines.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SewingRelation {
    /// Identifier, unique in the pattern.
    pub id: String,
    /// Display name.
    pub name: String,
    /// First seam.
    pub a: SeamRef,
    /// Second seam.
    pub b: SeamRef,
    /// When true, the direction of seam `b` is reversed before pairing points.
    /// Seams should meet start-to-start when this is false. Use `true` when two pieces touch
    /// along an edge but their counter-clockwise outlines traverse that edge in opposite
    /// directions.
    #[serde(default)]
    pub reverse_b: bool,
}

/// A group of particles pinned in the initial simulation state.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PinGroup {
    /// Identifier, unique in the pattern.
    pub id: String,
    /// Piece that owns the pinned particles.
    pub piece: String,
    /// What to pin.
    pub target: PinTarget,
}

/// Target of a pin group.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum PinTarget {
    /// Pin every boundary particle on a seam line.
    Seam {
        /// Seam line identifier on the pin's piece.
        seam: String,
    },
    /// Pin the particle nearest to a point, in pattern millimetres.
    Point {
        /// Pattern-space point.
        at: Vec2,
    },
}

/// A tack that pins a point on one piece to a point or line on another piece.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Tack {
    /// Identifier, unique in the pattern.
    pub id: String,
    /// Display name.
    pub name: String,
    /// Piece that owns the moving point.
    pub piece_a: String,
    /// Point on piece A in pattern millimetres.
    pub at_a: Vec2,
    /// Where the point is pinned.
    pub target: TackTarget,
}

/// Target of a [`Tack`].
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum TackTarget {
    /// Pin to the nearest particle to a point on another piece.
    Point {
        /// Target piece identifier.
        piece: String,
        /// Target point in that piece's pattern millimetres.
        at: Vec2,
    },
    /// Pin to a line on another piece (the nearest point on the line's 3D image).
    Line {
        /// Target piece identifier.
        piece: String,
        /// First line endpoint in pattern millimetres.
        start: Vec2,
        /// Second line endpoint in pattern millimetres.
        end: Vec2,
    },
}

/// A pleat line that folds cloth along a segment of a piece.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Pleat {
    /// Identifier, unique in the pattern.
    pub id: String,
    /// Display name.
    pub name: String,
    /// Piece identifier.
    pub piece: String,
    /// Start of the fold line in pattern millimetres.
    pub start: Vec2,
    /// End of the fold line in pattern millimetres.
    pub end: Vec2,
    /// Full width of the folded band in millimetres (one side of the line).
    pub width_mm: f64,
    /// Fold depth in millimetres.
    pub depth_mm: f64,
}

/// Counts and area for a validated pattern.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PatternSummary {
    /// Pattern name.
    pub name: String,
    /// Length unit.
    pub units: String,
    /// Number of pieces.
    pub piece_count: usize,
    /// Total number of seam lines.
    pub seam_line_count: usize,
    /// Total number of internal lines.
    pub internal_line_count: usize,
    /// Number of sewing relations.
    pub sewing_count: usize,
    /// Number of pin groups.
    pub pin_count: usize,
    /// Number of tacks.
    pub tack_count: usize,
    /// Number of pleats.
    pub pleat_count: usize,
    /// Total pattern area in square metres, computed from flattened outlines.
    pub total_area_m2: f64,
}

impl BezierPath {
    /// Point where the path starts.
    pub fn start(&self) -> Vec2 {
        self.start
    }

    /// Point where the path ends.
    pub fn end(&self) -> Vec2 {
        self.segments.last().map_or(self.start, |s| s.geometry.to())
    }

    /// Start point of the segment at `index`.
    pub fn segment_start(&self, index: usize) -> Option<Vec2> {
        if index == 0 {
            Some(self.start)
        } else {
            self.segments.get(index - 1).map(|s| s.geometry.to())
        }
    }

    /// Index of a segment with the given identifier.
    pub fn segment_index(&self, id: &str) -> Option<usize> {
        self.segments.iter().position(|s| s.id == id)
    }

    /// Flatten a single segment into points, excluding `from` and including its end point.
    pub fn flatten_segment(from: Vec2, geometry: &SegmentGeometry, tolerance: f64) -> Vec<Vec2> {
        let mut out = Vec::new();
        match geometry {
            SegmentGeometry::Line { to } => out.push(*to),
            SegmentGeometry::Cubic { c1, c2, to } => {
                flatten_cubic(from, *c1, *c2, *to, tolerance.max(1e-6), 0, &mut out);
            }
        }
        out
    }

    /// Flatten the path into a polyline.
    ///
    /// The first point is `start`. For closed paths the repeated closing point is omitted.
    /// For open paths the final end point is included.
    pub fn flatten(&self, tolerance: f64) -> Vec<Vec2> {
        let mut points = Vec::with_capacity(self.segments.len() * 8 + 1);
        points.push(self.start);
        let mut current = self.start;
        for segment in &self.segments {
            let mut segment_points = Self::flatten_segment(current, &segment.geometry, tolerance);
            points.append(&mut segment_points);
            current = segment.geometry.to();
        }
        if self.closed && points.len() > 1 {
            let first = points[0];
            if points
                .last()
                .is_some_and(|last| last.distance(first) <= 1e-7)
            {
                points.pop();
            }
        }
        points
    }
}

fn flatten_cubic(
    p0: Vec2,
    p1: Vec2,
    p2: Vec2,
    p3: Vec2,
    tolerance: f64,
    depth: u32,
    out: &mut Vec<Vec2>,
) {
    // Flatness test: distance of the control points from the chord is bounded.
    let ux = 3.0 * p1.x - 2.0 * p0.x - p3.x;
    let uy = 3.0 * p1.y - 2.0 * p0.y - p3.y;
    let vx = 3.0 * p2.x - p0.x - 2.0 * p3.x;
    let vy = 3.0 * p2.y - p0.y - 2.0 * p3.y;
    let flat_enough = ux * ux + uy * uy <= 16.0 * tolerance * tolerance
        && vx * vx + vy * vy <= 16.0 * tolerance * tolerance;

    if flat_enough || depth >= 18 {
        out.push(p3);
        return;
    }

    let p01 = p0.lerp(p1, 0.5);
    let p12 = p1.lerp(p2, 0.5);
    let p23 = p2.lerp(p3, 0.5);
    let p012 = p01.lerp(p12, 0.5);
    let p123 = p12.lerp(p23, 0.5);
    let p0123 = p012.lerp(p123, 0.5);

    flatten_cubic(p0, p01, p012, p0123, tolerance, depth + 1, out);
    flatten_cubic(p0123, p123, p23, p3, tolerance, depth + 1, out);
}

impl Pattern {
    /// Parse a pattern from JSON text and validate it.
    pub fn from_json(text: &str) -> Result<Self> {
        let pattern: Self = serde_json::from_str(text)?;
        pattern.validate()?;
        Ok(pattern)
    }

    /// Serialise the pattern as pretty JSON with a trailing newline. This does not validate.
    pub fn to_json(&self) -> Result<String> {
        let mut text = serde_json::to_string_pretty(self)?;
        text.push('\n');
        Ok(text)
    }

    /// Validate and write the pattern to `path`, creating parent directories as needed.
    pub fn save(&self, path: &Path) -> Result<()> {
        self.validate()?;
        let text = self.to_json()?;
        if let Some(parent) = path.parent() {
            if !parent.as_os_str().is_empty() {
                fs::create_dir_all(parent)?;
            }
        }
        fs::write(path, text)?;
        Ok(())
    }

    /// Read, parse, and validate a pattern file.
    pub fn load(path: &Path) -> Result<Self> {
        let text = fs::read_to_string(path)?;
        Self::from_json(&text)
    }

    /// Find a piece by identifier.
    pub fn piece(&self, id: &str) -> Option<&PatternPiece> {
        self.pieces.iter().find(|p| p.id == id)
    }

    /// Counts and area for this pattern. Validates the pattern first.
    pub fn summary(&self) -> Result<PatternSummary> {
        self.validate()?;
        let mut area_mm2 = 0.0;
        for piece in &self.pieces {
            let poly = clean_ring(&piece.outline.flatten(0.25));
            area_mm2 += polygon_area(&poly);
        }
        Ok(PatternSummary {
            name: self.name.clone(),
            units: self.units.clone(),
            piece_count: self.pieces.len(),
            seam_line_count: self.pieces.iter().map(|p| p.seam_lines.len()).sum(),
            internal_line_count: self.pieces.iter().map(|p| p.internal_lines.len()).sum(),
            sewing_count: self.sewing.len(),
            pin_count: self.pins.len(),
            tack_count: self.tacks.len(),
            pleat_count: self.pleats.len(),
            total_area_m2: area_mm2 / 1_000_000.0,
        })
    }

    /// Validate the full pattern: identifiers, paths, seam chains, sewing references, and pins.
    pub fn validate(&self) -> Result<()> {
        if self.schema_version != SCHEMA_VERSION {
            return Err(MuslinError::InvalidPattern(format!(
                "unsupported schema_version {} (expected {})",
                self.schema_version, SCHEMA_VERSION
            )));
        }
        if self.units != UNITS_MM {
            return Err(MuslinError::InvalidPattern(format!(
                "unsupported units '{}' (expected '{}')",
                self.units, UNITS_MM
            )));
        }
        if self.name.trim().is_empty() {
            return Err(MuslinError::InvalidPattern(
                "pattern name must not be empty".to_owned(),
            ));
        }
        if self.pieces.is_empty() {
            return Err(MuslinError::InvalidPattern(
                "pattern must contain at least one piece".to_owned(),
            ));
        }

        let mut piece_ids = BTreeSet::new();
        for piece in &self.pieces {
            if !piece_ids.insert(piece.id.as_str()) {
                return Err(MuslinError::InvalidPattern(format!(
                    "duplicate piece id '{}'",
                    piece.id
                )));
            }
            piece.validate()?;
        }

        let mut sewing_ids = BTreeSet::new();
        for sewing in &self.sewing {
            if sewing.id.trim().is_empty() {
                return Err(MuslinError::InvalidPattern(
                    "sewing relation id must not be empty".to_owned(),
                ));
            }
            if !sewing_ids.insert(sewing.id.as_str()) {
                return Err(MuslinError::InvalidPattern(format!(
                    "duplicate sewing relation id '{}'",
                    sewing.id
                )));
            }
            for (label, seam_ref) in [("a", &sewing.a), ("b", &sewing.b)] {
                let piece = self.piece(&seam_ref.piece).ok_or_else(|| {
                    MuslinError::InvalidPattern(format!(
                        "sewing '{}' references unknown piece '{}' in seam {}",
                        sewing.id, seam_ref.piece, label
                    ))
                })?;
                if piece.seam(&seam_ref.seam).is_none() {
                    return Err(MuslinError::InvalidPattern(format!(
                        "sewing '{}' references unknown seam '{}' on piece '{}'",
                        sewing.id, seam_ref.seam, seam_ref.piece
                    )));
                }
            }
        }

        let mut pin_ids = BTreeSet::new();
        for pin in &self.pins {
            if pin.id.trim().is_empty() {
                return Err(MuslinError::InvalidPattern(
                    "pin group id must not be empty".to_owned(),
                ));
            }
            if !pin_ids.insert(pin.id.as_str()) {
                return Err(MuslinError::InvalidPattern(format!(
                    "duplicate pin group id '{}'",
                    pin.id
                )));
            }
            let piece = self.piece(&pin.piece).ok_or_else(|| {
                MuslinError::InvalidPattern(format!(
                    "pin '{}' references unknown piece '{}'",
                    pin.id, pin.piece
                ))
            })?;
            match &pin.target {
                PinTarget::Seam { seam } => {
                    if piece.seam(seam).is_none() {
                        return Err(MuslinError::InvalidPattern(format!(
                            "pin '{}' references unknown seam '{}' on piece '{}'",
                            pin.id, seam, pin.piece
                        )));
                    }
                }
                PinTarget::Point { at } => {
                    if !at.is_finite() {
                        return Err(MuslinError::InvalidPattern(format!(
                            "pin '{}' has a non-finite point",
                            pin.id
                        )));
                    }
                }
            }
        }

        let mut tack_ids = BTreeSet::new();
        for tack in &self.tacks {
            if tack.id.trim().is_empty() {
                return Err(MuslinError::InvalidPattern(
                    "tack id must not be empty".to_owned(),
                ));
            }
            if !tack_ids.insert(tack.id.as_str()) {
                return Err(MuslinError::InvalidPattern(format!(
                    "duplicate tack id '{}'",
                    tack.id
                )));
            }
            if self.piece(&tack.piece_a).is_none() {
                return Err(MuslinError::InvalidPattern(format!(
                    "tack '{}' references unknown piece '{}'",
                    tack.id, tack.piece_a
                )));
            }
            if !tack.at_a.is_finite() {
                return Err(MuslinError::InvalidPattern(format!(
                    "tack '{}' has a non-finite point on piece '{}'",
                    tack.id, tack.piece_a
                )));
            }
            match &tack.target {
                TackTarget::Point { piece, at } => {
                    if self.piece(piece).is_none() {
                        return Err(MuslinError::InvalidPattern(format!(
                            "tack '{}' references unknown target piece '{}'",
                            tack.id, piece
                        )));
                    }
                    if !at.is_finite() {
                        return Err(MuslinError::InvalidPattern(format!(
                            "tack '{}' has a non-finite target point",
                            tack.id
                        )));
                    }
                }
                TackTarget::Line { piece, start, end } => {
                    if self.piece(piece).is_none() {
                        return Err(MuslinError::InvalidPattern(format!(
                            "tack '{}' references unknown target piece '{}'",
                            tack.id, piece
                        )));
                    }
                    if !start.is_finite() || !end.is_finite() {
                        return Err(MuslinError::InvalidPattern(format!(
                            "tack '{}' has a non-finite target line",
                            tack.id
                        )));
                    }
                    if start.distance(*end) <= 1e-6 {
                        return Err(MuslinError::InvalidPattern(format!(
                            "tack '{}' target line has zero length",
                            tack.id
                        )));
                    }
                }
            }
        }

        let mut pleat_ids = BTreeSet::new();
        for pleat in &self.pleats {
            if pleat.id.trim().is_empty() {
                return Err(MuslinError::InvalidPattern(
                    "pleat id must not be empty".to_owned(),
                ));
            }
            if !pleat_ids.insert(pleat.id.as_str()) {
                return Err(MuslinError::InvalidPattern(format!(
                    "duplicate pleat id '{}'",
                    pleat.id
                )));
            }
            if self.piece(&pleat.piece).is_none() {
                return Err(MuslinError::InvalidPattern(format!(
                    "pleat '{}' references unknown piece '{}'",
                    pleat.id, pleat.piece
                )));
            }
            if !pleat.start.is_finite() || !pleat.end.is_finite() {
                return Err(MuslinError::InvalidPattern(format!(
                    "pleat '{}' has a non-finite line",
                    pleat.id
                )));
            }
            if pleat.start.distance(pleat.end) <= 1e-6 {
                return Err(MuslinError::InvalidPattern(format!(
                    "pleat '{}' has a zero-length line",
                    pleat.id
                )));
            }
            if !pleat.width_mm.is_finite() || pleat.width_mm <= 0.0 || pleat.width_mm > 500.0 {
                return Err(MuslinError::InvalidPattern(format!(
                    "pleat '{}' width_mm must be finite and in (0, 500]",
                    pleat.id
                )));
            }
            if !pleat.depth_mm.is_finite() || pleat.depth_mm <= 0.0 || pleat.depth_mm > 200.0 {
                return Err(MuslinError::InvalidPattern(format!(
                    "pleat '{}' depth_mm must be finite and in (0, 200]",
                    pleat.id
                )));
            }
        }
        Ok(())
    }
}

impl PatternPiece {
    /// Find a seam line by identifier.
    pub fn seam(&self, id: &str) -> Option<&SeamLine> {
        self.seam_lines.iter().find(|s| s.id == id)
    }

    fn validate(&self) -> Result<()> {
        if self.id.trim().is_empty() {
            return Err(MuslinError::InvalidPattern(
                "piece id must not be empty".to_owned(),
            ));
        }
        let label = format!("piece '{}'", self.id);
        validate_path(&self.outline, true, true, &format!("{label} outline"))?;

        let mut seam_ids = BTreeSet::new();
        for seam in &self.seam_lines {
            if seam.id.trim().is_empty() {
                return Err(MuslinError::InvalidPattern(format!(
                    "{label} has a seam line with an empty id"
                )));
            }
            if !seam_ids.insert(seam.id.as_str()) {
                return Err(MuslinError::InvalidPattern(format!(
                    "{label} has duplicate seam line id '{}'",
                    seam.id
                )));
            }
            if seam.segment_ids.is_empty() {
                return Err(MuslinError::InvalidPattern(format!(
                    "{label} seam '{}' has no segments",
                    seam.id
                )));
            }
            let mut used_segments = BTreeSet::new();
            let mut previous_end: Option<Vec2> = None;
            for segment_id in &seam.segment_ids {
                if !used_segments.insert(segment_id.as_str()) {
                    return Err(MuslinError::InvalidPattern(format!(
                        "{label} seam '{}' repeats segment '{}'",
                        seam.id, segment_id
                    )));
                }
                let index = self.outline.segment_index(segment_id).ok_or_else(|| {
                    MuslinError::InvalidPattern(format!(
                        "{label} seam '{}' references unknown segment '{}'",
                        seam.id, segment_id
                    ))
                })?;
                let segment = &self.outline.segments[index];
                let start = self
                    .outline
                    .segment_start(index)
                    .expect("validated segment index has a start");
                if let Some(prev) = previous_end {
                    if prev.distance(start) > 1e-6 {
                        return Err(MuslinError::InvalidPattern(format!(
                            "{label} seam '{}' is not contiguous at segment '{}'",
                            seam.id, segment_id
                        )));
                    }
                }
                previous_end = Some(segment.geometry.to());
            }
        }

        let mut internal_ids = BTreeSet::new();
        for line in &self.internal_lines {
            if line.id.trim().is_empty() {
                return Err(MuslinError::InvalidPattern(format!(
                    "{label} has an internal line with an empty id"
                )));
            }
            if !internal_ids.insert(line.id.as_str()) {
                return Err(MuslinError::InvalidPattern(format!(
                    "{label} has duplicate internal line id '{}'",
                    line.id
                )));
            }
            validate_path(
                &line.path,
                false,
                false,
                &format!("{label} internal line '{}'", line.id),
            )?;
        }
        Ok(())
    }
}

fn validate_path(
    path: &BezierPath,
    closed_required: bool,
    polygon_required: bool,
    label: &str,
) -> Result<()> {
    if path.segments.is_empty() {
        return Err(MuslinError::InvalidPattern(format!(
            "{label} has no segments"
        )));
    }
    if !path.start.is_finite() {
        return Err(MuslinError::InvalidPattern(format!(
            "{label} has a non-finite start point"
        )));
    }
    if closed_required && !path.closed {
        return Err(MuslinError::InvalidPattern(format!(
            "{label} must be closed"
        )));
    }

    let mut segment_ids = BTreeSet::new();
    let mut current = path.start;
    for segment in &path.segments {
        if segment.id.trim().is_empty() {
            return Err(MuslinError::InvalidPattern(format!(
                "{label} has a segment with an empty id"
            )));
        }
        if !segment_ids.insert(segment.id.as_str()) {
            return Err(MuslinError::InvalidPattern(format!(
                "{label} has duplicate segment id '{}'",
                segment.id
            )));
        }
        if !segment.geometry.is_finite() {
            return Err(MuslinError::InvalidPattern(format!(
                "{label} segment '{}' has a non-finite coordinate",
                segment.id
            )));
        }
        let to = segment.geometry.to();
        if current.distance(to) <= 1e-6 {
            return Err(MuslinError::InvalidPattern(format!(
                "{label} segment '{}' has zero length",
                segment.id
            )));
        }
        current = to;
    }

    if path.closed && current.distance(path.start) > 1e-6 {
        return Err(MuslinError::InvalidPattern(format!(
            "{label} is marked closed but does not end at its start point"
        )));
    }

    if polygon_required {
        let polygon = clean_ring(&path.flatten(0.25));
        if polygon.len() < 3 {
            return Err(MuslinError::InvalidPattern(format!(
                "{label} must flatten to at least 3 distinct points"
            )));
        }
        if signed_area(&polygon).abs() <= 1e-3 {
            return Err(MuslinError::InvalidPattern(format!(
                "{label} has zero area"
            )));
        }
        if !is_simple_polygon(&polygon) {
            return Err(MuslinError::InvalidPattern(format!(
                "{label} is self-intersecting"
            )));
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::templates::{create_pattern, TemplateKind};

    #[test]
    fn cubic_flattening_stays_within_tolerance() {
        let path = BezierPath {
            start: Vec2::new(0.0, 0.0),
            segments: vec![PathSegment {
                id: "curve".to_owned(),
                geometry: SegmentGeometry::Cubic {
                    c1: Vec2::new(0.0, 100.0),
                    c2: Vec2::new(100.0, 100.0),
                    to: Vec2::new(100.0, 0.0),
                },
            }],
            closed: false,
        };
        let tolerance = 0.25;
        let points = path.flatten(tolerance);
        assert!(points.len() > 8);
        assert_eq!(points[0], Vec2::new(0.0, 0.0));
        assert_eq!(*points.last().unwrap(), Vec2::new(100.0, 0.0));

        // Every flattened sample must sit close to a much finer reference flattening.
        let reference = path.flatten(0.0005);
        assert!(reference.len() > points.len());
        for p in &points {
            let nearest = reference
                .iter()
                .map(|q| p.distance(*q))
                .fold(f64::INFINITY, f64::min);
            assert!(
                nearest <= tolerance * 1.5,
                "point {p:?} is {nearest} mm from the reference curve"
            );
        }

        let coarse = path.flatten(5.0);
        assert!(coarse.len() < points.len());
    }

    #[test]
    fn closed_path_flatten_omits_repeated_closing_point() {
        let pattern = create_pattern(TemplateKind::Panel, None);
        let outline = &pattern.pieces[0].outline;
        let points = outline.flatten(0.1);
        assert_eq!(points.len(), 4);
        assert_eq!(points[0], outline.start);
        assert!(points.iter().all(|p| p.is_finite()));
    }

    #[test]
    fn templates_are_valid_and_round_trip() {
        for kind in [TemplateKind::Drape, TemplateKind::Panel] {
            let pattern = create_pattern(kind, None);
            pattern.validate().unwrap();
            let text = pattern.to_json().unwrap();
            let parsed = Pattern::from_json(&text).unwrap();
            assert_eq!(pattern, parsed);
        }
        let drape = create_pattern(TemplateKind::Drape, None);
        assert_eq!(drape.pieces.len(), 2);
        assert_eq!(drape.sewing.len(), 1);
        assert_eq!(drape.pins.len(), 2);
        let summary = drape.summary().unwrap();
        assert_eq!(summary.piece_count, 2);
        assert_eq!(summary.seam_line_count, 8);
        assert!((summary.total_area_m2 - 0.30).abs() < 1e-6);
    }

    #[test]
    fn rejects_unknown_seam_reference() {
        let mut pattern = create_pattern(TemplateKind::Drape, None);
        pattern.sewing[0].b.seam = "missing".to_owned();
        let err = pattern.validate().unwrap_err().to_string();
        assert!(err.contains("unknown seam 'missing'"), "{err}");
    }

    #[test]
    fn rejects_duplicate_piece_ids_and_open_outline() {
        let mut pattern = create_pattern(TemplateKind::Panel, None);
        let clone = pattern.pieces[0].clone();
        pattern.pieces.push(clone);
        let err = pattern.validate().unwrap_err().to_string();
        assert!(err.contains("duplicate piece id"), "{err}");

        let mut pattern = create_pattern(TemplateKind::Panel, None);
        pattern.pieces[0].outline.closed = false;
        let err = pattern.validate().unwrap_err().to_string();
        assert!(err.contains("must be closed"), "{err}");
    }

    #[test]
    fn rejects_non_contiguous_seam_chain() {
        let mut pattern = create_pattern(TemplateKind::Panel, None);
        pattern.pieces[0].seam_lines[0].segment_ids = vec!["bottom".to_owned(), "top".to_owned()];
        let err = pattern.validate().unwrap_err().to_string();
        assert!(err.contains("not contiguous"), "{err}");
    }

    #[test]
    fn rejects_self_intersecting_outline() {
        let mut pattern = create_pattern(TemplateKind::Panel, None);
        // A six-segment closed loop with a nonzero signed area that still crosses itself.
        let points = [
            Vec2::new(0.0, 0.0),
            Vec2::new(100.0, 100.0),
            Vec2::new(100.0, 0.0),
            Vec2::new(0.0, 100.0),
            Vec2::new(100.0, 200.0),
            Vec2::new(0.0, 200.0),
            Vec2::new(0.0, 0.0),
        ];
        let mut segments = Vec::new();
        for (i, pair) in points.windows(2).enumerate() {
            segments.push(PathSegment {
                id: format!("s{i}"),
                geometry: SegmentGeometry::Line { to: pair[1] },
            });
        }
        pattern.pieces[0].outline = BezierPath {
            start: points[0],
            segments,
            closed: true,
        };
        let err = pattern.validate().unwrap_err().to_string();
        assert!(err.contains("self-intersecting"), "{err}");
    }

    #[test]
    fn pattern_file_save_and_load_round_trip() {
        let dir = std::env::temp_dir().join(format!("muslin-core-pattern-{}", std::process::id()));
        let path = dir.join("nested").join("panel.muslin");
        let pattern = create_pattern(TemplateKind::Panel, Some("Saved panel"));
        pattern.save(&path).unwrap();
        let loaded = Pattern::load(&path).unwrap();
        assert_eq!(loaded, pattern);
        assert_eq!(loaded.name, "Saved panel");
        let _ = fs::remove_dir_all(&dir);
    }
}
