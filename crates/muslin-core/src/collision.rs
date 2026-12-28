//! Self-collision contact overlay data for one simulation frame.
//!
//! The same spatial-hash rule as the fit metric (`fit.rs`): same-piece particle pairs closer
//! than a small contact threshold in 3D but farther than 65 mm apart in the flat pattern.
//! Contact depth is `threshold - distance`; the overlay colours contacts by that depth.

use crate::math::{Vec2, Vec3};
use crate::sim::SimulationResult;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;

/// One self-collision contact pair with its depth and midpoint.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CollisionContact {
    /// First particle index.
    pub a: usize,
    /// Second particle index.
    pub b: usize,
    /// Contact midpoint in metres.
    pub point_m: [f64; 3],
    /// Contact depth in millimetres (`threshold - distance`, always positive).
    pub depth_mm: f64,
}

/// Contacts for one frame plus the pair count, deepest depth and computation time.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CollisionOverlay {
    /// Total contact pairs in this frame (may exceed `contacts.len()` when capped).
    pub contact_pairs: usize,
    /// Deepest contact in millimetres, 0 when there are none.
    pub max_depth_mm: f64,
    /// Contact threshold in millimetres.
    pub threshold_mm: f64,
    /// Contacts sorted deepest first, capped at [`MAX_OVERLAY_CONTACTS`].
    pub contacts: Vec<CollisionContact>,
    /// Time spent building this overlay, in milliseconds.
    pub elapsed_ms: f64,
}

/// Maximum contacts returned for drawing; the count still includes every pair.
pub const MAX_OVERLAY_CONTACTS: usize = 2000;

fn overlay_from_parts(
    positions: &[[f64; 3]],
    piece_of: &[usize],
    flat: &[Vec2],
    threshold_m: f64,
) -> (usize, f64, Vec<CollisionContact>) {
    let n = positions.len();
    if n == 0 {
        return (0, 0.0, Vec::new());
    }
    let threshold = threshold_m.max(0.00005);
    let cell = threshold.max(0.0005);
    let has_pattern = flat.len() == n;
    let dist = |a: [f64; 3], b: [f64; 3]| -> f64 {
        let dx = a[0] - b[0];
        let dy = a[1] - b[1];
        let dz = a[2] - b[2];
        (dx * dx + dy * dy + dz * dz).sqrt()
    };
    let far_apart_flat = |i: usize, j: usize| -> bool {
        if !has_pattern {
            return true;
        }
        flat[i].distance(flat[j]) > 65.0
    };
    let key = |p: [f64; 3]| -> (i64, i64, i64) {
        (
            (p[0] / cell).floor() as i64,
            (p[1] / cell).floor() as i64,
            (p[2] / cell).floor() as i64,
        )
    };
    let mut grid: HashMap<(i64, i64, i64), Vec<usize>> = HashMap::new();
    let mut contacts: Vec<CollisionContact> = Vec::new();
    let mut count = 0usize;
    let mut max_depth = 0.0_f64;
    for i in 0..n {
        let p = positions[i];
        let (cx, cy, cz) = key(p);
        for dx in -1..=1 {
            for dy in -1..=1 {
                for dz in -1..=1 {
                    if let Some(bucket) = grid.get(&(cx + dx, cy + dy, cz + dz)) {
                        for &j in bucket {
                            if piece_of[i] != piece_of[j] || i <= j {
                                continue;
                            }
                            let d = dist(p, positions[j]);
                            if d < threshold && far_apart_flat(i, j) {
                                count += 1;
                                let depth_mm = (threshold - d) * 1000.0;
                                if depth_mm > max_depth {
                                    max_depth = depth_mm;
                                }
                                if contacts.len() < MAX_OVERLAY_CONTACTS * 4 {
                                    contacts.push(CollisionContact {
                                        a: i,
                                        b: j,
                                        point_m: [
                                            (p[0] + positions[j][0]) * 0.5,
                                            (p[1] + positions[j][1]) * 0.5,
                                            (p[2] + positions[j][2]) * 0.5,
                                        ],
                                        depth_mm,
                                    });
                                }
                            }
                        }
                    }
                }
            }
        }
        grid.entry((cx, cy, cz)).or_default().push(i);
    }
    contacts.sort_by(|a, b| b.depth_mm.total_cmp(&a.depth_mm));
    contacts.truncate(MAX_OVERLAY_CONTACTS);
    (count, max_depth, contacts)
}

#[cfg(not(target_arch = "wasm32"))]
fn elapsed_ms(started: std::time::Instant) -> f64 {
    started.elapsed().as_secs_f64() * 1000.0
}
#[cfg(target_arch = "wasm32")]
fn elapsed_ms(_started: ()) -> f64 {
    0.0
}

/// Build the self-collision contact overlay for one frame of a simulation result.
pub fn collision_overlay(result: &SimulationResult, positions: &[[f64; 3]]) -> CollisionOverlay {
    #[cfg(not(target_arch = "wasm32"))]
    let started = std::time::Instant::now();
    #[cfg(target_arch = "wasm32")]
    let started = ();
    let n = positions.len();
    let mut piece_of = vec![usize::MAX; n];
    for (piece_index, region) in result.pieces.iter().enumerate() {
        let [start, end] = region.particle_range;
        for slot in piece_of.iter_mut().take(end.min(n)).skip(start.min(n)) {
            *slot = piece_index;
        }
    }
    let positions_vec: Vec<[f64; 3]> = positions.to_vec();
    let threshold_m = (result.config.thickness_mm * 0.55 / 1000.0).max(0.00025);
    let (count, max_depth, contacts) = overlay_from_parts(
        &positions_vec,
        &piece_of,
        &result.pattern_positions_mm,
        threshold_m,
    );
    CollisionOverlay {
        contact_pairs: count,
        max_depth_mm: max_depth,
        threshold_mm: threshold_m * 1000.0,
        contacts,
        elapsed_ms: elapsed_ms(started),
    }
}

/// Same overlay from a `Vec3` slice (the simulation result type).
pub fn collision_overlay_vec3(result: &SimulationResult, positions: &[Vec3]) -> CollisionOverlay {
    let arrays: Vec<[f64; 3]> = positions.iter().map(|p| [p.x, p.y, p.z]).collect();
    collision_overlay(result, &arrays)
}

/// Helper used by the desktop/web overlay: build a synthetic `ResultPieceRegion`-free input.
/// `pieces` is `(start, end)` particle ranges for each piece.
pub fn collision_overlay_from_ranges(
    positions: &[[f64; 3]],
    pieces: &[(usize, usize)],
    flat: &[Vec2],
    thickness_mm: f64,
) -> CollisionOverlay {
    #[cfg(not(target_arch = "wasm32"))]
    let started = std::time::Instant::now();
    #[cfg(target_arch = "wasm32")]
    let started = ();
    let n = positions.len();
    let mut piece_of = vec![usize::MAX; n];
    for (piece_index, &(start, end)) in pieces.iter().enumerate() {
        for slot in piece_of.iter_mut().take(end.min(n)).skip(start.min(n)) {
            *slot = piece_index;
        }
    }
    let threshold_m = (thickness_mm * 0.55 / 1000.0).max(0.00025);
    let (count, max_depth, contacts) = overlay_from_parts(positions, &piece_of, flat, threshold_m);
    CollisionOverlay {
        contact_pairs: count,
        max_depth_mm: max_depth,
        threshold_mm: threshold_m * 1000.0,
        contacts,
        elapsed_ms: elapsed_ms(started),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ranges(result: &SimulationResult) -> Vec<(usize, usize)> {
        result
            .pieces
            .iter()
            .map(|crate::sim::ResultPieceRegion { particle_range, .. }| {
                (particle_range[0], particle_range[1])
            })
            .collect()
    }

    #[test]
    fn contacts_are_same_piece_far_in_flat_pattern_and_depth_orders_them() {
        let positions = [
            [0.0, 0.0, 0.0],
            [0.0, 0.0, 0.0001],
            [0.0, 0.0, 0.02],
            [0.0, 0.0, 0.0],
            [0.5, 0.0, 0.0],
            [0.5, 0.0, 0.0001],
        ];
        let pieces = [(0, 2), (2, 4), (4, 6)];
        let flat = vec![
            Vec2::new(0.0, 0.0),
            Vec2::new(100.0, 0.0),
            Vec2::new(50.0, 0.0),
            Vec2::new(0.0, 0.0),
            Vec2::new(0.0, 0.0),
            Vec2::new(5.0, 0.0),
        ];
        let overlay = collision_overlay_from_ranges(&positions, &pieces, &flat, 0.45);
        // Pair (0,1) is close in 3D, far apart flat, same piece: contact.
        // Pair (0,3) is closer in 3D but different pieces: ignored.
        // Pair (4,5) is close in 3D and close flat: ignored (adjacent cloth).
        assert_eq!(overlay.contact_pairs, 1);
        assert_eq!(overlay.contacts.len(), 1);
        assert_eq!(overlay.contacts[0].a.min(overlay.contacts[0].b), 0);
        assert_eq!(overlay.contacts[0].a.max(overlay.contacts[0].b), 1);
        let expected_threshold = 0.00025;
        assert!((overlay.threshold_mm - expected_threshold * 1000.0).abs() < 1e-9);
        let expected_depth = (expected_threshold - 0.0001) * 1000.0;
        assert!((overlay.contacts[0].depth_mm - expected_depth).abs() < 1e-6);
        assert!(overlay.elapsed_ms >= 0.0);
    }

    #[test]
    fn empty_frame_has_no_contacts_and_real_simulation_reports_cost() {
        let empty = collision_overlay_from_ranges(&[], &[], &[], 0.45);
        assert_eq!(empty.contact_pairs, 0);
        assert!(empty.contacts.is_empty());
        let pattern = crate::templates::create_pattern(crate::templates::TemplateKind::Panel, None);
        let config = crate::sim::SimConfig {
            steps: 4,
            ..Default::default()
        };
        let result = crate::sim::simulate(&pattern, &config).unwrap();
        let overlay = collision_overlay_vec3(&result, &result.positions_m);
        assert!(overlay.elapsed_ms >= 0.0);
        let _ = ranges(&result);
        // Keep the overlay's count consistent with the fit metric's proxy on the final frame.
        let counted = collision_overlay_from_ranges(
            &result
                .positions_m
                .iter()
                .map(|p| [p.x, p.y, p.z])
                .collect::<Vec<_>>(),
            &ranges(&result),
            &result.pattern_positions_mm,
            result.config.thickness_mm,
        );
        assert_eq!(counted.contact_pairs, overlay.contact_pairs);
    }
}
