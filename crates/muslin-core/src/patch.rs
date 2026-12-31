//! Pattern repair and validation gate.
//!
//! Generated and traced patterns pass through [`repair_and_validate`] before they leave the
//! core. Invalid pieces, sewing relations, pins, tacks, and pleats are repaired or removed and
//! every change is recorded. If a valid pattern cannot be produced, an error is returned; an
//! invalid pattern is never emitted.

use crate::error::{MuslinError, Result};
use crate::pattern::{Pattern, SCHEMA_VERSION, UNITS_MM};
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;

/// Summary of the validation gate for a draft pattern.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ValidationReport {
    /// Always true for a draft that reached the caller.
    pub validated: bool,
    /// Number of pieces that passed validation.
    pub piece_count: usize,
    /// Number of sewing relations that passed validation.
    pub sewing_count: usize,
    /// Repairs applied during validation.
    pub repairs: Vec<String>,
}

fn piece_alone_is_valid(pattern: &Pattern, piece_index: usize) -> std::result::Result<(), String> {
    let mut probe = Pattern {
        schema_version: SCHEMA_VERSION,
        name: "probe".to_owned(),
        units: UNITS_MM.to_owned(),
        pieces: vec![pattern.pieces[piece_index].clone()],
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
    };
    probe.schema_version = pattern.schema_version;
    probe.units = pattern.units.clone();
    probe.validate().map_err(|err| err.to_string())
}

/// Repair a pattern into schema-valid form and return a list of repairs.
pub fn repair_and_validate(pattern: &mut Pattern) -> Result<Vec<String>> {
    let mut repairs = Vec::new();
    if pattern.schema_version != SCHEMA_VERSION {
        repairs.push(format!(
            "schema_version {} replaced with {}",
            pattern.schema_version, SCHEMA_VERSION
        ));
        pattern.schema_version = SCHEMA_VERSION;
    }
    if pattern.units != UNITS_MM {
        repairs.push(format!(
            "units '{}' replaced with '{}'",
            pattern.units, UNITS_MM
        ));
        pattern.units = UNITS_MM.to_owned();
    }
    if pattern.name.trim().is_empty() {
        pattern.name = "Generated pattern".to_owned();
        repairs.push("empty pattern name replaced".to_owned());
    }

    // 1. Pieces: drop duplicates and invalid outlines, seams, and internal lines.
    let mut seen_piece_ids = BTreeSet::new();
    let mut kept_pieces = Vec::new();
    let old_pieces = std::mem::take(&mut pattern.pieces);
    for piece in old_pieces {
        if !seen_piece_ids.insert(piece.id.clone()) {
            repairs.push(format!("dropped duplicate piece '{}'", piece.id));
            continue;
        }
        if piece.id.trim().is_empty() {
            repairs.push("dropped piece with empty id".to_owned());
            continue;
        }
        pattern.pieces.push(piece);
        let index = pattern.pieces.len() - 1;
        if let Err(err) = piece_alone_is_valid(pattern, index) {
            let piece = pattern.pieces.pop().unwrap();
            repairs.push(format!("dropped invalid piece '{}': {err}", piece.id));
            continue;
        }
        kept_pieces.push(pattern.pieces.pop().unwrap());
    }
    pattern.pieces = kept_pieces;
    if pattern.pieces.is_empty() {
        return Err(MuslinError::InvalidPattern(
            "pattern has no valid pieces after repair".to_owned(),
        ));
    }

    // 2. Sewing relations: keep only those that reference existing pieces and seams with unique
    // ids. Duplicate pairs are removed.
    let mut valid_sewing = Vec::new();
    let mut sewing_ids = BTreeSet::new();
    let mut sewing_pairs = BTreeSet::new();
    for relation in pattern.sewing.drain(..) {
        let valid = relation.a.piece != relation.b.piece || relation.a.seam != relation.b.seam;
        let piece_has = |piece_id: &str, seam_id: &str| {
            pattern
                .pieces
                .iter()
                .find(|p| p.id == piece_id)
                .is_some_and(|p| p.seam(seam_id).is_some())
        };
        if relation.id.trim().is_empty() {
            repairs.push("dropped sewing relation with empty id".to_owned());
            continue;
        }
        if !valid {
            repairs.push(format!("dropped self-sewing relation '{}'", relation.id));
            continue;
        }
        if !piece_has(&relation.a.piece, &relation.a.seam)
            || !piece_has(&relation.b.piece, &relation.b.seam)
        {
            repairs.push(format!(
                "dropped sewing relation '{}' referencing a missing piece or seam",
                relation.id
            ));
            continue;
        }
        if !sewing_ids.insert(relation.id.clone()) {
            repairs.push(format!(
                "dropped duplicate sewing relation id '{}'",
                relation.id
            ));
            continue;
        }
        let forward = (
            relation.a.piece.clone(),
            relation.a.seam.clone(),
            relation.b.piece.clone(),
            relation.b.seam.clone(),
        );
        let backward = (
            relation.b.piece.clone(),
            relation.b.seam.clone(),
            relation.a.piece.clone(),
            relation.a.seam.clone(),
        );
        if sewing_pairs.contains(&forward) || sewing_pairs.contains(&backward) {
            repairs.push(format!(
                "dropped duplicate sewing relation '{}'",
                relation.id
            ));
            continue;
        }
        sewing_pairs.insert(forward);
        valid_sewing.push(relation);
    }
    pattern.sewing = valid_sewing;

    // 3. Pins, tacks, and pleats: drop entries that reference missing pieces or seams.
    let mut pin_ids = BTreeSet::new();
    pattern.pins.retain(|pin| {
        let exists = pattern.pieces.iter().any(|p| p.id == pin.piece);
        let seam_ok = match &pin.target {
            crate::pattern::PinTarget::Seam { seam } => pattern
                .pieces
                .iter()
                .find(|p| p.id == pin.piece)
                .is_some_and(|p| p.seam(seam).is_some()),
            crate::pattern::PinTarget::Point { .. } => true,
        };
        let keep = exists && seam_ok && pin_ids.insert(pin.id.clone());
        if !keep {
            repairs.push(format!("dropped invalid pin '{}'", pin.id));
        }
        keep
    });
    let mut tack_ids = BTreeSet::new();
    pattern.tacks.retain(|tack| {
        let a_ok = pattern.pieces.iter().any(|p| p.id == tack.piece_a);
        let b_ok = match &tack.target {
            crate::pattern::TackTarget::Point { piece, .. }
            | crate::pattern::TackTarget::Line { piece, .. }
            | crate::pattern::TackTarget::Edge { piece, .. } => {
                pattern.pieces.iter().any(|p| p.id == *piece)
            }
        };
        let keep = a_ok && b_ok && tack_ids.insert(tack.id.clone());
        if !keep {
            repairs.push(format!("dropped invalid tack '{}'", tack.id));
        }
        keep
    });
    let mut pleat_ids = BTreeSet::new();
    pattern.pleats.retain(|pleat| {
        let piece_ok = pattern.pieces.iter().any(|p| p.id == pleat.piece);
        let keep = piece_ok && pleat_ids.insert(pleat.id.clone());
        if !keep {
            repairs.push(format!("dropped invalid pleat '{}'", pleat.id));
        }
        keep
    });

    // 4. Final gate. If a relation is still structurally invalid, remove optional collections
    // one by one until the pattern validates.
    if let Err(first_err) = pattern.validate() {
        repairs.push(format!(
            "validation failed after cleanup ({first_err}); dropping optional relations"
        ));
        pattern.pleats.clear();
        pattern.tacks.clear();
        pattern.pins.clear();
        if pattern.validate().is_err() {
            pattern.sewing.clear();
        }
        pattern.validate().map_err(|err| {
            MuslinError::InvalidPattern(format!(
                "could not repair pattern into a valid state: {err}"
            ))
        })?;
    }
    Ok(repairs)
}
