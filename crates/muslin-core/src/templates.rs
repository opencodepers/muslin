//! Built-in start patterns for tests, examples, and new projects.

use crate::error::{MuslinError, Result};
use crate::math::Vec2;
use crate::pattern::{
    BezierPath, InternalLine, InternalLineKind, PathSegment, Pattern, PatternPiece, PinGroup,
    PinTarget, SeamLine, SeamRef, SegmentGeometry, SewingRelation, SCHEMA_VERSION, UNITS_MM,
};
use std::fmt;
use std::str::FromStr;

/// Built-in templates available in v0.2.0.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TemplateKind {
    /// Two rectangular panels sewn along a centre seam, with both top edges pinned. The sewn
    /// sheet hangs under gravity, pools on the ground, and shows the seam down its centre.
    Drape,
    /// One rectangular panel pinned along its top edge.
    Panel,
    /// A four-piece short-sleeve T-shirt: front, back, and two sleeves. Ten sewing relations
    /// join the side seams, shoulder seams, armholes, and sleeve underarm seams. Use it with
    /// avatar placement and body collision (`SimConfig::avatar = true`).
    Tshirt,
}

impl TemplateKind {
    /// Identifier used on the command line and in MCP tool arguments.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Drape => "drape",
            Self::Panel => "panel",
            Self::Tshirt => "tshirt",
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
            "tshirt" | "t-shirt" | "tee" => Ok(Self::Tshirt),
            other => Err(MuslinError::InvalidPattern(format!(
                "unknown template '{other}' (expected 'drape', 'panel' or 'tshirt')"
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
        TemplateKind::Tshirt => tshirt_pattern(name),
    }
}

fn path_segment(id: &str, geometry: SegmentGeometry) -> PathSegment {
    PathSegment {
        id: id.to_owned(),
        geometry,
    }
}

fn seam_line(id: &str, name: &str, segment_ids: &[&str]) -> SeamLine {
    SeamLine {
        id: id.to_owned(),
        name: name.to_owned(),
        segment_ids: segment_ids.iter().map(|s| (*s).to_owned()).collect(),
    }
}

fn tee_sewing(
    id: &str,
    name: &str,
    piece_a: &str,
    seam_a: &str,
    piece_b: &str,
    seam_b: &str,
    reverse_b: bool,
) -> SewingRelation {
    SewingRelation {
        id: id.to_owned(),
        name: name.to_owned(),
        a: SeamRef {
            piece: piece_a.to_owned(),
            seam: seam_a.to_owned(),
        },
        b: SeamRef {
            piece: piece_b.to_owned(),
            seam: seam_b.to_owned(),
        },
        reverse_b,
    }
}

fn tshirt_body(id: &str, name: &str, x0: f64, neck_depth: f64) -> PatternPiece {
    let neck_y = 652.0 - neck_depth * 1.15;
    let outline = BezierPath {
        start: Vec2::new(x0, 0.0),
        segments: vec![
            path_segment(
                "bottom",
                SegmentGeometry::Line {
                    to: Vec2::new(x0 + 480.0, 0.0),
                },
            ),
            path_segment(
                "side_right",
                SegmentGeometry::Line {
                    to: Vec2::new(x0 + 480.0, 390.0),
                },
            ),
            path_segment(
                "armhole_right",
                SegmentGeometry::Cubic {
                    c1: Vec2::new(x0 + 480.0, 480.0),
                    c2: Vec2::new(x0 + 470.0, 565.0),
                    to: Vec2::new(x0 + 425.0, 618.0),
                },
            ),
            path_segment(
                "shoulder_right",
                SegmentGeometry::Line {
                    to: Vec2::new(x0 + 320.0, 652.0),
                },
            ),
            path_segment(
                "neck",
                SegmentGeometry::Cubic {
                    c1: Vec2::new(x0 + 285.0, neck_y),
                    c2: Vec2::new(x0 + 195.0, neck_y),
                    to: Vec2::new(x0 + 160.0, 652.0),
                },
            ),
            path_segment(
                "shoulder_left",
                SegmentGeometry::Line {
                    to: Vec2::new(x0 + 55.0, 618.0),
                },
            ),
            path_segment(
                "armhole_left",
                SegmentGeometry::Cubic {
                    c1: Vec2::new(x0 + 10.0, 565.0),
                    c2: Vec2::new(x0, 480.0),
                    to: Vec2::new(x0, 390.0),
                },
            ),
            path_segment(
                "side_left",
                SegmentGeometry::Line {
                    to: Vec2::new(x0, 0.0),
                },
            ),
        ],
        closed: true,
    };
    let grain = InternalLine {
        id: "grainline".to_owned(),
        name: "Grain line".to_owned(),
        kind: InternalLineKind::Grainline,
        path: BezierPath {
            start: Vec2::new(x0 + 240.0, 60.0),
            segments: vec![path_segment(
                "line",
                SegmentGeometry::Line {
                    to: Vec2::new(x0 + 240.0, 300.0),
                },
            )],
            closed: false,
        },
    };
    let dart = InternalLine {
        id: "waist-dart".to_owned(),
        name: "Waist dart".to_owned(),
        kind: InternalLineKind::Dart,
        path: BezierPath {
            start: Vec2::new(x0 + 240.0, 335.0),
            segments: vec![path_segment(
                "line",
                SegmentGeometry::Line {
                    to: Vec2::new(x0 + 240.0, 470.0),
                },
            )],
            closed: false,
        },
    };
    PatternPiece {
        id: id.to_owned(),
        name: name.to_owned(),
        outline,
        seam_lines: vec![
            seam_line("side_right", "Right side seam", &["side_right"]),
            seam_line("side_left", "Left side seam", &["side_left"]),
            seam_line("armhole_right", "Right armhole", &["armhole_right"]),
            seam_line("armhole_left", "Left armhole", &["armhole_left"]),
            seam_line("shoulder_right", "Right shoulder", &["shoulder_right"]),
            seam_line("shoulder_left", "Left shoulder", &["shoulder_left"]),
        ],
        internal_lines: vec![grain, dart],
    }
}

fn tshirt_sleeve(id: &str, name: &str, x0: f64, y0: f64) -> PatternPiece {
    let outline = BezierPath {
        start: Vec2::new(x0, y0),
        segments: vec![
            path_segment(
                "bottom",
                SegmentGeometry::Line {
                    to: Vec2::new(x0 + 480.0, y0),
                },
            ),
            path_segment(
                "right",
                SegmentGeometry::Line {
                    to: Vec2::new(x0 + 480.0, y0 + 190.0),
                },
            ),
            path_segment(
                "cap_back",
                SegmentGeometry::Line {
                    to: Vec2::new(x0 + 240.0, y0 + 190.0),
                },
            ),
            path_segment(
                "cap_front",
                SegmentGeometry::Line {
                    to: Vec2::new(x0, y0 + 190.0),
                },
            ),
            path_segment(
                "left",
                SegmentGeometry::Line {
                    to: Vec2::new(x0, y0),
                },
            ),
        ],
        closed: true,
    };
    PatternPiece {
        id: id.to_owned(),
        name: name.to_owned(),
        outline,
        seam_lines: vec![
            seam_line("underarm_left", "Underarm seam (left)", &["left"]),
            seam_line("underarm_right", "Underarm seam (right)", &["right"]),
            seam_line("cap_front", "Front sleeve cap", &["cap_front"]),
            seam_line("cap_back", "Back sleeve cap", &["cap_back"]),
        ],
        internal_lines: vec![InternalLine {
            id: "grainline".to_owned(),
            name: "Grain line".to_owned(),
            kind: InternalLineKind::Grainline,
            path: BezierPath {
                start: Vec2::new(x0 + 240.0, y0 + 45.0),
                segments: vec![path_segment(
                    "line",
                    SegmentGeometry::Line {
                        to: Vec2::new(x0 + 240.0, y0 + 145.0),
                    },
                )],
                closed: false,
            },
        }],
    }
}

fn tshirt_pattern(name: Option<&str>) -> Pattern {
    let front = tshirt_body("front", "Front body", -480.0, 95.0);
    let back = tshirt_body("back", "Back body", 0.0, 48.0);
    let sleeve_right = tshirt_sleeve("sleeve_right", "Right sleeve", 560.0, 0.0);
    let sleeve_left = tshirt_sleeve("sleeve_left", "Left sleeve", 560.0, 260.0);
    Pattern {
        schema_version: SCHEMA_VERSION,
        name: name.unwrap_or("T-shirt on avatar").to_owned(),
        units: UNITS_MM.to_owned(),
        pieces: vec![front, back, sleeve_right, sleeve_left],
        sewing: vec![
            tee_sewing(
                "side-left",
                "Left side seam",
                "front",
                "side_left",
                "back",
                "side_right",
                true,
            ),
            tee_sewing(
                "side-right",
                "Right side seam",
                "front",
                "side_right",
                "back",
                "side_left",
                true,
            ),
            tee_sewing(
                "shoulder-left",
                "Left shoulder seam",
                "front",
                "shoulder_left",
                "back",
                "shoulder_right",
                true,
            ),
            tee_sewing(
                "shoulder-right",
                "Right shoulder seam",
                "front",
                "shoulder_right",
                "back",
                "shoulder_left",
                true,
            ),
            tee_sewing(
                "armhole-right-front",
                "Right armhole front",
                "front",
                "armhole_right",
                "sleeve_right",
                "cap_front",
                true,
            ),
            tee_sewing(
                "armhole-right-back",
                "Right armhole back",
                "back",
                "armhole_left",
                "sleeve_right",
                "cap_back",
                true,
            ),
            tee_sewing(
                "armhole-left-front",
                "Left armhole front",
                "front",
                "armhole_left",
                "sleeve_left",
                "cap_front",
                false,
            ),
            tee_sewing(
                "armhole-left-back",
                "Left armhole back",
                "back",
                "armhole_right",
                "sleeve_left",
                "cap_back",
                false,
            ),
            tee_sewing(
                "sleeve-right-underarm",
                "Right sleeve underarm seam",
                "sleeve_right",
                "underarm_left",
                "sleeve_right",
                "underarm_right",
                true,
            ),
            tee_sewing(
                "sleeve-left-underarm",
                "Left sleeve underarm seam",
                "sleeve_left",
                "underarm_left",
                "sleeve_left",
                "underarm_right",
                true,
            ),
        ],
        // No pins: the T-shirt holds itself on the mannequin through body collision and fabric
        // friction, the same way a real garment rests on shoulders and torso.
        pins: Vec::new(),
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
    fn tshirt_template_is_valid_with_four_pieces_and_ten_seams() {
        let pattern = create_pattern(TemplateKind::Tshirt, None);
        pattern.validate().unwrap();
        let summary = pattern.summary().unwrap();
        assert_eq!(summary.piece_count, 4);
        assert_eq!(summary.sewing_count, 10);
        assert_eq!(summary.pin_count, 0);
        assert!(summary.internal_line_count >= 6);
        assert!("tshirt".parse::<TemplateKind>().unwrap() == TemplateKind::Tshirt);
        assert_eq!(pattern.pieces[0].id, "front");
        assert_eq!(pattern.pieces[1].id, "back");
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
