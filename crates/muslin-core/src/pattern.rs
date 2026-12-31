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
    /// Sewn-on trims: buttons, zippers, and piping attached to a seam or internal line.
    #[serde(default)]
    pub trims: Vec<Trim>,
    /// Buttonholes marked on pattern pieces. A button trim can fasten through one.
    #[serde(default)]
    pub buttonholes: Vec<Buttonhole>,
    /// Notch marks on pattern piece edges.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub notches: Vec<Notch>,
    /// Seam allowance rules: per piece when `segment` is absent, per edge otherwise.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub seam_allowances: Vec<SeamAllowanceRule>,
    /// Manual UV seam and island edit state saved with the pattern document.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub uv_edit: Option<crate::uv_edit::UvEditDocument>,
    /// Named text annotations imported from CAD drawings (DXF TEXT/MTEXT). They are
    /// drawing notes and do not affect the cloth mesh.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub annotations: Vec<PatternAnnotation>,
}

/// A named text annotation imported from a pattern drawing.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PatternAnnotation {
    /// Stable identifier, unique in the pattern.
    pub id: String,
    /// Name shown for the annotation (DXF layer or annotation tag).
    pub name: String,
    /// Annotation text exactly as read from the drawing.
    pub text: String,
    /// Anchor position in pattern millimetres.
    pub position_mm: Vec2,
    /// Source layer name.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub layer: String,
}

/// Kind of notch mark on a pattern edge.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum NotchKind {
    /// One slit into the piece.
    #[default]
    Single,
    /// Two parallel slits into the piece.
    Double,
    /// Two slits that meet in a V.
    V,
}

impl NotchKind {
    /// Stable lowercase id.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Single => "single",
            Self::Double => "double",
            Self::V => "v",
        }
    }

    /// Human-readable label.
    pub fn label(self) -> &'static str {
        match self {
            Self::Single => "Single",
            Self::Double => "Double",
            Self::V => "V",
        }
    }
}

impl std::str::FromStr for NotchKind {
    type Err = MuslinError;
    fn from_str(value: &str) -> Result<Self> {
        match value.trim().to_ascii_lowercase().replace('-', "_").as_str() {
            "single" | "one" => Ok(Self::Single),
            "double" | "two" => Ok(Self::Double),
            "v" | "vee" => Ok(Self::V),
            other => Err(MuslinError::InvalidPattern(format!(
                "unknown notch kind '{other}' (expected single, double, or v)"
            ))),
        }
    }
}

/// A notch mark on one outline segment of a pattern piece.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Notch {
    /// Stable identifier, unique in the pattern.
    pub id: String,
    /// Piece that owns the notch.
    pub piece: String,
    /// Outline segment id the notch sits on.
    pub segment: String,
    /// Position along the segment in [0, 1], measured by arc length.
    pub t: f64,
    /// Notch shape.
    #[serde(default)]
    pub kind: NotchKind,
    /// Slit depth into the piece in millimetres.
    #[serde(default = "default_notch_depth_mm")]
    pub depth_mm: f64,
    /// Optional matching label; notches with the same label align at seams.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub label: Option<String>,
}

fn default_notch_depth_mm() -> f64 {
    8.0
}

/// A seam allowance rule in millimetres. `segment = None` sets the piece default;
/// `segment = Some(id)` overrides one outline edge.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SeamAllowanceRule {
    /// Piece identifier.
    pub piece: String,
    /// Outline segment id for an edge rule, or `None` for the whole piece.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub segment: Option<String>,
    /// Allowance in millimetres (0 removes the rule).
    pub allow_mm: f64,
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
    /// Closed hole / cutout outline inside the piece, stored as an internal cut line.
    Hole,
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
    /// Full dart geometry (apex and two legs). `None` keeps the legacy straight dart line.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub dart: Option<DartSpec>,
}

/// Full dart geometry: an apex inside the piece and two legs that meet the piece edge or seam.
///
/// The fabric wedge between the legs is the intake. The wedge is closed in the pattern-space
/// rest shape during simulation, so the legs act as a sewn dart.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DartSpec {
    /// Apex of the dart, in pattern millimetres.
    pub apex: Vec2,
    /// First leg end (one side of the intake mouth), in pattern millimetres.
    pub leg_a: Vec2,
    /// Second leg end (the other side of the intake mouth), in pattern millimetres.
    pub leg_b: Vec2,
}

impl DartSpec {
    /// Midpoint of the two legs, in pattern millimetres.
    pub fn mouth_center(&self) -> Vec2 {
        self.leg_a.lerp(self.leg_b, 0.5)
    }

    /// Distance between the two legs, in millimetres (the dart intake).
    pub fn intake_mm(&self) -> f64 {
        self.leg_a.distance(self.leg_b)
    }

    /// Apex to mouth-centre length, in millimetres.
    pub fn length_mm(&self) -> f64 {
        self.apex.distance(self.mouth_center())
    }

    /// Validate that the dart is a non-degenerate wedge with finite coordinates.
    pub fn validate(&self, label: &str) -> Result<()> {
        if !self.apex.is_finite() || !self.leg_a.is_finite() || !self.leg_b.is_finite() {
            return Err(MuslinError::InvalidPattern(format!(
                "{label} dart has a non-finite coordinate"
            )));
        }
        if self.intake_mm() < 1.0 {
            return Err(MuslinError::InvalidPattern(format!(
                "{label} dart intake must be at least 1 mm"
            )));
        }
        if self.length_mm() < 1.0 {
            return Err(MuslinError::InvalidPattern(format!(
                "{label} dart length must be at least 1 mm"
            )));
        }
        let area = (self.leg_a - self.apex).cross(self.leg_b - self.apex).abs() * 0.5;
        if area < 0.5 {
            return Err(MuslinError::InvalidPattern(format!(
                "{label} dart legs and apex are collinear"
            )));
        }
        Ok(())
    }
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
    /// Sewing stage (0 is the first stage). Relations in later stages are sewn after earlier
    /// ones when a pattern uses more than one stage.
    #[serde(default)]
    pub stage: u32,
    /// Explicit first simulation step at which this relation sews (1-based). When set it
    /// overrides the stage schedule for this relation.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub start_step: Option<usize>,
    /// Explicit simulation step after which this relation is released (1-based). The stitches
    /// are active for `start_step <= step < release_step`; useful for basting or temporary tacks.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub release_step: Option<usize>,
    /// Which seam absorbs a length difference and how (ease or gathering). Chosen in the seam
    /// mapping UI before the relation is added; `None` means not chosen.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ease: Option<SeamEase>,
}

/// How the length difference between two sewn seams is absorbed.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SeamEase {
    /// Seam A absorbs the difference as ease (distributed fullness).
    AEase,
    /// Seam A absorbs the difference as gathering.
    AGather,
    /// Seam B absorbs the difference as ease.
    BEase,
    /// Seam B absorbs the difference as gathering.
    BGather,
}

impl SeamEase {
    /// Stable identifier used in files and the UI.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::AEase => "a_ease",
            Self::AGather => "a_gather",
            Self::BEase => "b_ease",
            Self::BGather => "b_gather",
        }
    }

    /// Human-readable label.
    pub fn label(self) -> &'static str {
        match self {
            Self::AEase => "A seam: ease",
            Self::AGather => "A seam: gathering",
            Self::BEase => "B seam: ease",
            Self::BGather => "B seam: gathering",
        }
    }

    /// Parse a stable identifier.
    #[allow(clippy::should_implement_trait)]
    pub fn from_str(value: &str) -> Option<Self> {
        match value.trim() {
            "a_ease" => Some(Self::AEase),
            "a_gather" => Some(Self::AGather),
            "b_ease" => Some(Self::BEase),
            "b_gather" => Some(Self::BGather),
            _ => None,
        }
    }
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
    /// Optional simulation step at which this pin releases (1-based). The pin holds for
    /// steps before this step and the particles become free from this step on. `None` keeps
    /// the pin for the whole run.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub release_step: Option<usize>,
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
    /// Optional simulation step at which this tack releases (1-based). `None` keeps it for
    /// the whole run.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub release_step: Option<usize>,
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
    /// Pin to a whole outline edge or seam line on another piece (the nearest point on that
    /// edge's 3D image). Exactly one of `segment` or `seam` is set.
    Edge {
        /// Target piece identifier.
        piece: String,
        /// Outline segment id of the target edge on that piece.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        segment: Option<String>,
        /// Seam line id of the target seam on that piece.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        seam: Option<String>,
    },
}

/// Pleat construction style.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PleatKind {
    /// A single fold that turns the fabric to one side of the fold line.
    #[default]
    Knife,
    /// Two folds that turn the fabric out on both sides of the fold line.
    Box,
}

impl PleatKind {
    /// Identifier used in files, CLI, and MCP.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Knife => "knife",
            Self::Box => "box",
        }
    }
}

impl std::fmt::Display for PleatKind {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.as_str())
    }
}

impl std::str::FromStr for PleatKind {
    type Err = MuslinError;

    fn from_str(value: &str) -> Result<Self> {
        match value.trim().to_ascii_lowercase().replace('-', "_").as_str() {
            "knife" => Ok(Self::Knife),
            "box" => Ok(Self::Box),
            other => Err(MuslinError::InvalidPattern(format!(
                "unknown pleat kind '{other}' (expected 'knife' or 'box')"
            ))),
        }
    }
}

fn default_pleat_count() -> u32 {
    1
}

fn default_pleat_fold() -> i32 {
    1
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
    /// Full width of the folded band in millimetres. A knife pleat folds to one side of the
    /// line; a box pleat spreads the band equally to both sides.
    pub width_mm: f64,
    /// Fold depth in millimetres.
    pub depth_mm: f64,
    /// Knife or box pleat. Defaults to knife for files written before v1.5.0.
    #[serde(default)]
    pub kind: PleatKind,
    /// Number of parallel pleats repeated at `width_mm` pitch. Defaults to 1.
    #[serde(default = "default_pleat_count")]
    pub count: u32,
    /// Pitch between repeated pleats in millimetres. Zero (the default) uses `width_mm` so
    /// files written before v1.9.0 keep their original spacing.
    #[serde(default)]
    pub spacing_mm: f64,
    /// Fold side for knife pleats: `+1` folds to the left normal side of the fold line, `-1`
    /// folds to the opposite side, and `0` uses the default side. Box pleats fold on both
    /// sides and ignore the sign. Defaults to `1` for files written before v1.9.0.
    #[serde(default = "default_pleat_fold")]
    pub fold_direction: i32,
}

impl Pleat {
    /// Effective pitch between repeated pleats in millimetres: `spacing_mm` when positive,
    /// otherwise `width_mm`.
    pub fn pitch_mm(&self) -> f64 {
        if self.spacing_mm > 0.0 {
            self.spacing_mm
        } else {
            self.width_mm
        }
    }
}

/// Kind of a sewn-on trim.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TrimKind {
    /// A round button with a shank and cross thread stitches.
    #[default]
    Button,
    /// A zipper with tape and teeth along the edge.
    Zipper,
    /// A rounded piping tube along the edge.
    Piping,
}

impl TrimKind {
    /// Identifier used in files, CLI, and MCP.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Button => "button",
            Self::Zipper => "zipper",
            Self::Piping => "piping",
        }
    }
}

impl std::fmt::Display for TrimKind {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.as_str())
    }
}

impl std::str::FromStr for TrimKind {
    type Err = MuslinError;

    fn from_str(value: &str) -> Result<Self> {
        match value.trim().to_ascii_lowercase().replace('-', "_").as_str() {
            "button" | "buttons" => Ok(Self::Button),
            "zipper" | "zip" => Ok(Self::Zipper),
            "piping" | "pipe" => Ok(Self::Piping),
            other => Err(MuslinError::InvalidPattern(format!(
                "unknown trim kind '{other}' (expected 'button', 'zipper' or 'piping')"
            ))),
        }
    }
}

/// Edge that a trim follows on its piece.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "attachment", rename_all = "snake_case")]
pub enum TrimAttachment {
    /// Follow a named seam line (outline segments) on the piece.
    Seam {
        /// Seam line identifier on the trim's piece.
        seam: String,
    },
    /// Follow an internal line (guide, dart, or grain line) on the piece.
    InternalLine {
        /// Internal line identifier on the trim's piece.
        line: String,
    },
}

/// A sewn-on trim attached to a seam line or internal line.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Trim {
    /// Identifier, unique in the pattern.
    pub id: String,
    /// Display name.
    pub name: String,
    /// Piece identifier.
    pub piece: String,
    /// Button, zipper, or piping.
    pub kind: TrimKind,
    /// Seam line or internal line that the trim follows.
    #[serde(flatten)]
    pub attachment: TrimAttachment,
    /// Spacing between buttons or zipper teeth along the edge, in millimetres. For piping this
    /// is the maximum sample spacing of the tube centre line.
    #[serde(default = "default_trim_spacing")]
    pub spacing_mm: f64,
    /// Button diameter, zipper width, or piping tube diameter, in millimetres.
    #[serde(default = "default_trim_size")]
    pub size_mm: f64,
    /// Offset from the edge line, in millimetres. Positive moves along the piece inward normal
    /// for buttons and teeth; for piping it moves the tube off the edge line.
    #[serde(default)]
    pub offset_mm: f64,
    /// Offset along the edge from its start, in millimetres.
    #[serde(default)]
    pub start_mm: f64,
    /// Fabric preset that supplies the trim's colour and material.
    #[serde(default)]
    pub material: crate::fabric::FabricKind,
    /// Buttonhole identifier that a button trim can fasten through.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub buttonhole: Option<String>,
    /// True when the button is fastened through its buttonhole in the simulation.
    #[serde(default = "default_true")]
    pub fastened: bool,
    /// How far a zipper is open, from 0 (closed) to 1 (fully open). Opening changes the
    /// garment shape in the simulation.
    #[serde(default)]
    pub open_fraction: f64,
}

pub(crate) fn default_true() -> bool {
    true
}

fn default_trim_spacing() -> f64 {
    60.0
}

fn default_trim_size() -> f64 {
    18.0
}

fn default_buttonhole_length() -> f64 {
    18.0
}

/// A buttonhole marked on a pattern piece.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Buttonhole {
    /// Identifier, unique in the pattern.
    pub id: String,
    /// Display name.
    pub name: String,
    /// Piece identifier that owns the buttonhole.
    pub piece: String,
    /// Centre of the buttonhole in the piece's pattern millimetres.
    pub at: Vec2,
    /// Direction of the buttonhole in degrees, measured from +X.
    #[serde(default)]
    pub angle_deg: f64,
    /// Length of the buttonhole slit in millimetres.
    #[serde(default = "default_buttonhole_length")]
    pub length_mm: f64,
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
    /// Number of distinct sewing stages (0 when there are no sewing relations).
    #[serde(default)]
    pub sewing_stage_count: usize,
    /// Number of pin groups.
    pub pin_count: usize,
    /// Number of tacks.
    pub tack_count: usize,
    /// Number of pleats.
    pub pleat_count: usize,
    /// Number of trims.
    #[serde(default)]
    pub trim_count: usize,
    /// Number of buttonholes.
    #[serde(default)]
    pub buttonhole_count: usize,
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

    /// Parse a pattern from JSON text without validating it. Use
    /// [`crate::validation::validation_issues`] to inspect the problems.
    pub fn from_json_lenient(text: &str) -> Result<Self> {
        Ok(serde_json::from_str(text)?)
    }

    /// Read and parse a pattern file without validating it.
    pub fn load_lenient(path: &Path) -> Result<Self> {
        let text = fs::read_to_string(path)?;
        Self::from_json_lenient(&text)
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
            sewing_stage_count: self
                .sewing
                .iter()
                .map(|relation| relation.stage)
                .collect::<BTreeSet<_>>()
                .len(),
            pin_count: self.pins.len(),
            tack_count: self.tacks.len(),
            pleat_count: self.pleats.len(),
            trim_count: self.trims.len(),
            buttonhole_count: self.buttonholes.len(),
            total_area_m2: area_mm2 / 1_000_000.0,
        })
    }

    /// Validate the full pattern: identifiers, paths, seam chains, sewing references, and pins.
    pub fn validate(&self) -> Result<()> {
        match crate::validation::validation_issues(self)
            .into_iter()
            .next()
        {
            Some(issue) => Err(MuslinError::InvalidPattern(issue.message)),
            None => Ok(()),
        }
    }
}

impl PatternPiece {
    /// Find a seam line by identifier.
    pub fn seam(&self, id: &str) -> Option<&SeamLine> {
        self.seam_lines.iter().find(|s| s.id == id)
    }

    pub(crate) fn validate(&self) -> Result<()> {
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
            let line_label = format!("{label} internal line '{}'", line.id);
            validate_path(
                &line.path,
                line.kind == InternalLineKind::Hole,
                line.kind == InternalLineKind::Hole,
                &line_label,
            )?;
            if let Some(dart) = line.dart {
                if line.kind != InternalLineKind::Dart {
                    return Err(MuslinError::InvalidPattern(format!(
                        "{line_label} has dart geometry but its kind is not dart"
                    )));
                }
                dart.validate(&line_label)?;
            }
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
