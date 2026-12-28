//! Structured pattern validation.
//!
//! [`Pattern::validate`] returns the first problem as an error. [`validation_issues`] collects
//! every problem and names the piece and outline segment that caused it, so the editor can
//! highlight the offending geometry and the CLI/MCP can report it.

use crate::error::MuslinError;
use crate::pattern::{Pattern, PatternPiece, PinTarget, TackTarget, SCHEMA_VERSION, UNITS_MM};
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;

/// One validation problem, with the piece and segment that caused it when known.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ValidationIssue {
    /// Human-readable description of the problem.
    pub message: String,
    /// Piece identifier that the problem belongs to, when known.
    #[serde(default)]
    pub piece_id: Option<String>,
    /// Outline segment identifier that the problem belongs to, when known.
    #[serde(default)]
    pub segment_id: Option<String>,
}

impl ValidationIssue {
    fn new(message: impl Into<String>, piece_id: Option<&str>, segment_id: Option<&str>) -> Self {
        Self {
            message: message.into(),
            piece_id: piece_id.map(str::to_owned),
            segment_id: segment_id.map(str::to_owned),
        }
    }
}

fn inner_message(err: &MuslinError) -> String {
    match err {
        MuslinError::InvalidPattern(message) => message.clone(),
        other => other.to_string(),
    }
}

/// Find the outline segment id mentioned in a validation message, if any.
fn segment_in_message(piece: &PatternPiece, message: &str) -> Option<String> {
    piece
        .outline
        .segments
        .iter()
        .find(|segment| message.contains(&format!("'{}'", segment.id)))
        .map(|segment| segment.id.clone())
}

/// Collect every validation problem in a pattern. An empty vector means the pattern is valid.
pub fn validation_issues(pattern: &Pattern) -> Vec<ValidationIssue> {
    let mut issues = Vec::new();
    if pattern.schema_version != SCHEMA_VERSION {
        issues.push(ValidationIssue::new(
            format!(
                "unsupported schema_version {} (expected {})",
                pattern.schema_version, SCHEMA_VERSION
            ),
            None,
            None,
        ));
    }
    if pattern.units != UNITS_MM {
        issues.push(ValidationIssue::new(
            format!(
                "unsupported units '{}' (expected '{}')",
                pattern.units, UNITS_MM
            ),
            None,
            None,
        ));
    }
    if pattern.name.trim().is_empty() {
        issues.push(ValidationIssue::new(
            "pattern name must not be empty",
            None,
            None,
        ));
    }
    if pattern.pieces.is_empty() {
        issues.push(ValidationIssue::new(
            "pattern must contain at least one piece",
            None,
            None,
        ));
    }

    let mut piece_ids = BTreeSet::new();
    for piece in &pattern.pieces {
        if !piece_ids.insert(piece.id.as_str()) {
            issues.push(ValidationIssue::new(
                format!("duplicate piece id '{}'", piece.id),
                Some(&piece.id),
                None,
            ));
        }
        if let Err(err) = piece.validate() {
            let message = inner_message(&err);
            let segment = segment_in_message(piece, &message);
            issues.push(ValidationIssue::new(
                message,
                Some(&piece.id),
                segment.as_deref(),
            ));
        }
    }

    let mut sewing_ids = BTreeSet::new();
    for sewing in &pattern.sewing {
        if sewing.id.trim().is_empty() {
            issues.push(ValidationIssue::new(
                "sewing relation id must not be empty",
                None,
                None,
            ));
        } else if !sewing_ids.insert(sewing.id.as_str()) {
            issues.push(ValidationIssue::new(
                format!("duplicate sewing relation id '{}'", sewing.id),
                None,
                None,
            ));
        }
        if sewing.stage > 999 {
            issues.push(ValidationIssue::new(
                format!("sewing '{}' stage must be at most 999", sewing.id),
                None,
                None,
            ));
        }
        if sewing.start_step == Some(0) {
            issues.push(ValidationIssue::new(
                format!("sewing '{}' start_step must be at least 1", sewing.id),
                None,
                None,
            ));
        }
        if sewing.release_step == Some(0) {
            issues.push(ValidationIssue::new(
                format!("sewing '{}' release_step must be at least 1", sewing.id),
                None,
                None,
            ));
        }
        if let (Some(start), Some(release)) = (sewing.start_step, sewing.release_step) {
            if release <= start {
                issues.push(ValidationIssue::new(
                    format!(
                        "sewing '{}' release_step ({release}) must be greater than start_step ({start})",
                        sewing.id
                    ),
                    None,
                    None,
                ));
            }
        }
        for (label, seam_ref) in [("a", &sewing.a), ("b", &sewing.b)] {
            match pattern.piece(&seam_ref.piece) {
                None => issues.push(ValidationIssue::new(
                    format!(
                        "sewing '{}' references unknown piece '{}' in seam {}",
                        sewing.id, seam_ref.piece, label
                    ),
                    Some(&seam_ref.piece),
                    None,
                )),
                Some(piece) => {
                    if piece.seam(&seam_ref.seam).is_none() {
                        issues.push(ValidationIssue::new(
                            format!(
                                "sewing '{}' references unknown seam '{}' on piece '{}'",
                                sewing.id, seam_ref.seam, seam_ref.piece
                            ),
                            Some(&seam_ref.piece),
                            None,
                        ));
                    }
                }
            }
        }
    }

    let mut pin_ids = BTreeSet::new();
    for pin in &pattern.pins {
        if pin.id.trim().is_empty() {
            issues.push(ValidationIssue::new(
                "pin group id must not be empty",
                None,
                None,
            ));
        } else if !pin_ids.insert(pin.id.as_str()) {
            issues.push(ValidationIssue::new(
                format!("duplicate pin group id '{}'", pin.id),
                None,
                None,
            ));
        }
        if pin.release_step == Some(0) {
            issues.push(ValidationIssue::new(
                format!("pin '{}' release_step must be at least 1", pin.id),
                None,
                None,
            ));
        }
        match pattern.piece(&pin.piece) {
            None => issues.push(ValidationIssue::new(
                format!("pin '{}' references unknown piece '{}'", pin.id, pin.piece),
                Some(&pin.piece),
                None,
            )),
            Some(piece) => match &pin.target {
                PinTarget::Seam { seam } => {
                    if piece.seam(seam).is_none() {
                        issues.push(ValidationIssue::new(
                            format!(
                                "pin '{}' references unknown seam '{}' on piece '{}'",
                                pin.id, seam, pin.piece
                            ),
                            Some(&pin.piece),
                            None,
                        ));
                    }
                }
                PinTarget::Point { at } => {
                    if !at.is_finite() {
                        issues.push(ValidationIssue::new(
                            format!("pin '{}' has a non-finite point", pin.id),
                            Some(&pin.piece),
                            None,
                        ));
                    }
                }
            },
        }
    }

    let mut tack_ids = BTreeSet::new();
    for tack in &pattern.tacks {
        if tack.id.trim().is_empty() {
            issues.push(ValidationIssue::new(
                "tack id must not be empty",
                None,
                None,
            ));
        } else if !tack_ids.insert(tack.id.as_str()) {
            issues.push(ValidationIssue::new(
                format!("duplicate tack id '{}'", tack.id),
                None,
                None,
            ));
        }
        if pattern.piece(&tack.piece_a).is_none() {
            issues.push(ValidationIssue::new(
                format!(
                    "tack '{}' references unknown piece '{}'",
                    tack.id, tack.piece_a
                ),
                Some(&tack.piece_a),
                None,
            ));
        }
        if !tack.at_a.is_finite() {
            issues.push(ValidationIssue::new(
                format!(
                    "tack '{}' has a non-finite point on piece '{}'",
                    tack.id, tack.piece_a
                ),
                Some(&tack.piece_a),
                None,
            ));
        }
        if tack.release_step == Some(0) {
            issues.push(ValidationIssue::new(
                format!("tack '{}' release_step must be at least 1", tack.id),
                None,
                None,
            ));
        }
        match &tack.target {
            TackTarget::Point { piece, at } => {
                if pattern.piece(piece).is_none() {
                    issues.push(ValidationIssue::new(
                        format!(
                            "tack '{}' references unknown target piece '{}'",
                            tack.id, piece
                        ),
                        Some(piece),
                        None,
                    ));
                }
                if !at.is_finite() {
                    issues.push(ValidationIssue::new(
                        format!("tack '{}' has a non-finite target point", tack.id),
                        Some(piece),
                        None,
                    ));
                }
            }
            TackTarget::Line { piece, start, end } => {
                if pattern.piece(piece).is_none() {
                    issues.push(ValidationIssue::new(
                        format!(
                            "tack '{}' references unknown target piece '{}'",
                            tack.id, piece
                        ),
                        Some(piece),
                        None,
                    ));
                }
                if !start.is_finite() || !end.is_finite() {
                    issues.push(ValidationIssue::new(
                        format!("tack '{}' has a non-finite target line", tack.id),
                        Some(piece),
                        None,
                    ));
                }
                if start.distance(*end) <= 1e-6 {
                    issues.push(ValidationIssue::new(
                        format!("tack '{}' target line has zero length", tack.id),
                        Some(piece),
                        None,
                    ));
                }
            }
            TackTarget::Edge {
                piece,
                segment,
                seam,
            } => match pattern.piece(piece) {
                None => issues.push(ValidationIssue::new(
                    format!(
                        "tack '{}' references unknown target piece '{}'",
                        tack.id, piece
                    ),
                    Some(piece),
                    None,
                )),
                Some(target_piece) => {
                    if segment.is_some() == seam.is_some() {
                        issues.push(ValidationIssue::new(
                            format!(
                                "tack '{}' edge target needs exactly one of segment or seam",
                                tack.id
                            ),
                            Some(piece),
                            None,
                        ));
                    }
                    if let Some(segment_id) = segment {
                        if target_piece.outline.segment_index(segment_id).is_none() {
                            issues.push(ValidationIssue::new(
                                format!(
                                    "tack '{}' references unknown segment '{}' on piece '{}'",
                                    tack.id, segment_id, piece
                                ),
                                Some(piece),
                                Some(segment_id),
                            ));
                        }
                    }
                    if let Some(seam_id) = seam {
                        if target_piece.seam(seam_id).is_none() {
                            issues.push(ValidationIssue::new(
                                format!(
                                    "tack '{}' references unknown seam '{}' on piece '{}'",
                                    tack.id, seam_id, piece
                                ),
                                Some(piece),
                                None,
                            ));
                        }
                    }
                }
            },
        }
    }

    let mut pleat_ids = BTreeSet::new();
    for pleat in &pattern.pleats {
        if pleat.id.trim().is_empty() {
            issues.push(ValidationIssue::new(
                "pleat id must not be empty",
                None,
                None,
            ));
        } else if !pleat_ids.insert(pleat.id.as_str()) {
            issues.push(ValidationIssue::new(
                format!("duplicate pleat id '{}'", pleat.id),
                None,
                None,
            ));
        }
        if pattern.piece(&pleat.piece).is_none() {
            issues.push(ValidationIssue::new(
                format!(
                    "pleat '{}' references unknown piece '{}'",
                    pleat.id, pleat.piece
                ),
                Some(&pleat.piece),
                None,
            ));
        }
        if !pleat.start.is_finite() || !pleat.end.is_finite() {
            issues.push(ValidationIssue::new(
                format!("pleat '{}' has a non-finite line", pleat.id),
                Some(&pleat.piece),
                None,
            ));
        }
        if pleat.start.distance(pleat.end) <= 1e-6 {
            issues.push(ValidationIssue::new(
                format!("pleat '{}' has a zero-length line", pleat.id),
                Some(&pleat.piece),
                None,
            ));
        }
        if !pleat.width_mm.is_finite() || pleat.width_mm <= 0.0 || pleat.width_mm > 500.0 {
            issues.push(ValidationIssue::new(
                format!(
                    "pleat '{}' width_mm must be finite and in (0, 500]",
                    pleat.id
                ),
                Some(&pleat.piece),
                None,
            ));
        }
        if !pleat.depth_mm.is_finite() || pleat.depth_mm <= 0.0 || pleat.depth_mm > 200.0 {
            issues.push(ValidationIssue::new(
                format!(
                    "pleat '{}' depth_mm must be finite and in (0, 200]",
                    pleat.id
                ),
                Some(&pleat.piece),
                None,
            ));
        }
        if pleat.count == 0 || pleat.count > 64 {
            issues.push(ValidationIssue::new(
                format!("pleat '{}' count must be between 1 and 64", pleat.id),
                Some(&pleat.piece),
                None,
            ));
        }
        if !pleat.spacing_mm.is_finite() || pleat.spacing_mm < 0.0 || pleat.spacing_mm > 500.0 {
            issues.push(ValidationIssue::new(
                format!(
                    "pleat '{}' spacing_mm must be finite and in [0, 500]",
                    pleat.id
                ),
                Some(&pleat.piece),
                None,
            ));
        }
        if !(-1..=1).contains(&pleat.fold_direction) {
            issues.push(ValidationIssue::new(
                format!("pleat '{}' fold_direction must be -1, 0, or 1", pleat.id),
                Some(&pleat.piece),
                None,
            ));
        }
    }

    let mut trim_ids = BTreeSet::new();
    for trim in &pattern.trims {
        if trim.id.trim().is_empty() {
            issues.push(ValidationIssue::new(
                "trim id must not be empty",
                None,
                None,
            ));
        } else if !trim_ids.insert(trim.id.as_str()) {
            issues.push(ValidationIssue::new(
                format!("duplicate trim id '{}'", trim.id),
                None,
                None,
            ));
        }
        if !trim.spacing_mm.is_finite() || trim.spacing_mm < 0.5 || trim.spacing_mm > 1000.0 {
            issues.push(ValidationIssue::new(
                format!(
                    "trim '{}' spacing_mm must be finite and in [0.5, 1000]",
                    trim.id
                ),
                Some(&trim.piece),
                None,
            ));
        }
        if !trim.size_mm.is_finite() || trim.size_mm < 0.5 || trim.size_mm > 200.0 {
            issues.push(ValidationIssue::new(
                format!(
                    "trim '{}' size_mm must be finite and in [0.5, 200]",
                    trim.id
                ),
                Some(&trim.piece),
                None,
            ));
        }
        if !trim.offset_mm.is_finite() || trim.offset_mm.abs() > 200.0 {
            issues.push(ValidationIssue::new(
                format!(
                    "trim '{}' offset_mm must be finite and within [-200, 200]",
                    trim.id
                ),
                Some(&trim.piece),
                None,
            ));
        }
        if !trim.start_mm.is_finite() || trim.start_mm < 0.0 || trim.start_mm > 100_000.0 {
            issues.push(ValidationIssue::new(
                format!("trim '{}' start_mm must be finite and at least 0", trim.id),
                Some(&trim.piece),
                None,
            ));
        }
        match pattern.piece(&trim.piece) {
            None => issues.push(ValidationIssue::new(
                format!(
                    "trim '{}' references unknown piece '{}'",
                    trim.id, trim.piece
                ),
                Some(&trim.piece),
                None,
            )),
            Some(piece) => match &trim.attachment {
                crate::pattern::TrimAttachment::Seam { seam } => {
                    if piece.seam(seam).is_none() {
                        issues.push(ValidationIssue::new(
                            format!(
                                "trim '{}' references unknown seam '{}' on piece '{}'",
                                trim.id, seam, trim.piece
                            ),
                            Some(&trim.piece),
                            None,
                        ));
                    }
                }
                crate::pattern::TrimAttachment::InternalLine { line } => {
                    if !piece
                        .internal_lines
                        .iter()
                        .any(|candidate| candidate.id == *line)
                    {
                        issues.push(ValidationIssue::new(
                            format!(
                                "trim '{}' references unknown internal line '{}' on piece '{}'",
                                trim.id, line, trim.piece
                            ),
                            Some(&trim.piece),
                            None,
                        ));
                    }
                }
            },
        }
        if !trim.open_fraction.is_finite() || !(0.0..=1.0).contains(&trim.open_fraction) {
            issues.push(ValidationIssue::new(
                format!("trim '{}' open_fraction must be in [0, 1]", trim.id),
                Some(&trim.piece),
                None,
            ));
        }
        if let Some(buttonhole) = &trim.buttonhole {
            if trim.kind != crate::pattern::TrimKind::Button {
                issues.push(ValidationIssue::new(
                    format!(
                        "trim '{}' has a buttonhole reference but is not a button",
                        trim.id
                    ),
                    Some(&trim.piece),
                    None,
                ));
            }
            if !pattern
                .buttonholes
                .iter()
                .any(|hole| hole.id == *buttonhole)
            {
                issues.push(ValidationIssue::new(
                    format!(
                        "trim '{}' references unknown buttonhole '{}'",
                        trim.id, buttonhole
                    ),
                    Some(&trim.piece),
                    None,
                ));
            }
        }
    }

    let mut buttonhole_ids = BTreeSet::new();
    for hole in &pattern.buttonholes {
        if hole.id.trim().is_empty() {
            issues.push(ValidationIssue::new(
                "buttonhole id must not be empty",
                None,
                None,
            ));
        } else if !buttonhole_ids.insert(hole.id.as_str()) {
            issues.push(ValidationIssue::new(
                format!("duplicate buttonhole id '{}'", hole.id),
                None,
                None,
            ));
        }
        if pattern.piece(&hole.piece).is_none() {
            issues.push(ValidationIssue::new(
                format!(
                    "buttonhole '{}' references unknown piece '{}'",
                    hole.id, hole.piece
                ),
                Some(&hole.piece),
                None,
            ));
        }
        if !hole.at.is_finite() {
            issues.push(ValidationIssue::new(
                format!("buttonhole '{}' has a non-finite position", hole.id),
                Some(&hole.piece),
                None,
            ));
        }
        if !hole.angle_deg.is_finite() {
            issues.push(ValidationIssue::new(
                format!("buttonhole '{}' angle_deg must be finite", hole.id),
                Some(&hole.piece),
                None,
            ));
        }
        if !hole.length_mm.is_finite() || hole.length_mm < 2.0 || hole.length_mm > 100.0 {
            issues.push(ValidationIssue::new(
                format!(
                    "buttonhole '{}' length_mm must be finite and in [2, 100]",
                    hole.id
                ),
                Some(&hole.piece),
                None,
            ));
        }
    }

    if let Err(message) = crate::markings::validate_markings(pattern) {
        issues.push(ValidationIssue::new(message, None, None));
    }
    issues
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pattern::SegmentGeometry;
    use crate::templates::{create_pattern, TemplateKind};

    #[test]
    fn valid_templates_have_no_issues() {
        for kind in [
            TemplateKind::Drape,
            TemplateKind::Panel,
            TemplateKind::Tshirt,
            TemplateKind::Layered,
        ] {
            let pattern = create_pattern(kind, None);
            assert!(
                validation_issues(&pattern).is_empty(),
                "{kind:?} has issues: {:?}",
                validation_issues(&pattern)
            );
        }
    }

    #[test]
    fn zero_length_segment_names_piece_and_segment() {
        let mut pattern = create_pattern(TemplateKind::Panel, None);
        let piece_id = pattern.pieces[0].id.clone();
        let start = pattern.pieces[0].outline.start;
        let segment_id = pattern.pieces[0].outline.segments[0].id.clone();
        pattern.pieces[0].outline.segments[0].geometry = SegmentGeometry::Line { to: start };
        let issues = validation_issues(&pattern);
        assert_eq!(issues.len(), 1);
        assert_eq!(issues[0].piece_id.as_deref(), Some(piece_id.as_str()));
        assert_eq!(issues[0].segment_id.as_deref(), Some(segment_id.as_str()));
        assert!(issues[0].message.contains("zero length"));
        assert!(pattern.validate().is_err());
    }

    #[test]
    fn unknown_seam_segment_names_piece() {
        let mut pattern = create_pattern(TemplateKind::Panel, None);
        let piece_id = pattern.pieces[0].id.clone();
        pattern.pieces[0].seam_lines[0]
            .segment_ids
            .push("missing_segment".to_owned());
        let issues = validation_issues(&pattern);
        assert!(!issues.is_empty());
        assert_eq!(issues[0].piece_id.as_deref(), Some(piece_id.as_str()));
        assert!(issues[0].message.contains("missing_segment"));
    }

    #[test]
    fn multiple_issues_are_collected() {
        let mut pattern = create_pattern(TemplateKind::Panel, None);
        pattern.name = String::new();
        pattern.pieces[0].seam_lines.push(crate::pattern::SeamLine {
            id: "broken".to_owned(),
            name: "Broken".to_owned(),
            segment_ids: vec!["nope".to_owned()],
        });
        pattern.sewing.push(crate::pattern::SewingRelation {
            id: "bad".to_owned(),
            name: "Bad".to_owned(),
            a: crate::pattern::SeamRef {
                piece: "ghost".to_owned(),
                seam: "x".to_owned(),
            },
            b: crate::pattern::SeamRef {
                piece: pattern.pieces[0].id.clone(),
                seam: "bottom".to_owned(),
            },
            reverse_b: false,
            ease: None,
            stage: 0,
            start_step: None,
            release_step: None,
        });
        let issues = validation_issues(&pattern);
        assert!(issues.len() >= 3, "expected at least 3 issues: {issues:?}");
        assert!(issues.iter().any(|issue| issue.message.contains("name")));
        assert!(issues.iter().any(|issue| issue.message.contains("ghost")));
        assert!(issues.iter().any(|issue| issue.message.contains("nope")));
    }

    #[test]
    fn open_outline_is_reported_with_piece() {
        let mut pattern = create_pattern(TemplateKind::Panel, None);
        let piece_id = pattern.pieces[0].id.clone();
        pattern.pieces[0].outline.closed = false;
        let issues = validation_issues(&pattern);
        let issue = issues
            .iter()
            .find(|issue| issue.message.contains("must be closed"))
            .expect("open outline issue");
        assert_eq!(issue.piece_id.as_deref(), Some(piece_id.as_str()));
    }

    #[test]
    fn bad_sewing_relation_is_reported_with_piece() {
        let mut pattern = create_pattern(TemplateKind::Panel, None);
        let piece_id = pattern.pieces[0].id.clone();
        pattern.sewing.push(crate::pattern::SewingRelation {
            id: "bad-sew".to_owned(),
            name: "Bad relation".to_owned(),
            a: crate::pattern::SeamRef {
                piece: piece_id.clone(),
                seam: "missing_seam".to_owned(),
            },
            b: crate::pattern::SeamRef {
                piece: piece_id.clone(),
                seam: "missing_other".to_owned(),
            },
            reverse_b: false,
            ease: None,
            stage: 0,
            start_step: None,
            release_step: None,
        });
        let issues = validation_issues(&pattern);
        let issue = issues
            .iter()
            .find(|issue| issue.message.contains("unknown seam 'missing_seam'"))
            .expect("bad sewing issue");
        assert_eq!(issue.piece_id.as_deref(), Some(piece_id.as_str()));
        assert!(issues
            .iter()
            .any(|issue| issue.message.contains("unknown seam 'missing_other'")));
    }

    #[test]
    fn invalid_internal_line_is_reported_with_piece() {
        let mut pattern = create_pattern(TemplateKind::Panel, None);
        let piece_id = pattern.pieces[0].id.clone();
        pattern.pieces[0]
            .internal_lines
            .push(crate::pattern::InternalLine {
                id: "empty-line".to_owned(),
                name: "Empty line".to_owned(),
                kind: crate::pattern::InternalLineKind::Guide,
                path: crate::pattern::BezierPath {
                    start: crate::math::Vec2::new(0.0, 0.0),
                    segments: Vec::new(),
                    closed: false,
                },
                dart: None,
            });
        let issues = validation_issues(&pattern);
        let issue = issues
            .iter()
            .find(|issue| issue.message.contains("internal line 'empty-line'"))
            .expect("invalid internal line issue");
        assert!(issue.message.contains("has no segments"));
        assert_eq!(issue.piece_id.as_deref(), Some(piece_id.as_str()));
    }
}
