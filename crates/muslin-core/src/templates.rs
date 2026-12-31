//! Built-in start patterns for tests, examples, and new projects.

use crate::error::{MuslinError, Result};
use crate::math::Vec2;
use crate::pattern::{
    BezierPath, InternalLine, InternalLineKind, PathSegment, Pattern, PatternPiece, PinGroup,
    PinTarget, Pleat, SeamLine, SeamRef, SegmentGeometry, SewingRelation, Tack, TackTarget,
    SCHEMA_VERSION, UNITS_MM,
};
use std::fmt;
use std::str::FromStr;

/// Built-in templates available in v0.3.0.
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
    /// A layered outfit demo: shirt, pleated skirt, pressurised jacket, and collar in four
    /// layer orders, with side seams, tacks, pleats, and a dart. Built for avatar placement.
    Layered,
    /// Three stacked free panels on layers 0, 1, and 2 that fall and settle on each other,
    /// colliding between layers. Built for flat simulation (no avatar).
    Stack,
    /// A shirt from the size-M bodice block and a pleated skirt from the size-M skirt block,
    /// with a front zipper, a row of buttons, neckline piping, box and knife pleats, and sewn
    /// side and shoulder seams. Built for avatar placement.
    Ensemble,
}

impl TemplateKind {
    /// Identifier used on the command line and in MCP tool arguments.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Drape => "drape",
            Self::Panel => "panel",
            Self::Tshirt => "tshirt",
            Self::Layered => "layered",
            Self::Stack => "stack",
            Self::Ensemble => "ensemble",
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
            "layered" | "layered-outfit" => Ok(Self::Layered),
            "stack" | "multilayer" | "multi-layer" | "layers" => Ok(Self::Stack),
            "ensemble" | "shirt-skirt" | "shirt_skirt" | "outfit" => Ok(Self::Ensemble),
            other => Err(MuslinError::InvalidPattern(format!(
                "unknown template '{other}' (expected 'drape', 'panel', 'tshirt', 'layered', 'stack' or 'ensemble')"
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
        layer: 0,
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
                    ease: None,
                    stage: 0,
                    start_step: None,
                    release_step: None,
                }],
                pins: vec![
                    PinGroup {
                        id: "pin-front-top".to_owned(),
                        piece: "front".to_owned(),
                        target: PinTarget::Seam {
                            seam: "top".to_owned(),
                        },
                        release_step: None,
                    },
                    PinGroup {
                        id: "pin-back-top".to_owned(),
                        piece: "back".to_owned(),
                        target: PinTarget::Seam {
                            seam: "top".to_owned(),
                        },
                        release_step: None,
                    },
                ],
                tacks: Vec::new(),
                pleats: Vec::new(),
                trims: Vec::new(),
                buttonholes: Vec::new(),

                notches: Vec::new(),
                seam_allowances: Vec::new(),
                uv_edit: None,
                annotations: Vec::new(),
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
                    release_step: None,
                }],
                tacks: Vec::new(),
                pleats: Vec::new(),
                trims: Vec::new(),
                buttonholes: Vec::new(),

                notches: Vec::new(),
                seam_allowances: Vec::new(),
                uv_edit: None,
                annotations: Vec::new(),
            }
        }
        TemplateKind::Tshirt => tshirt_pattern(name),
        TemplateKind::Layered => layered_pattern(name),
        TemplateKind::Stack => stack_pattern(name),
        TemplateKind::Ensemble => ensemble_pattern(name),
    }
}

fn stack_pattern(name: Option<&str>) -> Pattern {
    // All three layers share the same footprint so their particle lattices line up and collide
    // reliably at any mesh spacing; assign piece fabrics to tell them apart in renders.
    let mut base = rectangle_piece("base", "Base layer", -200.0, 0.0, 200.0, 500.0);
    base.layer = 0;
    let mut middle = rectangle_piece("middle", "Middle layer", -200.0, 0.0, 200.0, 500.0);
    middle.layer = 1;
    let mut top = rectangle_piece("top", "Top layer", -200.0, 0.0, 200.0, 500.0);
    top.layer = 2;
    Pattern {
        schema_version: SCHEMA_VERSION,
        name: name.unwrap_or("Three-layer stack").to_owned(),
        units: UNITS_MM.to_owned(),
        pieces: vec![base, middle, top],
        sewing: Vec::new(),
        pins: Vec::new(),
        tacks: Vec::new(),
        pleats: Vec::new(),
        trims: Vec::new(),
        buttonholes: Vec::new(),

        notches: Vec::new(),
        seam_allowances: Vec::new(),
        uv_edit: None,
        annotations: Vec::new(),
    }
}

fn ensemble_pattern(name: Option<&str>) -> Pattern {
    use crate::blocks::{block_measurements, block_pieces, translate_piece, BlockKind, BlockSize};
    use crate::pattern::{Buttonhole, PleatKind, Trim, TrimAttachment, TrimKind};
    let size = BlockSize::M;
    let measurements = block_measurements(size);
    let bodice_w = measurements.chest_cm * 10.0 / 2.0 + 40.0;
    let skirt_bottom = measurements.hip_cm * 10.0 / 2.0 + 50.0;
    let skirt_len = measurements.skirt_length_mm;
    let skirt_y = 230.0 - skirt_len;
    let mut shirt_front = block_pieces(BlockKind::Bodice, size)
        .into_iter()
        .next()
        .expect("bodice block has a front");
    let mut shirt_back = block_pieces(BlockKind::Bodice, size)
        .into_iter()
        .nth(1)
        .expect("bodice block has a back");
    shirt_front.id = "shirt_front".to_owned();
    shirt_front.name = "Shirt front".to_owned();
    shirt_front.layer = 1;
    shirt_back.id = "shirt_back".to_owned();
    shirt_back.name = "Shirt back".to_owned();
    shirt_back.layer = 1;
    translate_piece(&mut shirt_front, -bodice_w, 0.0);
    translate_piece(&mut shirt_back, -bodice_w, 0.0);
    // Centre-front line and a parallel button placket on the shirt front.
    let centre_x = -bodice_w * 0.5;
    let bodice_h = measurements.bodice_length_mm;
    add_internal_guide(
        &mut shirt_front,
        "centre_front",
        "Centre front opening",
        InternalLineKind::Guide,
        Vec2::new(centre_x, 20.0),
        Vec2::new(centre_x, bodice_h - 45.0),
    );
    add_internal_guide(
        &mut shirt_front,
        "button_placket",
        "Button placket",
        InternalLineKind::Guide,
        Vec2::new(centre_x + 55.0, 55.0),
        Vec2::new(centre_x + 55.0, bodice_h - 140.0),
    );

    let mut skirt_pieces = block_pieces(BlockKind::Skirt, size);
    let mut skirt_front = skirt_pieces.remove(0);
    let mut skirt_back = skirt_pieces.remove(0);
    translate_piece(&mut skirt_front, -skirt_bottom, skirt_y);
    translate_piece(&mut skirt_back, -skirt_bottom, skirt_y);
    let mut sleeve = block_pieces(BlockKind::Sleeve, size)
        .into_iter()
        .next()
        .expect("sleeve block");
    sleeve.id = "sleeve".to_owned();
    sleeve.name = "Shirt sleeve".to_owned();
    sleeve.layer = 1;
    translate_piece(&mut sleeve, 650.0, 140.0);

    let mut pleats = Vec::new();
    for (side, piece, centre) in [
        ("front", "skirt_front", -skirt_bottom * 0.5),
        ("back", "skirt_back", skirt_bottom * 0.5),
    ] {
        let top = skirt_y + skirt_len - 28.0;
        let hem = skirt_y + 18.0;
        pleats.push(Pleat {
            id: format!("skirt-{side}-box-pleat"),
            name: format!("Skirt {side} centre box pleat"),
            piece: piece.to_owned(),
            start: Vec2::new(centre, top),
            end: Vec2::new(centre, hem),
            width_mm: 140.0,
            depth_mm: 32.0,
            kind: PleatKind::Box,
            count: 1,
            spacing_mm: 0.0,
            fold_direction: 1,
        });
        pleats.push(Pleat {
            id: format!("skirt-{side}-knife-left"),
            name: format!("Skirt {side} left knife pleats"),
            piece: piece.to_owned(),
            start: Vec2::new(centre - 165.0, top),
            end: Vec2::new(centre - 165.0, hem),
            width_mm: 50.0,
            depth_mm: 18.0,
            kind: PleatKind::Knife,
            count: 2,
            spacing_mm: 0.0,
            fold_direction: 1,
        });
        pleats.push(Pleat {
            id: format!("skirt-{side}-knife-right"),
            name: format!("Skirt {side} right knife pleats"),
            piece: piece.to_owned(),
            start: Vec2::new(centre + 165.0, top),
            end: Vec2::new(centre + 165.0, hem),
            width_mm: 50.0,
            depth_mm: 18.0,
            kind: PleatKind::Knife,
            count: 2,
            spacing_mm: 0.0,
            fold_direction: 1,
        });
    }

    let mut sewing = Vec::new();
    sewing.extend(layered_top_sewing("shirt", "shirt_front", "shirt_back"));
    sewing.push(tee_sewing(
        "skirt-left",
        "Skirt left side seam",
        "skirt_front",
        "side_left",
        "skirt_back",
        "side_right",
        true,
    ));
    sewing.push(tee_sewing(
        "skirt-right",
        "Skirt right side seam",
        "skirt_front",
        "side_right",
        "skirt_back",
        "side_left",
        true,
    ));

    let trims = vec![
        Trim {
            id: "front-zipper".to_owned(),
            name: "Centre-front zipper".to_owned(),
            piece: "shirt_front".to_owned(),
            kind: TrimKind::Zipper,
            attachment: TrimAttachment::InternalLine {
                line: "centre_front".to_owned(),
            },
            spacing_mm: 4.0,
            size_mm: 26.0,
            offset_mm: 0.0,
            start_mm: 0.0,
            material: crate::fabric::FabricKind::Denim,
            buttonhole: None,
            fastened: true,
            open_fraction: 0.0,
        },
        Trim {
            id: "front-buttons".to_owned(),
            name: "Placket buttons".to_owned(),
            piece: "shirt_front".to_owned(),
            kind: TrimKind::Button,
            attachment: TrimAttachment::InternalLine {
                line: "button_placket".to_owned(),
            },
            spacing_mm: 75.0,
            size_mm: 17.0,
            offset_mm: 0.0,
            start_mm: 0.0,
            material: crate::fabric::FabricKind::Leather,
            buttonhole: Some("placket-hole-1".to_owned()),
            fastened: true,
            open_fraction: 0.0,
        },
        Trim {
            id: "neck-piping".to_owned(),
            name: "Neckline piping".to_owned(),
            piece: "shirt_front".to_owned(),
            kind: TrimKind::Piping,
            attachment: TrimAttachment::Seam {
                seam: "neckline".to_owned(),
            },
            spacing_mm: 10.0,
            size_mm: 8.0,
            offset_mm: 0.0,
            start_mm: 0.0,
            material: crate::fabric::FabricKind::Silk,
            buttonhole: None,
            fastened: true,
            open_fraction: 0.0,
        },
    ];

    let waist_y = skirt_y + skirt_len;
    let tacks = vec![
        Tack {
            id: "skirt-front-waist".to_owned(),
            name: "Skirt front waist tack".to_owned(),
            piece_a: "skirt_front".to_owned(),
            at_a: Vec2::new(-skirt_bottom * 0.5, waist_y),
            target: TackTarget::Line {
                piece: "shirt_front".to_owned(),
                start: Vec2::new(-bodice_w * 0.85, 24.0),
                end: Vec2::new(-bodice_w * 0.15, 24.0),
            },
            release_step: None,
        },
        Tack {
            id: "skirt-back-waist".to_owned(),
            name: "Skirt back waist tack".to_owned(),
            piece_a: "skirt_back".to_owned(),
            at_a: Vec2::new(skirt_bottom * 0.5, waist_y),
            target: TackTarget::Line {
                piece: "shirt_back".to_owned(),
                start: Vec2::new(bodice_w * 0.15, 24.0),
                end: Vec2::new(bodice_w * 0.85, 24.0),
            },
            release_step: None,
        },
    ];

    let mut buttonholes = Vec::new();
    for index in 0..5 {
        let y = 55.0 + index as f64 * 75.0;
        buttonholes.push(Buttonhole {
            id: format!("placket-hole-{}", index + 1),
            name: format!("Placket buttonhole {}", index + 1),
            piece: "shirt_front".to_owned(),
            at: Vec2::new(centre_x + 55.0, y),
            angle_deg: 0.0,
            length_mm: 22.0,
        });
    }
    // Spread the shirt sleeve block, sew its cap into the shirt armhole, and close its
    // underarm seam. The three new relations stay editable like any other sewing relation.
    let mut pattern = Pattern {
        schema_version: SCHEMA_VERSION,
        name: name.unwrap_or("Shirt and pleated skirt").to_owned(),
        units: UNITS_MM.to_owned(),
        pieces: vec![shirt_front, shirt_back, skirt_front, skirt_back, sleeve],
        sewing,
        pins: Vec::new(),
        tacks,
        pleats,
        trims,
        buttonholes,

        notches: Vec::new(),
        seam_allowances: Vec::new(),
        uv_edit: None,
        annotations: Vec::new(),
    };
    crate::blocks::sew_block(&mut pattern, "sleeve", Some("shirt"))
        .expect("ensemble sleeve sews into the shirt armholes");
    pattern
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
        ease: None,
        stage: 0,
        start_step: None,
        release_step: None,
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

        dart: None,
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

        dart: None,
    };
    PatternPiece {
        id: id.to_owned(),
        name: name.to_owned(),
        layer: 0,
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
        layer: 0,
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

            dart: None,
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
        tacks: Vec::new(),
        pleats: Vec::new(),
        trims: Vec::new(),
        buttonholes: Vec::new(),

        notches: Vec::new(),
        seam_allowances: Vec::new(),
        uv_edit: None,
        annotations: Vec::new(),
    }
}

fn layered_piece(id: &str, name: &str, x0: f64, layer: i32, y0: f64, y1: f64) -> PatternPiece {
    let mut piece = rectangle_piece(id, name, x0, y0, x0 + 480.0, y1);
    piece.layer = layer;
    piece
}

fn layered_sewing(id: &str, front: &str, back: &str) -> Vec<SewingRelation> {
    vec![
        tee_sewing(
            &format!("{id}-left"),
            &format!("{id} left side seam"),
            front,
            "left",
            back,
            "right",
            true,
        ),
        tee_sewing(
            &format!("{id}-right"),
            &format!("{id} right side seam"),
            front,
            "right",
            back,
            "left",
            true,
        ),
    ]
}

fn scale_piece_y(piece: &mut PatternPiece, anchor_y: f64, factor: f64) {
    let scale = |point: Vec2| Vec2::new(point.x, anchor_y + (point.y - anchor_y) * factor);
    let scale_path = |path: &mut BezierPath| {
        path.start = scale(path.start);
        for segment in &mut path.segments {
            segment.geometry = match &segment.geometry {
                SegmentGeometry::Line { to } => SegmentGeometry::Line { to: scale(*to) },
                SegmentGeometry::Cubic { c1, c2, to } => SegmentGeometry::Cubic {
                    c1: scale(*c1),
                    c2: scale(*c2),
                    to: scale(*to),
                },
            };
        }
    };
    scale_path(&mut piece.outline);
    for line in &mut piece.internal_lines {
        scale_path(&mut line.path);
    }
}

fn layered_top_sewing(id: &str, front: &str, back: &str) -> Vec<SewingRelation> {
    vec![
        tee_sewing(
            &format!("{id}-left"),
            &format!("{id} left side seam"),
            front,
            "side_left",
            back,
            "side_right",
            true,
        ),
        tee_sewing(
            &format!("{id}-right"),
            &format!("{id} right side seam"),
            front,
            "side_right",
            back,
            "side_left",
            true,
        ),
        tee_sewing(
            &format!("{id}-shoulder-left"),
            &format!("{id} left shoulder seam"),
            front,
            "shoulder_left",
            back,
            "shoulder_right",
            true,
        ),
        tee_sewing(
            &format!("{id}-shoulder-right"),
            &format!("{id} right shoulder seam"),
            front,
            "shoulder_right",
            back,
            "shoulder_left",
            true,
        ),
    ]
}

fn layered_pattern(name: Option<&str>) -> Pattern {
    // The two top layers use the same sleeveless body block as the T-shirt (shoulders and
    // armholes), so they hang from the mannequin's shoulders. The jacket block is shortened
    // toward the shoulder line so the shirt shows below its hem.
    let mut shirt_front = tshirt_body("shirt_front", "Shirt front", -480.0, 95.0);
    shirt_front.layer = 0;
    let mut shirt_back = tshirt_body("shirt_back", "Shirt back", 0.0, 48.0);
    shirt_back.layer = 0;
    let mut jacket_front = tshirt_body("jacket_front", "Jacket front", -480.0, 95.0);
    jacket_front.layer = 2;
    scale_piece_y(&mut jacket_front, 652.0, 0.78);
    let mut jacket_back = tshirt_body("jacket_back", "Jacket back", 0.0, 48.0);
    jacket_back.layer = 2;
    scale_piece_y(&mut jacket_back, 652.0, 0.78);
    let skirt_front = layered_piece("skirt_front", "Skirt front", -480.0, 1, -150.0, 460.0);
    let skirt_back = layered_piece("skirt_back", "Skirt back", 0.0, 1, -150.0, 460.0);

    let collar_front = layered_piece("collar_front", "Collar front", -480.0, 3, 600.0, 650.0);
    let collar_back = layered_piece("collar_back", "Collar back", 0.0, 3, 600.0, 650.0);

    let mut sewing = Vec::new();
    sewing.extend(layered_top_sewing("shirt", "shirt_front", "shirt_back"));
    sewing.extend(layered_sewing("skirt", "skirt_front", "skirt_back"));
    sewing.extend(layered_top_sewing("jacket", "jacket_front", "jacket_back"));
    sewing.extend(layered_sewing("collar", "collar_front", "collar_back"));

    let mut pleats = Vec::new();
    for (side, piece) in [("front", "skirt_front"), ("back", "skirt_back")] {
        let x0 = if side == "front" { -480.0 } else { 0.0 };
        for (index, offset) in [90.0, 240.0, 390.0].into_iter().enumerate() {
            pleats.push(Pleat {
                id: format!("skirt-{side}-pleat-{}", index + 1),
                name: format!("Skirt {side} pleat {}", index + 1),
                piece: piece.to_owned(),
                start: Vec2::new(x0 + offset, -120.0),
                end: Vec2::new(x0 + offset, 430.0),
                width_mm: 64.0,
                depth_mm: 28.0,
                kind: crate::pattern::PleatKind::Knife,
                count: 1,
                spacing_mm: 0.0,
                fold_direction: 1,
            });
        }
    }

    let tacks = vec![
        Tack {
            id: "tack-skirt-front-waist".to_owned(),
            name: "Skirt front waist tack".to_owned(),
            piece_a: "skirt_front".to_owned(),
            at_a: Vec2::new(-240.0, 450.0),
            target: TackTarget::Line {
                piece: "shirt_front".to_owned(),
                start: Vec2::new(-420.0, 430.0),
                end: Vec2::new(-60.0, 430.0),
            },
            release_step: None,
        },
        Tack {
            id: "tack-skirt-back-waist".to_owned(),
            name: "Skirt back waist tack".to_owned(),
            piece_a: "skirt_back".to_owned(),
            at_a: Vec2::new(240.0, 450.0),
            target: TackTarget::Line {
                piece: "shirt_back".to_owned(),
                start: Vec2::new(60.0, 430.0),
                end: Vec2::new(420.0, 430.0),
            },
            release_step: None,
        },
        Tack {
            id: "tack-collar-front".to_owned(),
            name: "Collar front tack".to_owned(),
            piece_a: "collar_front".to_owned(),
            at_a: Vec2::new(-240.0, 610.0),
            target: TackTarget::Point {
                piece: "shirt_front".to_owned(),
                at: Vec2::new(-240.0, 610.0),
            },
            release_step: None,
        },
        Tack {
            id: "tack-collar-back".to_owned(),
            name: "Collar back tack".to_owned(),
            piece_a: "collar_back".to_owned(),
            at_a: Vec2::new(240.0, 610.0),
            target: TackTarget::Point {
                piece: "shirt_back".to_owned(),
                at: Vec2::new(240.0, 610.0),
            },
            release_step: None,
        },
    ];

    Pattern {
        schema_version: SCHEMA_VERSION,
        name: name.unwrap_or("Layered outfit").to_owned(),
        units: UNITS_MM.to_owned(),
        pieces: vec![
            shirt_front,
            shirt_back,
            skirt_front,
            skirt_back,
            jacket_front,
            jacket_back,
            collar_front,
            collar_back,
        ],
        sewing,
        pins: Vec::new(),
        tacks,
        pleats,
        trims: Vec::new(),
        buttonholes: Vec::new(),

        notches: Vec::new(),
        seam_allowances: Vec::new(),
        uv_edit: None,
        annotations: Vec::new(),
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

        dart: None,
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
        assert_eq!(summary.tack_count, 0);
        assert_eq!(summary.pleat_count, 0);
        assert!("tshirt".parse::<TemplateKind>().unwrap() == TemplateKind::Tshirt);
        assert_eq!(pattern.pieces[0].id, "front");
        assert_eq!(pattern.pieces[1].id, "back");
    }

    #[test]
    fn layered_template_has_layers_pleats_tacks_and_seams() {
        let pattern = create_pattern(TemplateKind::Layered, None);
        pattern.validate().unwrap();
        let summary = pattern.summary().unwrap();
        assert_eq!(summary.piece_count, 8);
        assert_eq!(summary.sewing_count, 12);
        assert_eq!(summary.pleat_count, 6);
        assert_eq!(summary.tack_count, 4);
        assert_eq!(summary.pin_count, 0);
        let layers: Vec<i32> = pattern.pieces.iter().map(|p| p.layer).collect();
        assert_eq!(layers, vec![0, 0, 1, 1, 2, 2, 3, 3]);
        assert!("layered".parse::<TemplateKind>().unwrap() == TemplateKind::Layered);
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
