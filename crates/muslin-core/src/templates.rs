//! Built-in start patterns for tests, examples, and new projects.

use crate::error::{MuslinError, Result};
use crate::math::Vec2;
use crate::pattern::{
    BezierPath, InternalLine, InternalLineKind, PathSegment, Pattern, PatternPiece, PinGroup,
    PinTarget, SeamLine, SeamRef, SegmentGeometry, SewingRelation, SCHEMA_VERSION, UNITS_MM,
};
use std::fmt;
use std::str::FromStr;

/// Built-in templates available in v0.1.0.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TemplateKind {
    /// Two rectangular panels sewn along a centre seam, with both top edges pinned. The sewn
    /// sheet hangs under gravity, pools on the ground, and shows the seam down its centre.
    Drape,
    /// One rectangular panel pinned along its top edge.
    Panel,
}

impl TemplateKind {
    /// Identifier used on the command line and in MCP tool arguments.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Drape => "drape",
            Self::Panel => "panel",
        }
    }
}

impl fmt::Display for TemplateKind {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

impl FromStr for TemplateKind {
    type Err = MuslinError;

    fn from_str(value: &str) -> Result<Self> {
        match value.trim().to_ascii_lowercase().as_str() {
            "drape" => Ok(Self::Drape),
            "panel" => Ok(Self::Panel),
            other => Err(MuslinError::InvalidPattern(format!(
                "unknown template '{other}' (expected 'drape' or 'panel')"
            ))),
        }
    }
}

/// Build a rectangle piece in counter-clockwise order with four straight seam lines.
///
/// Outline segments are `bottom`, `right`, `top`, `left`. The piece spans `[x0, x1]` in X and
/// `[y0, y1]` in Y, in millimetres.
pub fn rectangle_piece(id: &str, name: &str, x0: f64, y0: f64, x1: f64, y1: f64) -> PatternPiece {
    let bl = Vec2::new(x0, y0);
    let br = Vec2::new(x1, y0);
    let tr = Vec2::new(x1, y1);
    let tl = Vec2::new(x0, y1);

    let segment = |id: &str, to: Vec2| PathSegment {
        id: id.to_owned(),
        geometry: SegmentGeometry::Line { to },
    };
    let outline = BezierPath {
        start: bl,
        segments: vec![
            segment("bottom", br),
            segment("right", tr),
            segment("top", tl),
            segment("left", bl),
        ],
        closed: true,
    };

    let seam = |id: &str, name: &str| SeamLine {
        id: id.to_owned(),
        name: name.to_owned(),
        segment_ids: vec![id.to_owned()],
    };

    PatternPiece {
        id: id.to_owned(),
        name: name.to_owned(),
        outline,
        seam_lines: vec![
            seam("bottom", "Bottom edge"),
            seam("right", "Right side"),
            seam("top", "Top edge"),
            seam("left", "Left side"),
        ],
        internal_lines: Vec::new(),
    }
}

/// Create a new pattern from a built-in template.
///
/// `name` defaults to "Two-panel drape" or "Single-panel drape".
pub fn create_pattern(template: TemplateKind, name: Option<&str>) -> Pattern {
    match template {
        TemplateKind::Drape => {
            let front = rectangle_piece("front", "Front panel", -300.0, 0.0, 0.0, 500.0);
            let back = rectangle_piece("back", "Back panel", 0.0, 0.0, 300.0, 500.0);
            Pattern {
                schema_version: SCHEMA_VERSION,
                name: name.unwrap_or("Two-panel drape").to_owned(),
                units: UNITS_MM.to_owned(),
                pieces: vec![front, back],
                sewing: vec![SewingRelation {
                    id: "centre-seam".to_owned(),
                    name: "Centre seam".to_owned(),
                    a: SeamRef {
                        piece: "front".to_owned(),
                        seam: "right".to_owned(),
                    },
                    b: SeamRef {
                        piece: "back".to_owned(),
                        seam: "left".to_owned(),
                    },
                    // The front's right edge runs bottom-to-top; the back's left edge runs
                    // top-to-bottom. Reverse the back seam so the endpoints match.
                    reverse_b: true,
                }],
                pins: vec![
                    PinGroup {
                        id: "pin-front-top".to_owned(),
                        piece: "front".to_owned(),
                        target: PinTarget::Seam {
                            seam: "top".to_owned(),
                        },
                    },
                    PinGroup {
                        id: "pin-back-top".to_owned(),
                        piece: "back".to_owned(),
                        target: PinTarget::Seam {
                            seam: "top".to_owned(),
                        },
                    },
                ],
            }
        }
        TemplateKind::Panel => {
            let panel = rectangle_piece("panel", "Drape panel", -150.0, 0.0, 150.0, 400.0);
            Pattern {
                schema_version: SCHEMA_VERSION,
                name: name.unwrap_or("Single-panel drape").to_owned(),
                units: UNITS_MM.to_owned(),
                pieces: vec![panel],
                sewing: Vec::new(),
                pins: vec![PinGroup {
                    id: "pin-top-edge".to_owned(),
                    piece: "panel".to_owned(),
                    target: PinTarget::Seam {
                        seam: "top".to_owned(),
                    },
                }],
            }
        }
    }
}

/// Add a straight rectangular panel with four seam lines to an existing pattern.
///
/// The panel spans `x_mm..x_mm + width_mm` and `y_mm..y_mm + height_mm`. On success the pattern
/// is validated again. On failure the pattern is left unchanged.
pub fn add_rectangular_panel(
    pattern: &mut Pattern,
    id: &str,
    name: Option<&str>,
    width_mm: f64,
    height_mm: f64,
    x_mm: f64,
    y_mm: f64,
) -> Result<()> {
    if id.trim().is_empty() {
        return Err(MuslinError::InvalidPattern(
            "panel id must not be empty".to_owned(),
        ));
    }
    if pattern.pieces.iter().any(|p| p.id == id) {
        return Err(MuslinError::InvalidPattern(format!(
            "a piece with id '{id}' already exists"
        )));
    }
    if !width_mm.is_finite() || !height_mm.is_finite() || width_mm <= 0.0 || height_mm <= 0.0 {
        return Err(MuslinError::InvalidPattern(
            "panel width_mm and height_mm must be positive finite numbers".to_owned(),
        ));
    }
    if !x_mm.is_finite() || !y_mm.is_finite() {
        return Err(MuslinError::InvalidPattern(
            "panel x_mm and y_mm must be finite numbers".to_owned(),
        ));
    }
    let piece = rectangle_piece(
        id,
        name.unwrap_or(id),
        x_mm,
        y_mm,
        x_mm + width_mm,
        y_mm + height_mm,
    );
    pattern.pieces.push(piece);
    if let Err(err) = pattern.validate() {
        pattern.pieces.pop();
        return Err(err);
    }
    Ok(())
}

/// Add a guide line to a piece. Used by tests and examples of internal lines.
pub fn add_internal_guide(
    piece: &mut PatternPiece,
    id: &str,
    name: &str,
    kind: InternalLineKind,
    start: Vec2,
    end: Vec2,
) {
    piece.internal_lines.push(InternalLine {
        id: id.to_owned(),
        name: name.to_owned(),
        kind,
        path: BezierPath {
            start,
            segments: vec![PathSegment {
                id: "line".to_owned(),
                geometry: SegmentGeometry::Line { to: end },
            }],
            closed: false,
        },
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn drape_template_has_expected_layout() {
        let pattern = create_pattern(TemplateKind::Drape, None);
        let front = pattern.piece("front").unwrap();
        let back = pattern.piece("back").unwrap();
        let front_poly = front.outline.flatten(0.1);
        let back_poly = back.outline.flatten(0.1);
        assert_eq!(front_poly[0], Vec2::new(-300.0, 0.0));
        assert_eq!(back_poly[0], Vec2::new(0.0, 0.0));
        assert!(pattern.sewing[0].reverse_b);
    }

    #[test]
    fn add_panel_validates_and_does_not_mutate_on_error() {
        let mut pattern = create_pattern(TemplateKind::Panel, None);
        add_rectangular_panel(
            &mut pattern,
            "extra",
            Some("Extra"),
            100.0,
            200.0,
            150.0,
            0.0,
        )
        .unwrap();
        assert_eq!(pattern.pieces.len(), 2);
        let err =
            add_rectangular_panel(&mut pattern, "bad", None, 0.0, 100.0, 0.0, 0.0).unwrap_err();
        assert!(err.to_string().contains("width_mm"));
        let err =
            add_rectangular_panel(&mut pattern, "panel", None, 100.0, 100.0, 0.0, 0.0).unwrap_err();
        assert!(err.to_string().contains("already exists"));
        assert_eq!(pattern.pieces.len(), 2);
    }

    #[test]
    fn unknown_template_is_rejected() {
        let err = "jacket".parse::<TemplateKind>().unwrap_err();
        assert!(err.to_string().contains("unknown template"));
    }

    #[test]
    fn internal_guide_is_valid() {
        let mut pattern = create_pattern(TemplateKind::Panel, None);
        add_internal_guide(
            &mut pattern.pieces[0],
            "grain",
            "Grain line",
            InternalLineKind::Grainline,
            Vec2::new(0.0, 20.0),
            Vec2::new(0.0, 380.0),
        );
        pattern.validate().unwrap();
        assert_eq!(pattern.summary().unwrap().internal_line_count, 1);
    }
}
