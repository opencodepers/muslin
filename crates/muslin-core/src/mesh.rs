//! Cloth mesh generation from pattern pieces.
//!
//! Each piece is flattened and resampled along its outline, interior lattice points are added,
//! and a constrained Delaunay triangulation is built with the outline as constrained edges.
//! Stretch edges come from triangle edges; bend edges connect the two opposite vertices across
//! every interior edge. Sewing relations become zero-length stitch constraints between
//! resampled seam boundary particles.

use crate::error::{MuslinError, Result};
use crate::geom2d::{
    clean_ring, distance_point_to_polygon, is_simple_polygon, point_in_polygon, polygon_area,
    polygon_centroid, polyline_length, sample_polyline,
};
use crate::math::{Vec2, Vec3};
#[allow(clippy::type_complexity)]
type PleatFold = (Vec2, Vec2, f64, f64, PleatKind, u32, f64, i32);

use crate::pattern::{
    Buttonhole, InternalLineKind, Pattern, PatternPiece, PinTarget, PleatKind, TackTarget, Trim,
    TrimKind,
};
use crate::trims::{
    build_buttonhole_mesh, build_trim_mesh, TrimBinding, TrimBodyKind, TrimColliderKind,
};
use serde::{Deserialize, Serialize};
use spade::{ConstrainedDelaunayTriangulation, Point2, Triangulation};
use std::collections::{BTreeMap, BTreeSet};
use std::ops::Range;

/// Meshing parameters. All lengths are in millimetres.
#[derive(Clone, Debug, PartialEq)]
pub struct MeshConfig {
    /// Target spacing of boundary samples and interior lattice points.
    pub spacing_mm: f64,
    /// Maximum flattening error for cubic Bezier curves.
    pub flatten_tolerance_mm: f64,
}

impl Default for MeshConfig {
    fn default() -> Self {
        Self {
            spacing_mm: 25.0,
            flatten_tolerance_mm: 0.2,
        }
    }
}

impl MeshConfig {
    /// Check that meshing parameters are in a supported range.
    pub fn validate(&self) -> Result<()> {
        if !self.spacing_mm.is_finite() || !(2.0..=200.0).contains(&self.spacing_mm) {
            return Err(MuslinError::Mesh(
                "spacing_mm must be a finite number between 2 and 200".to_owned(),
            ));
        }
        if !self.flatten_tolerance_mm.is_finite()
            || !(0.01..=2.0).contains(&self.flatten_tolerance_mm)
        {
            return Err(MuslinError::Mesh(
                "flatten_tolerance_mm must be a finite number between 0.01 and 2".to_owned(),
            ));
        }
        if self.flatten_tolerance_mm > self.spacing_mm * 0.25 {
            return Err(MuslinError::Mesh(
                "flatten_tolerance_mm must not exceed one quarter of spacing_mm".to_owned(),
            ));
        }
        Ok(())
    }
}

/// Mesh statistics for one piece.
#[derive(Clone, Debug)]
pub struct PieceRegion {
    /// Piece identifier.
    pub piece_id: String,
    /// Piece display name.
    pub name: String,
    /// Particle index range in the topology's pattern-space positions.
    pub particle_range: Range<usize>,
    /// Triangle index range in the topology's triangle list.
    pub triangle_range: Range<usize>,
    /// Polygon centroid in pattern millimetres.
    pub pattern_center_mm: Vec2,
    /// Flattened polygon area in square metres.
    pub area_m2: f64,
}

/// Report for one sewing relation after meshing.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SewingMeshReport {
    /// Sewing relation identifier.
    pub id: String,
    /// Sewing relation name.
    pub name: String,
    /// First piece identifier.
    pub piece_a: String,
    /// First seam identifier.
    pub seam_a: String,
    /// Second piece identifier.
    pub piece_b: String,
    /// Second seam identifier.
    pub seam_b: String,
    /// Whether seam B was reversed.
    pub reverse_b: bool,
    /// Sewing stage of the relation (0 is the first stage).
    #[serde(default)]
    pub stage: u32,
    /// Explicit first step, when set.
    #[serde(default)]
    pub start_step: Option<usize>,
    /// Explicit release step, when set.
    #[serde(default)]
    pub release_step: Option<usize>,
    /// Arc length of seam A in millimetres.
    pub length_a_mm: f64,
    /// Arc length of seam B in millimetres.
    pub length_b_mm: f64,
    /// Number of stitch constraints created for this relation.
    pub stitch_constraints: usize,
    /// Absorber choice stored on the relation (ease or gathering), when set.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ease: Option<crate::pattern::SeamEase>,
    /// Smallest stitch spacing along seam A between matched particles, in millimetres.
    #[serde(default)]
    pub spacing_a_min_mm: f64,
    /// Largest stitch spacing along seam A between matched particles, in millimetres.
    #[serde(default)]
    pub spacing_a_max_mm: f64,
    /// Mean stitch spacing along seam A between matched particles, in millimetres.
    #[serde(default)]
    pub spacing_a_mean_mm: f64,
    /// Smallest stitch spacing along seam B between matched particles, in millimetres.
    #[serde(default)]
    pub spacing_b_min_mm: f64,
    /// Largest stitch spacing along seam B between matched particles, in millimetres.
    #[serde(default)]
    pub spacing_b_max_mm: f64,
    /// Mean stitch spacing along seam B between matched particles, in millimetres.
    #[serde(default)]
    pub spacing_b_mean_mm: f64,
}

/// Resolved target of a tack constraint between two particles (or a particle and a line).
#[derive(Clone, Debug, PartialEq)]
pub enum TackTargetPair {
    /// Pin particle A to particle B.
    Point(usize),
    /// Pin particle A to the nearest point on the segment between particles B0 and B1.
    Line(usize, usize),
}

/// One resolved tack constraint.
#[derive(Clone, Debug, PartialEq)]
pub struct TackPair {
    /// Particle on the moving piece.
    pub a: usize,
    /// Target on the other piece.
    pub target: TackTargetPair,
}

/// Particle chain for one seam line, used by 3D inspection overlays.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SeamParticleChain {
    /// Piece identifier.
    pub piece: String,
    /// Seam line identifier on that piece.
    pub seam: String,
    /// Global particle indices along the seam, in seam direction.
    pub particles: Vec<usize>,
}

/// A pattern notch mapped to a cloth particle.
#[derive(Clone, Debug, PartialEq)]
pub struct NotchParticle {
    /// Notch identifier.
    pub notch: String,
    /// Piece identifier that owns the notch.
    pub piece: String,
    /// Global cloth particle index at the notch position.
    pub particle: usize,
    /// Optional matching label.
    pub label: Option<String>,
    /// Notch shape.
    pub kind: crate::pattern::NotchKind,
    /// Pattern-space position in millimetres.
    pub position_mm: Vec2,
}

/// One trim's mesh and its bindings to cloth triangles.
#[derive(Clone, Debug, PartialEq)]
pub struct BuiltTrim {
    /// Trim specification (id, kind, material, placement).
    pub spec: Trim,
    /// Trim body triangles.
    pub triangles: Vec<[u32; 3]>,
    /// Thread and accent triangles (thread bars, zipper teeth and pull).
    pub thread_triangles: Vec<[u32; 3]>,
    /// One binding per trim vertex, referencing global cloth triangles.
    pub bindings: Vec<TrimBinding>,
    /// Bound collision volumes for the trim.
    pub colliders: Vec<BuiltTrimCollider>,
    /// Rigid hardware bodies bound to the cloth surface (buttons, zipper slider, pull).
    pub bodies: Vec<BuiltTrimBody>,
    /// Per-tooth zipper states for the result JSON.
    pub teeth: Vec<BuiltTrimTooth>,
}

/// A rigid trim body bound to an anchor on the cloth.
#[derive(Clone, Debug, PartialEq)]
pub struct BuiltTrimBody {
    /// Button, slider, or pull.
    pub kind: TrimBodyKind,
    /// Anchor binding on the cloth triangle under the body.
    pub binding: TrimBinding,
    /// Collision radius in metres.
    pub radius_m: f64,
    /// Mass in kilograms.
    pub mass_kg: f64,
    /// Friction coefficient against cloth.
    pub friction: f64,
}

/// One per-tooth zipper state after meshing.
#[derive(Clone, Debug, PartialEq)]
pub struct BuiltTrimTooth {
    /// Tooth index.
    pub index: usize,
    /// Arc length along the edge in millimetres.
    pub s_mm: f64,
    /// True when the slider has passed the tooth.
    pub open: bool,
    /// Side of an open tooth (-1, +1) or 0 when closed.
    pub side: i8,
}

/// A trim collision volume bound to cloth triangles so it follows the drape.
#[derive(Clone, Debug, PartialEq)]
pub struct BuiltTrimCollider {
    /// Sphere or capsule.
    pub kind: TrimColliderKind,
    /// First endpoint binding (the centre for a sphere).
    pub a: TrimBinding,
    /// Second endpoint binding (same as `a` for a sphere).
    pub b: TrimBinding,
    /// Radius in metres.
    pub radius_m: f64,
    /// Piece index that owns the trim.
    pub piece: usize,
}

/// A buttonhole mesh bound to cloth triangles.
#[derive(Clone, Debug, PartialEq)]
pub struct BuiltButtonhole {
    /// Buttonhole specification.
    pub spec: Buttonhole,
    /// Buttonhole triangle indices.
    pub triangles: Vec<[u32; 3]>,
    /// Thread and accent triangles for the buttonhole.
    pub thread_triangles: Vec<[u32; 3]>,
    /// One binding per vertex, referencing global cloth triangles.
    pub bindings: Vec<TrimBinding>,
}

/// A fastened button closure joining a button anchor particle to a buttonhole particle.
#[derive(Clone, Debug, PartialEq)]
pub struct ButtonClosure {
    /// Button trim identifier.
    pub trim_id: String,
    /// Buttonhole identifier.
    pub buttonhole_id: String,
    /// Cloth particle at the button.
    pub button: usize,
    /// Cloth particle at the buttonhole.
    pub hole: usize,
    /// True when the button is fastened through the hole.
    pub fastened: bool,
}

/// One zipper station across a zipper line. Closed stations pull the cloth together; open
/// stations hold the cloth apart by `open_gap_mm`.
#[derive(Clone, Debug, PartialEq)]
pub struct ZipperPair {
    /// Particle on one side of the zipper line.
    pub a: usize,
    /// Particle on the other side of the zipper line.
    pub b: usize,
    /// True when this part of the zipper is open.
    pub is_open: bool,
    /// Separation in millimetres for an open station (zero for a closed station).
    pub open_gap_mm: f64,
}

/// Cloth topology built from a pattern. Positions are still in pattern space.
struct StitchTiming {
    stage: u32,
    start_step: Option<usize>,
    release_step: usize,
}

#[derive(Clone, Debug)]
pub struct ClothTopology {
    /// Pattern name.
    pub pattern_name: String,
    /// Per-piece particle and triangle ranges.
    pub pieces: Vec<PieceRegion>,
    /// Particle positions in pattern millimetres (X right, Y up).
    pub pattern_positions_mm: Vec<Vec2>,
    /// Piece index for each particle.
    pub piece_of_particle: Vec<usize>,
    /// Triangle vertex indices, counter-clockwise in pattern space, grouped by piece.
    pub triangles: Vec<[usize; 3]>,
    /// Stretch constraints: every unique triangle edge, `[a, b]` with `a < b`.
    pub stretch_edges: Vec<[usize; 2]>,
    /// Bend constraints: opposite vertices across each interior edge, `[a, b]` with `a < b`.
    pub bend_edges: Vec<[usize; 2]>,
    /// Zero-rest-length stitch constraints, sorted and unique.
    pub stitch_pairs: Vec<[usize; 2]>,
    /// Sewing stage for each entry of `stitch_pairs` (0 is the first stage).
    pub stitch_stage: Vec<u32>,
    /// Explicit first step for each stitch entry (0 means use the stage schedule).
    pub stitch_start_step: Vec<usize>,
    /// Explicit release step for each stitch entry (`usize::MAX` means never release).
    pub stitch_release_step: Vec<usize>,
    /// Pinned particle indices, sorted and unique.
    pub pinned_particles: Vec<usize>,
    /// Release step for each entry of `pinned_particles` (`usize::MAX` means never release).
    pub pin_release_steps: Vec<usize>,
    /// Release step for each entry of `tack_pairs` (`usize::MAX` means never release).
    pub tack_release_steps: Vec<usize>,
    /// Per-relation sewing report.
    pub sewing_reports: Vec<SewingMeshReport>,
    /// Particle chains for every seam line, used for 3D seam overlays.
    pub seam_particles: Vec<SeamParticleChain>,
    /// Pattern notches mapped to cloth particles.
    pub notch_particles: Vec<NotchParticle>,
    /// Total flattened pattern area in square metres.
    pub total_area_m2: f64,
    /// Layer order of each particle, copied from its piece.
    pub layer_of_particle: Vec<i32>,
    /// Extra shear constraints on bias-oriented triangle edges.
    pub shear_edges: Vec<[usize; 2]>,
    /// Crease constraints from pleats, darts, and guide lines.
    pub crease_edges: Vec<[usize; 2]>,
    /// Resolved tack constraints.
    pub tack_pairs: Vec<TackPair>,
    /// Per-particle in-plane pattern offset in millimetres from pleats and darts.
    pub pleat_offsets_mm: Vec<Vec2>,
    /// Per-particle out-of-plane lift in millimetres used for flat layouts.
    pub pleat_lifts_mm: Vec<f64>,
    /// Trim meshes bound to cloth triangles so they follow the drape.
    pub trims: Vec<BuiltTrim>,
    /// Bound buttonhole meshes.
    pub buttonholes: Vec<BuiltButtonhole>,
    /// Button and buttonhole closure pairs.
    pub button_closures: Vec<ButtonClosure>,
    /// Zipper closure and opening pairs across zipper lines.
    pub zipper_pairs: Vec<ZipperPair>,
}

struct BuiltPiece {
    positions_mm: Vec<Vec2>,
    triangles: Vec<[usize; 3]>,
    seam_boundary_indices: BTreeMap<String, Vec<usize>>,
    area_m2: f64,
    center_mm: Vec2,
    pleat_offsets_mm: Vec<Vec2>,
    pleat_lifts_mm: Vec<f64>,
    crease_local_pairs: Vec<[usize; 2]>,
    grain_direction: Vec2,
    notch_local: Vec<(
        String,
        Option<String>,
        crate::pattern::NotchKind,
        usize,
        Vec2,
    )>,
}

/// Build the cloth topology for a pattern.
pub fn build_topology(pattern: &Pattern, config: &MeshConfig) -> Result<ClothTopology> {
    pattern.validate()?;
    config.validate()?;

    let mut built_pieces = Vec::with_capacity(pattern.pieces.len());
    for piece in &pattern.pieces {
        let piece_pleats: Vec<PleatFold> = pattern
            .pleats
            .iter()
            .filter(|pleat| pleat.piece == piece.id)
            .map(|pleat| {
                (
                    pleat.start,
                    pleat.end,
                    pleat.width_mm,
                    pleat.depth_mm,
                    pleat.kind,
                    pleat.count,
                    pleat.pitch_mm(),
                    pleat.fold_direction,
                )
            })
            .collect();
        let allowances = crate::markings::effective_allowances(pattern, piece);
        built_pieces.push(build_piece(
            piece,
            config,
            &piece_pleats,
            &allowances,
            &pattern.notches,
        )?);
    }

    let mut pattern_positions_mm = Vec::new();
    let mut piece_of_particle = Vec::new();
    let mut triangles: Vec<[usize; 3]> = Vec::new();
    let mut pieces = Vec::with_capacity(pattern.pieces.len());
    let mut particle_offsets = Vec::with_capacity(pattern.pieces.len());
    let mut total_area_m2 = 0.0;
    let mut layer_of_particle = Vec::new();
    let mut pleat_offsets_mm = Vec::new();
    let mut pleat_lifts_mm = Vec::new();
    let mut crease_local_pairs: Vec<(usize, [usize; 2])> = Vec::new();
    let mut grain_directions: Vec<Vec2> = Vec::new();

    for (piece_index, (piece, built)) in pattern.pieces.iter().zip(&built_pieces).enumerate() {
        let particle_offset = pattern_positions_mm.len();
        let triangle_offset = triangles.len();
        let particle_count = built.positions_mm.len();
        let triangle_count = built.triangles.len();

        pattern_positions_mm.extend_from_slice(&built.positions_mm);
        piece_of_particle.extend(std::iter::repeat_n(piece_index, particle_count));
        layer_of_particle.extend(std::iter::repeat_n(piece.layer, particle_count));
        pleat_offsets_mm.extend_from_slice(&built.pleat_offsets_mm);
        pleat_lifts_mm.extend_from_slice(&built.pleat_lifts_mm);
        for pair in &built.crease_local_pairs {
            crease_local_pairs.push((
                particle_offset,
                [pair[0] + particle_offset, pair[1] + particle_offset],
            ));
        }
        grain_directions.push(built.grain_direction);
        triangles.extend(built.triangles.iter().map(|t| {
            [
                t[0] + particle_offset,
                t[1] + particle_offset,
                t[2] + particle_offset,
            ]
        }));

        total_area_m2 += built.area_m2;
        particle_offsets.push(particle_offset);
        pieces.push(PieceRegion {
            piece_id: piece.id.clone(),
            name: piece.name.clone(),
            particle_range: particle_offset..particle_offset + particle_count,
            triangle_range: triangle_offset..triangle_offset + triangle_count,
            pattern_center_mm: built.center_mm,
            area_m2: built.area_m2,
        });
    }

    // Build trim meshes and bind every trim vertex to the nearest cloth triangle.
    let piece_triangle_offsets: Vec<usize> =
        pieces.iter().map(|p| p.triangle_range.start).collect();
    let mut trims: Vec<BuiltTrim> = Vec::with_capacity(pattern.trims.len());
    for trim in &pattern.trims {
        let piece_index = piece_index(pattern, &trim.piece)?;
        let piece = &pattern.pieces[piece_index];
        let built = &built_pieces[piece_index];
        let mesh = build_trim_mesh(piece, trim)?;
        let label = format!("trim '{}' on piece '{}'", trim.id, trim.piece);
        let mut bindings = Vec::with_capacity(mesh.vertices.len());
        for vertex in &mesh.vertices {
            bindings.push(bind_trim_vertex(
                vertex.pos,
                vertex.height_mm,
                built,
                piece_triangle_offsets[piece_index],
                &label,
            )?);
        }
        let mut colliders = Vec::with_capacity(mesh.colliders.len());
        for collider in &mesh.colliders {
            let a = bind_trim_vertex(
                collider.a,
                collider.height_mm,
                built,
                piece_triangle_offsets[piece_index],
                &label,
            )?;
            let b = if collider.a.distance(collider.b) <= 1e-9 {
                a
            } else {
                bind_trim_vertex(
                    collider.b,
                    collider.height_mm,
                    built,
                    piece_triangle_offsets[piece_index],
                    &label,
                )?
            };
            colliders.push(BuiltTrimCollider {
                kind: collider.kind,
                a,
                b,
                radius_m: collider.radius_mm / 1000.0,
                piece: piece_index,
            });
        }
        let mut bodies = Vec::with_capacity(mesh.bodies.len());
        for body in &mesh.bodies {
            let binding = bind_trim_vertex(
                body.a,
                body.height_mm,
                built,
                piece_triangle_offsets[piece_index],
                &label,
            )?;
            bodies.push(BuiltTrimBody {
                kind: body.kind,
                binding,
                radius_m: body.radius_mm / 1000.0,
                mass_kg: body.mass_g / 1000.0,
                friction: body.friction,
            });
        }
        let teeth = mesh
            .teeth
            .iter()
            .map(|tooth| BuiltTrimTooth {
                index: tooth.index,
                s_mm: tooth.s_mm,
                open: tooth.open,
                side: tooth.side,
            })
            .collect();
        trims.push(BuiltTrim {
            spec: trim.clone(),
            triangles: mesh.triangles,
            thread_triangles: mesh.thread_triangles,
            bindings,
            colliders,
            bodies,
            teeth,
        });
    }

    // Buttonholes: raised stitched frames bound to their pieces.
    let mut buttonholes: Vec<BuiltButtonhole> = Vec::with_capacity(pattern.buttonholes.len());
    for hole in &pattern.buttonholes {
        let piece_index = piece_index(pattern, &hole.piece)?;
        let piece = &pattern.pieces[piece_index];
        let built = &built_pieces[piece_index];
        let mesh = build_buttonhole_mesh(piece, hole)?;
        let label = format!("buttonhole '{}' on piece '{}'", hole.id, hole.piece);
        let mut bindings = Vec::with_capacity(mesh.vertices.len());
        for vertex in &mesh.vertices {
            bindings.push(bind_trim_vertex(
                vertex.pos,
                vertex.height_mm,
                built,
                piece_triangle_offsets[piece_index],
                &label,
            )?);
        }
        buttonholes.push(BuiltButtonhole {
            spec: hole.clone(),
            triangles: mesh.triangles,
            thread_triangles: mesh.thread_triangles,
            bindings,
        });
    }

    // Button closures: a fastened button joins its anchor particle to the nearest particle at
    // the buttonhole.
    let mut button_closures = Vec::new();
    for trim in &pattern.trims {
        if trim.kind != TrimKind::Button || trim.buttonhole.is_none() {
            continue;
        }
        let hole_id = trim.buttonhole.as_deref().unwrap_or_default();
        let Some(hole) = pattern.buttonholes.iter().find(|h| h.id == hole_id) else {
            continue;
        };
        let trim_piece = piece_index(pattern, &trim.piece)?;
        let hole_piece = piece_index(pattern, &hole.piece)?;
        let points = crate::trims::trim_edge_polyline(&pattern.pieces[trim_piece], trim)?;
        let start = trim.start_mm.clamp(0.0, polyline_length(&points));
        let mut remaining = start;
        let mut anchor = points[0];
        let mut tangent = Vec2::new(1.0, 0.0);
        for pair in points.windows(2) {
            let segment = pair[1] - pair[0];
            let len = segment.length();
            if len <= 1e-9 {
                continue;
            }
            tangent = segment * (1.0 / len);
            if remaining <= len {
                anchor = pair[0] + tangent * remaining;
                break;
            }
            remaining -= len;
            anchor = pair[1];
        }
        let normal = Vec2::new(-tangent.y, tangent.x);
        let button_point = anchor + normal * trim.offset_mm;
        let button = particle_offsets[trim_piece]
            + nearest_vertex(&built_pieces[trim_piece].positions_mm, button_point);
        let hole_particle = particle_offsets[hole_piece]
            + nearest_vertex(&built_pieces[hole_piece].positions_mm, hole.at);
        button_closures.push(ButtonClosure {
            trim_id: trim.id.clone(),
            buttonhole_id: hole.id.clone(),
            button,
            hole: hole_particle,
            fastened: trim.fastened,
        });
    }

    // Zipper pairs: sample across the zipper line and pair nearby particles on both sides.
    let mut zipper_pairs = Vec::new();
    for trim in &pattern.trims {
        if trim.kind != TrimKind::Zipper {
            continue;
        }
        let trim_piece = piece_index(pattern, &trim.piece)?;
        let points = crate::trims::trim_edge_polyline(&pattern.pieces[trim_piece], trim)?;
        let total = polyline_length(&points);
        let start = trim.start_mm.clamp(0.0, total);
        if total - start < 1e-6 {
            continue;
        }
        let width = trim.size_mm.max(6.0);
        let half_w = width * 0.5;
        let step = (trim.spacing_mm * 2.0).clamp(6.0, 30.0);
        let mut s = start;
        while s <= total + 1e-6 {
            let mut remaining = s;
            let mut point = points[0];
            let mut tangent = Vec2::new(1.0, 0.0);
            for pair in points.windows(2) {
                let segment = pair[1] - pair[0];
                let len = segment.length();
                if len <= 1e-9 {
                    continue;
                }
                tangent = segment * (1.0 / len);
                if remaining <= len || s >= total - 1e-6 {
                    point = pair[0] + tangent * remaining.min(len);
                    break;
                }
                remaining -= len;
                point = pair[1];
            }
            let normal = Vec2::new(-tangent.y, tangent.x);
            let center = point + normal * trim.offset_mm;
            let built = &built_pieces[trim_piece];
            let left_local = nearest_vertex(&built.positions_mm, center - normal * half_w);
            let right_local = nearest_vertex(&built.positions_mm, center + normal * half_w);
            if left_local != right_local {
                let fraction = ((s - start) / (total - start)).clamp(0.0, 1.0);
                zipper_pairs.push(ZipperPair {
                    a: particle_offsets[trim_piece] + left_local,
                    b: particle_offsets[trim_piece] + right_local,
                    is_open: fraction > 1.0 - trim.open_fraction.clamp(0.0, 1.0),
                    open_gap_mm: width * 0.65,
                });
            }
            if total - s < 1e-6 {
                break;
            }
            s = (s + step).min(total);
        }
    }

    // Collect unique triangle edges and opposite-vertex pairs for bending.
    let mut edge_opposites: BTreeMap<(usize, usize), Vec<usize>> = BTreeMap::new();
    for triangle in &triangles {
        for (a, b, opposite) in [
            (triangle[0], triangle[1], triangle[2]),
            (triangle[1], triangle[2], triangle[0]),
            (triangle[2], triangle[0], triangle[1]),
        ] {
            let key = if a < b { (a, b) } else { (b, a) };
            edge_opposites.entry(key).or_default().push(opposite);
        }
    }
    let stretch_edges: Vec<[usize; 2]> = edge_opposites.keys().map(|&(a, b)| [a, b]).collect();

    // Bias-oriented triangle edges get extra shear stiffness, relative to each piece's grain
    // line (or pattern X when no grain line exists).
    let mut shear_edges = Vec::new();
    for &[a, b] in &stretch_edges {
        let piece_index = piece_of_particle[a];
        if piece_of_particle[b] != piece_index {
            continue;
        }
        let edge = pattern_positions_mm[b] - pattern_positions_mm[a];
        let length = edge.length();
        if length <= 1e-9 {
            continue;
        }
        let grain = grain_directions[piece_index].normalize_or_zero();
        let grain = if grain.length_sq() > 0.5 {
            grain
        } else {
            Vec2::new(1.0, 0.0)
        };
        let along = edge.x * grain.x + edge.y * grain.y;
        let across = -edge.x * grain.y + edge.y * grain.x;
        if along.abs() > 0.25 * length && across.abs() > 0.25 * length {
            shear_edges.push([a, b]);
        }
    }
    let mut crease_set = BTreeSet::new();
    for (_, [a, b]) in &crease_local_pairs {
        if a != b {
            crease_set.insert((*a, *b));
        }
    }
    let crease_edges: Vec<[usize; 2]> = crease_set.into_iter().map(|(a, b)| [a, b]).collect();

    let mut bend_set = BTreeSet::new();
    for opposites in edge_opposites.values() {
        if opposites.len() == 2 && opposites[0] != opposites[1] {
            let pair = if opposites[0] < opposites[1] {
                (opposites[0], opposites[1])
            } else {
                (opposites[1], opposites[0])
            };
            bend_set.insert(pair);
        }
    }
    let bend_edges: Vec<[usize; 2]> = bend_set.into_iter().map(|(a, b)| [a, b]).collect();

    // Sewing relations become zero-rest-length stitch pairs. Each pair remembers the earliest
    // stage that created it, so staged simulations can sew relations in order.
    let mut stitch_map: BTreeMap<(usize, usize), StitchTiming> = BTreeMap::new();
    let mut sewing_reports = Vec::with_capacity(pattern.sewing.len());
    for sewing in &pattern.sewing {
        let piece_a_index = piece_index(pattern, &sewing.a.piece)?;
        let piece_b_index = piece_index(pattern, &sewing.b.piece)?;
        let built_a = &built_pieces[piece_a_index];
        let built_b = &built_pieces[piece_b_index];

        let seam_a_local = built_a
            .seam_boundary_indices
            .get(&sewing.a.seam)
            .ok_or_else(|| {
                MuslinError::Mesh(format!(
                    "sewing '{}': seam '{}' not found on piece '{}'",
                    sewing.id, sewing.a.seam, sewing.a.piece
                ))
            })?;
        let seam_b_local = built_b
            .seam_boundary_indices
            .get(&sewing.b.seam)
            .ok_or_else(|| {
                MuslinError::Mesh(format!(
                    "sewing '{}': seam '{}' not found on piece '{}'",
                    sewing.id, sewing.b.seam, sewing.b.piece
                ))
            })?;

        let seam_a_points: Vec<Vec2> = seam_a_local
            .iter()
            .map(|&local| built_a.positions_mm[local])
            .collect();
        let seam_b_points: Vec<Vec2> = seam_b_local
            .iter()
            .map(|&local| built_b.positions_mm[local])
            .collect();
        let length_a = polyline_length(&seam_a_points);
        let length_b = polyline_length(&seam_b_points);
        if length_a <= 1e-9 || length_b <= 1e-9 {
            return Err(MuslinError::Mesh(format!(
                "sewing '{}': seam '{}' or '{}' has zero length",
                sewing.id, sewing.a.seam, sewing.b.seam
            )));
        }

        // Stitch correspondence. `None` keeps the original equal-fraction sampling so old
        // files simulate bit-identically. With an absorber chosen, every particle of the
        // other seam is matched to the absorbing seam: `ease` spreads the difference evenly
        // (uniform physical spacing on the other side), and `gather` warps the absorbing seam
        // periodically so the extra length bunches into four gather bands while the ends stay
        // matched. Both change which particles are stitched and the spacing along each seam.
        let mut matched_arc_a: Vec<f64> = Vec::new();
        let mut matched_arc_b: Vec<f64> = Vec::new();
        let release = sewing.release_step.unwrap_or(usize::MAX);
        let mut add_pair = |nearest_a: usize,
                            nearest_b: usize,
                            created: &mut usize,
                            matched_arc_a: &mut Vec<f64>,
                            matched_arc_b: &mut Vec<f64>| {
            let global_a = particle_offsets[piece_a_index] + seam_a_local[nearest_a];
            let global_b = particle_offsets[piece_b_index] + seam_b_local[nearest_b];
            if global_a == global_b {
                return;
            }
            matched_arc_a.push(arc_length_at(&seam_a_points, nearest_a));
            matched_arc_b.push(arc_length_at(&seam_b_points, nearest_b));
            let key = if global_a < global_b {
                (global_a, global_b)
            } else {
                (global_b, global_a)
            };
            match stitch_map.entry(key) {
                std::collections::btree_map::Entry::Vacant(slot) => {
                    slot.insert(StitchTiming {
                        stage: sewing.stage,
                        start_step: sewing.start_step,
                        release_step: release,
                    });
                    *created += 1;
                }
                std::collections::btree_map::Entry::Occupied(mut slot) => {
                    let timing = slot.get_mut();
                    timing.stage = timing.stage.min(sewing.stage);
                    timing.start_step = match (timing.start_step, sewing.start_step) {
                        (Some(a), Some(b)) => Some(a.min(b)),
                        (a, b) => a.or(b),
                    };
                    timing.release_step = timing.release_step.max(release);
                }
            }
        };
        let mut created = 0usize;
        match sewing.ease {
            None => {
                let intervals =
                    ((length_a.min(length_b) / config.spacing_mm).round() as usize).max(2);
                for step in 0..=intervals {
                    let t_a = step as f64 / intervals as f64;
                    let t_b = if sewing.reverse_b { 1.0 - t_a } else { t_a };
                    let target_a = sample_polyline(&seam_a_points, t_a * length_a);
                    let target_b = sample_polyline(&seam_b_points, t_b * length_b);
                    let nearest_a = nearest_vertex(&seam_a_points, target_a);
                    let nearest_b = nearest_vertex(&seam_b_points, target_b);
                    add_pair(
                        nearest_a,
                        nearest_b,
                        &mut created,
                        &mut matched_arc_a,
                        &mut matched_arc_b,
                    );
                }
            }
            Some(ease) => {
                use crate::pattern::SeamEase;
                let absorb_a = matches!(ease, SeamEase::AEase | SeamEase::AGather);
                let gather = matches!(ease, SeamEase::AGather | SeamEase::BGather);
                let abs_count = if absorb_a {
                    seam_a_local.len()
                } else {
                    seam_b_local.len()
                };
                let other_count = if absorb_a {
                    seam_b_local.len()
                } else {
                    seam_a_local.len()
                };
                if abs_count >= 2 && other_count >= 2 {
                    // Ease uses one smooth band: the absorbing seam's stride shifts gentle
                    // fullness toward the seam centre and stays monotonic (slope 0.75..1.25).
                    // Gather uses two periodic bands (slope stays above 0.15) so the extra
                    // material bunches into gather zones and adjacent zones stay tight.
                    let amplitude = if gather {
                        0.85 * 0.9 / (std::f64::consts::TAU * 2.0)
                    } else {
                        0.25 / std::f64::consts::TAU
                    };
                    let bands = if gather { 2.0 } else { 1.0 };
                    let warp = |u: f64| -> f64 {
                        (u + amplitude * (std::f64::consts::TAU * bands * u).sin()).clamp(0.0, 1.0)
                    };
                    for j in 0..other_count {
                        let u = j as f64 / (other_count - 1) as f64;
                        let abs_index = (warp(u) * (abs_count - 1) as f64).round() as usize;
                        let abs_index = abs_index.min(abs_count - 1);
                        let (nearest_a, nearest_b) = if absorb_a {
                            // j runs along seam B; A is reversed when reverse_b is set.
                            let a_index = if sewing.reverse_b {
                                abs_count - 1 - abs_index
                            } else {
                                abs_index
                            };
                            (a_index, j)
                        } else {
                            // j runs along seam A; B is reversed when reverse_b is set.
                            let b_index = if sewing.reverse_b {
                                abs_count - 1 - abs_index
                            } else {
                                abs_index
                            };
                            (j, b_index)
                        };
                        add_pair(
                            nearest_a,
                            nearest_b,
                            &mut created,
                            &mut matched_arc_a,
                            &mut matched_arc_b,
                        );
                    }
                }
            }
        }
        let (spacing_a_min, spacing_a_max, spacing_a_mean) = spacing_stats(&mut matched_arc_a);
        let (spacing_b_min, spacing_b_max, spacing_b_mean) = spacing_stats(&mut matched_arc_b);

        sewing_reports.push(SewingMeshReport {
            id: sewing.id.clone(),
            name: sewing.name.clone(),
            piece_a: sewing.a.piece.clone(),
            seam_a: sewing.a.seam.clone(),
            piece_b: sewing.b.piece.clone(),
            seam_b: sewing.b.seam.clone(),
            reverse_b: sewing.reverse_b,
            stage: sewing.stage,
            start_step: sewing.start_step,
            release_step: sewing.release_step,
            length_a_mm: length_a,
            length_b_mm: length_b,
            stitch_constraints: created,
            ease: sewing.ease,
            spacing_a_min_mm: spacing_a_min,
            spacing_a_max_mm: spacing_a_max,
            spacing_a_mean_mm: spacing_a_mean,
            spacing_b_min_mm: spacing_b_min,
            spacing_b_max_mm: spacing_b_max,
            spacing_b_mean_mm: spacing_b_mean,
        });
    }
    let mut stitch_pairs = Vec::with_capacity(stitch_map.len());
    let mut stitch_stage = Vec::with_capacity(stitch_map.len());
    let mut stitch_start_step = Vec::with_capacity(stitch_map.len());
    let mut stitch_release_step = Vec::with_capacity(stitch_map.len());
    for ((a, b), timing) in stitch_map {
        stitch_pairs.push([a, b]);
        stitch_stage.push(timing.stage);
        stitch_start_step.push(timing.start_step.unwrap_or(0));
        stitch_release_step.push(timing.release_step);
    }

    // Pin groups. When several pins hit one particle, it releases only after the last one.
    let mut pin_release: BTreeMap<usize, usize> = BTreeMap::new();
    for pin in &pattern.pins {
        let index = piece_index(pattern, &pin.piece)?;
        let built = &built_pieces[index];
        let offset = particle_offsets[index];
        let release = pin.release_step.unwrap_or(usize::MAX);
        let mut mark = |particle: usize| {
            pin_release
                .entry(particle)
                .and_modify(|current| *current = (*current).max(release))
                .or_insert(release);
        };
        match &pin.target {
            PinTarget::Seam { seam } => {
                let seam_local = built.seam_boundary_indices.get(seam).ok_or_else(|| {
                    MuslinError::Mesh(format!(
                        "pin '{}': seam '{}' not found on piece '{}'",
                        pin.id, seam, pin.piece
                    ))
                })?;
                for &local in seam_local {
                    mark(offset + local);
                }
            }
            PinTarget::Point { at } => {
                let local = nearest_vertex(&built.positions_mm, *at);
                mark(offset + local);
            }
        }
    }
    let (pinned_particles, pin_release_steps): (Vec<usize>, Vec<usize>) =
        pin_release.into_iter().unzip();

    // Tacks: resolve pattern-space points and lines to nearest particles on the target piece.
    let mut tack_pairs = Vec::with_capacity(pattern.tacks.len());
    let mut tack_release_steps = Vec::with_capacity(pattern.tacks.len());
    for tack in &pattern.tacks {
        let piece_a_index = piece_index(pattern, &tack.piece_a)?;
        let built_a = &built_pieces[piece_a_index];
        let local_a = nearest_vertex(&built_a.positions_mm, tack.at_a);
        let a = particle_offsets[piece_a_index] + local_a;
        let target = match &tack.target {
            TackTarget::Point { piece, at } => {
                let index = piece_index(pattern, piece)?;
                let built = &built_pieces[index];
                let local = nearest_vertex(&built.positions_mm, *at);
                TackTargetPair::Point(particle_offsets[index] + local)
            }
            TackTarget::Line { piece, start, end } => {
                let index = piece_index(pattern, piece)?;
                let built = &built_pieces[index];
                let local_start = nearest_vertex(&built.positions_mm, *start);
                let local_end = nearest_vertex(&built.positions_mm, *end);
                TackTargetPair::Line(
                    particle_offsets[index] + local_start,
                    particle_offsets[index] + local_end,
                )
            }
            TackTarget::Edge { piece, .. } => {
                let index = piece_index(pattern, piece)?;
                let (start, end) = crate::edit::tack_target_polyline(pattern, &tack.target)
                    .ok_or_else(|| {
                        MuslinError::Mesh(format!(
                            "tack '{}': edge target on piece '{}' has no resolvable line",
                            tack.id, piece
                        ))
                    })?;
                let built = &built_pieces[index];
                let local_start = nearest_vertex(&built.positions_mm, start);
                let local_end = nearest_vertex(&built.positions_mm, end);
                TackTargetPair::Line(
                    particle_offsets[index] + local_start,
                    particle_offsets[index] + local_end,
                )
            }
        };
        tack_pairs.push(TackPair { a, target });
        tack_release_steps.push(tack.release_step.unwrap_or(usize::MAX));
    }

    let mut seam_particles = Vec::new();
    for (piece_index, piece) in pattern.pieces.iter().enumerate() {
        let offset = particle_offsets[piece_index];
        let built = &built_pieces[piece_index];
        for seam in &piece.seam_lines {
            if let Some(local) = built.seam_boundary_indices.get(&seam.id) {
                seam_particles.push(SeamParticleChain {
                    piece: piece.id.clone(),
                    seam: seam.id.clone(),
                    particles: local.iter().map(|&index| offset + index).collect(),
                });
            }
        }
    }

    let mut notch_particles = Vec::new();
    for (piece_index, piece) in pattern.pieces.iter().enumerate() {
        let offset = particle_offsets[piece_index];
        for (notch, label, kind, local, position_mm) in &built_pieces[piece_index].notch_local {
            notch_particles.push(NotchParticle {
                notch: notch.clone(),
                piece: piece.id.clone(),
                particle: offset + local,
                label: label.clone(),
                kind: *kind,
                position_mm: *position_mm,
            });
        }
    }

    Ok(ClothTopology {
        pattern_name: pattern.name.clone(),
        pieces,
        pattern_positions_mm,
        piece_of_particle,
        triangles,
        stretch_edges,
        bend_edges,
        stitch_pairs,
        stitch_stage,
        stitch_start_step,
        stitch_release_step,
        pinned_particles,
        pin_release_steps,
        tack_release_steps,
        sewing_reports,
        seam_particles,
        notch_particles,
        total_area_m2,
        layer_of_particle,
        shear_edges,
        crease_edges,
        tack_pairs,
        pleat_offsets_mm,
        pleat_lifts_mm,
        trims,
        buttonholes,
        button_closures,
        zipper_pairs,
    })
}

fn piece_index(pattern: &Pattern, piece_id: &str) -> Result<usize> {
    pattern
        .pieces
        .iter()
        .position(|p| p.id == piece_id)
        .ok_or_else(|| MuslinError::Mesh(format!("piece '{piece_id}' not found")))
}

fn arc_length_at(points: &[Vec2], vertex: usize) -> f64 {
    let mut total = 0.0;
    for index in 1..=vertex.min(points.len().saturating_sub(1)) {
        total += points[index - 1].distance(points[index]);
    }
    total
}

/// Min, max and mean gap between sorted stitch positions along one seam, in millimetres.
fn spacing_stats(positions: &mut [f64]) -> (f64, f64, f64) {
    if positions.len() < 2 {
        return (0.0, 0.0, 0.0);
    }
    positions.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
    let mut min = f64::INFINITY;
    let mut max = 0.0f64;
    let mut sum = 0.0f64;
    let mut count = 0usize;
    for pair in positions.windows(2) {
        let gap = pair[1] - pair[0];
        if gap <= 1e-9 {
            continue;
        }
        min = min.min(gap);
        max = max.max(gap);
        sum += gap;
        count += 1;
    }
    if count == 0 {
        return (0.0, 0.0, 0.0);
    }
    (min, max, sum / count as f64)
}

fn nearest_vertex(points: &[Vec2], target: Vec2) -> usize {
    let mut best_index = 0usize;
    let mut best_distance = f64::INFINITY;
    for (index, point) in points.iter().enumerate() {
        let d = point.distance(target);
        if d < best_distance {
            best_distance = d;
            best_index = index;
        }
    }
    best_index
}

fn build_piece(
    piece: &PatternPiece,
    config: &MeshConfig,
    pleats: &[PleatFold],
    allowances: &[f64],
    notches: &[crate::pattern::Notch],
) -> Result<BuiltPiece> {
    let spacing = config.spacing_mm;
    let mut boundary: Vec<Vec2> = Vec::new();
    let mut segment_ranges: BTreeMap<String, (usize, usize)> = BTreeMap::new();
    let offset_outline =
        crate::markings::offset_piece_outline(piece, allowances, config.flatten_tolerance_mm)?;

    for (index, segment) in piece.outline.segments.iter().enumerate() {
        let dense = offset_outline.segments[index].clone();
        let length = polyline_length(&dense);
        if length <= 1e-6 {
            return Err(MuslinError::Mesh(format!(
                "piece '{}': segment '{}' has zero length",
                piece.id, segment.id
            )));
        }
        let samples = ((length / spacing).ceil() as usize).max(1);
        let range_start = boundary.len();
        for k in 0..samples {
            let distance = length * (k as f64 / samples as f64);
            boundary.push(sample_polyline(&dense, distance));
        }
        segment_ranges.insert(segment.id.clone(), (range_start, samples));
    }

    let boundary_count = boundary.len();
    if boundary_count < 3 {
        return Err(MuslinError::Mesh(format!(
            "piece '{}': outline produces fewer than 3 boundary samples",
            piece.id
        )));
    }
    if !is_simple_polygon(&boundary) {
        return Err(MuslinError::Mesh(format!(
            "piece '{}': outline self-intersects after resampling; reduce spacing_mm or simplify the outline",
            piece.id
        )));
    }

    let area_mm2 = polygon_area(&boundary);
    if area_mm2 <= 1e-3 {
        return Err(MuslinError::Mesh(format!(
            "piece '{}': outline has zero area",
            piece.id
        )));
    }
    let area_m2 = area_mm2 / 1_000_000.0;

    // Map each seam line to boundary particle indices, in seam direction, with its end point.
    let mut seam_boundary_indices: BTreeMap<String, Vec<usize>> = BTreeMap::new();
    for seam in &piece.seam_lines {
        let mut indices = Vec::new();
        let mut last_range = None;
        for segment_id in &seam.segment_ids {
            let &(start, count) = segment_ranges.get(segment_id).ok_or_else(|| {
                MuslinError::Mesh(format!(
                    "piece '{}': seam '{}' references unknown segment '{}'",
                    piece.id, seam.id, segment_id
                ))
            })?;
            for k in 0..count {
                indices.push(start + k);
            }
            last_range = Some((start, count));
        }
        if let Some((start, count)) = last_range {
            indices.push((start + count) % boundary_count);
        }
        seam_boundary_indices.insert(seam.id.clone(), indices);
    }

    // Interior lattice points, aligned to multiples of the spacing.
    let min_x = boundary.iter().map(|p| p.x).fold(f64::INFINITY, f64::min);
    let max_x = boundary
        .iter()
        .map(|p| p.x)
        .fold(f64::NEG_INFINITY, f64::max);
    let min_y = boundary.iter().map(|p| p.y).fold(f64::INFINITY, f64::min);
    let max_y = boundary
        .iter()
        .map(|p| p.y)
        .fold(f64::NEG_INFINITY, f64::max);

    let ix0 = (min_x / spacing).ceil() as i64;
    let ix1 = (max_x / spacing).floor() as i64;
    let iy0 = (min_y / spacing).ceil() as i64;
    let iy1 = (max_y / spacing).floor() as i64;
    let grid_x = (ix1.saturating_sub(ix0).saturating_add(1)).max(0) as u128;
    let grid_y = (iy1.saturating_sub(iy0).saturating_add(1)).max(0) as u128;
    if grid_x.saturating_mul(grid_y) > 4_000_000 {
        return Err(MuslinError::Mesh(format!(
            "piece '{}': too many lattice points at spacing {} mm; increase spacing_mm",
            piece.id, spacing
        )));
    }

    let mut points = boundary.clone();
    let margin = spacing * 0.4;
    for ix in ix0..=ix1 {
        for iy in iy0..=iy1 {
            let point = Vec2::new(ix as f64 * spacing, iy as f64 * spacing);
            if point_in_polygon(point, &boundary)
                && distance_point_to_polygon(point, &boundary) > margin
            {
                points.push(point);
            }
        }
    }

    // Constrained Delaunay triangulation: the outline is a chain of constraints.
    let mut cdt: ConstrainedDelaunayTriangulation<Point2<f64>> =
        ConstrainedDelaunayTriangulation::new();
    let mut handles = Vec::with_capacity(points.len());
    for point in &points {
        let handle = cdt.insert(Point2::new(point.x, point.y)).map_err(|err| {
            MuslinError::Mesh(format!(
                "piece '{}': triangulation failed near ({:.3}, {:.3}): {err}",
                piece.id, point.x, point.y
            ))
        })?;
        handles.push(handle);
    }
    for i in 0..boundary_count {
        let a = handles[i];
        let b = handles[(i + 1) % boundary_count];
        cdt.add_constraint(a, b);
    }

    let mut triangles: Vec<[usize; 3]> = Vec::new();
    for face in cdt.inner_faces() {
        let face_vertices = face.vertices();
        let mut local = [0usize; 3];
        for (slot, vertex) in face_vertices.iter().enumerate() {
            let fixed = vertex.fix();
            local[slot] = handles.iter().position(|h| *h == fixed).ok_or_else(|| {
                MuslinError::Mesh(format!(
                    "piece '{}': triangulation returned an unknown vertex",
                    piece.id
                ))
            })?;
        }
        let [i0, i1, i2] = local;
        let centroid = (points[i0] + points[i1] + points[i2]) * (1.0 / 3.0);
        if !point_in_polygon(centroid, &boundary) {
            continue;
        }
        let cross = (points[i1] - points[i0]).cross(points[i2] - points[i0]);
        if cross.abs() <= 1e-9 {
            continue;
        }
        let mut triangle = local;
        if cross < 0.0 {
            triangle.swap(1, 2);
        }
        // Rotate so the smallest index comes first. This keeps orientation and canonicalises.
        let min_position = triangle
            .iter()
            .enumerate()
            .min_by_key(|(_, value)| **value)
            .map(|(position, _)| position)
            .unwrap_or(0);
        triangle.rotate_left(min_position);
        triangles.push(triangle);
    }
    triangles.sort_unstable();
    if triangles.is_empty() {
        return Err(MuslinError::Mesh(format!(
            "piece '{}': triangulation produced no triangles",
            piece.id
        )));
    }

    let mut used = vec![false; points.len()];
    let mut triangle_area_mm2 = 0.0;
    for triangle in &triangles {
        for &index in triangle {
            used[index] = true;
        }
        let a = points[triangle[0]];
        let b = points[triangle[1]];
        let c = points[triangle[2]];
        triangle_area_mm2 += ((b - a).cross(c - a) * 0.5).abs();
    }
    if let Some(unused) = used.iter().position(|u| !u) {
        return Err(MuslinError::Mesh(format!(
            "piece '{}': mesh point ({:.3}, {:.3}) was not used by any triangle",
            piece.id, points[unused].x, points[unused].y
        )));
    }
    let area_tolerance = (area_mm2 * 1e-5).max(1e-3);
    if (triangle_area_mm2 - area_mm2).abs() > area_tolerance {
        return Err(MuslinError::Mesh(format!(
            "piece '{}': mesh area {:.4} mm^2 does not match outline area {:.4} mm^2",
            piece.id, triangle_area_mm2, area_mm2
        )));
    }

    let cleaned = clean_ring(&boundary);
    let (pleat_offsets_mm, pleat_lifts_mm, crease_local_pairs, grain_direction) =
        build_folds_and_grain(piece, &points, boundary_count, spacing, pleats);
    let mut notch_local = Vec::new();
    for notch in notches.iter().filter(|notch| notch.piece == piece.id) {
        if let Some(&(start, count)) = segment_ranges.get(&notch.segment) {
            if count == 0 {
                continue;
            }
            let local = (start
                + ((notch.t.clamp(0.0, 1.0) * count as f64).round() as usize) % count)
                % boundary_count;
            notch_local.push((
                notch.id.clone(),
                notch.label.clone(),
                notch.kind,
                local,
                boundary[local],
            ));
        }
    }
    Ok(BuiltPiece {
        positions_mm: points,
        triangles,
        seam_boundary_indices,
        area_m2,
        center_mm: polygon_centroid(&cleaned),
        pleat_offsets_mm,
        pleat_lifts_mm,
        crease_local_pairs,
        grain_direction,
        notch_local,
    })
}

fn bind_trim_vertex(
    pos: Vec2,
    height_mm: f64,
    built: &BuiltPiece,
    piece_triangle_offset: usize,
    label: &str,
) -> Result<TrimBinding> {
    let (local_triangle, weights) = closest_triangle_2d(pos, &built.positions_mm, &built.triangles)
        .ok_or_else(|| {
            MuslinError::Mesh(format!("{label}: piece has no triangle near the trim edge"))
        })?;
    let triangle = built.triangles[local_triangle];
    let rest = |point: Vec2| Vec3::new(point.x / 1000.0, 0.0, -point.y / 1000.0);
    let ra = rest(built.positions_mm[triangle[0]]);
    let rb = rest(built.positions_mm[triangle[1]]);
    let rc = rest(built.positions_mm[triangle[2]]);
    let e1 = (rb - ra).normalize_or_zero();
    let normal = (rb - ra).cross(rc - ra).normalize_or_zero();
    let e2 = normal.cross(e1);
    let bary = ra * weights[0] + rb * weights[1] + rc * weights[2];
    let target = rest(pos);
    let delta = target - bary;
    Ok(TrimBinding {
        triangle: (piece_triangle_offset + local_triangle) as u32,
        weights,
        offset: [delta.dot(e1), delta.dot(e2), height_mm / 1000.0],
    })
}

/// Closest point on a 2D triangle, returning the local triangle index and barycentric weights.
fn closest_triangle_2d(
    point: Vec2,
    positions_mm: &[Vec2],
    triangles: &[[usize; 3]],
) -> Option<(usize, [f64; 3])> {
    let mut best: Option<(usize, [f64; 3], f64)> = None;
    for (index, triangle) in triangles.iter().enumerate() {
        let a = positions_mm[triangle[0]];
        let b = positions_mm[triangle[1]];
        let c = positions_mm[triangle[2]];
        let (closest, weights) = closest_point_triangle_2d(point, a, b, c);
        let distance = closest.distance(point);
        if best
            .as_ref()
            .is_none_or(|(_, _, best_d)| distance < *best_d)
        {
            best = Some((index, weights, distance));
        }
    }
    best.map(|(index, weights, _)| (index, weights))
}

fn closest_point_triangle_2d(p: Vec2, a: Vec2, b: Vec2, c: Vec2) -> (Vec2, [f64; 3]) {
    let ab = b - a;
    let ac = c - a;
    let ap = p - a;
    let d1 = ab.dot(ap);
    let d2 = ac.dot(ap);
    if d1 <= 0.0 && d2 <= 0.0 {
        return (a, [1.0, 0.0, 0.0]);
    }
    let bp = p - b;
    let d3 = ab.dot(bp);
    let d4 = ac.dot(bp);
    if d3 >= 0.0 && d4 <= d3 {
        return (b, [0.0, 1.0, 0.0]);
    }
    let vc = d1 * d4 - d3 * d2;
    if vc <= 0.0 && d1 >= 0.0 && d3 <= 0.0 {
        let v = d1 / (d1 - d3);
        return (a + ab * v, [1.0 - v, v, 0.0]);
    }
    let cp = p - c;
    let d5 = ab.dot(cp);
    let d6 = ac.dot(cp);
    if d6 >= 0.0 && d5 <= d6 {
        return (c, [0.0, 0.0, 1.0]);
    }
    let vb = d5 * d2 - d1 * d6;
    if vb <= 0.0 && d2 >= 0.0 && d6 <= 0.0 {
        let w = d2 / (d2 - d6);
        return (a + ac * w, [1.0 - w, 0.0, w]);
    }
    let va = d3 * d6 - d5 * d4;
    if va <= 0.0 && (d4 - d3) >= 0.0 && (d5 - d6) >= 0.0 {
        let w = (d4 - d3) / ((d4 - d3) + (d5 - d6));
        return (b + (c - b) * w, [0.0, 1.0 - w, w]);
    }
    let denom = 1.0 / (va + vb + vc);
    let v = vb * denom;
    let w = vc * denom;
    (a + ab * v + ac * w, [1.0 - v - w, v, w])
}

/// Add knife or box pleats, repeated `count` times at `pitch` along the fold normal. Knife
/// pleats fold to the positive normal side when `fold_direction >= 0` and to the negative side
/// when `fold_direction < 0`.
#[allow(clippy::too_many_arguments)]
fn add_pleat_folds(
    points: &[Vec2],
    boundary_count: usize,
    spacing: f64,
    offsets: &mut [Vec2],
    lifts: &mut [f64],
    crease_pairs: &mut Vec<[usize; 2]>,
    start: Vec2,
    end: Vec2,
    width: f64,
    depth: f64,
    kind: PleatKind,
    count: u32,
    pitch: f64,
    fold_direction: i32,
) {
    let direction = end - start;
    let length = direction.length();
    if length <= 1e-9 || width <= 1e-9 {
        return;
    }
    let dir = direction * (1.0 / length);
    let normal = Vec2::new(-dir.y, dir.x);
    let pitch = if pitch > 1e-9 { pitch } else { width };
    let side = if fold_direction < 0 { -1.0 } else { 1.0 };
    for index in 0..count.max(1) as usize {
        let shift = normal * (pitch * index as f64);
        let shifted_start = start + shift;
        let shifted_end = end + shift;
        match kind {
            PleatKind::Knife => add_fold_line_side(
                points,
                boundary_count,
                spacing,
                offsets,
                lifts,
                crease_pairs,
                shifted_start,
                shifted_end,
                width,
                depth,
                true,
                side,
            ),
            PleatKind::Box => add_box_fold(
                points,
                spacing,
                offsets,
                lifts,
                crease_pairs,
                shifted_start,
                shifted_end,
                width,
                depth,
            ),
        }
    }
}

/// A box pleat spreads the band equally either side of the fold line and lifts it.
#[allow(clippy::too_many_arguments)]
fn add_box_fold(
    points: &[Vec2],
    spacing: f64,
    offsets: &mut [Vec2],
    lifts: &mut [f64],
    crease_pairs: &mut Vec<[usize; 2]>,
    start: Vec2,
    end: Vec2,
    width: f64,
    depth: f64,
) {
    let direction = end - start;
    let length = direction.length();
    if length <= 1e-9 || width <= 1e-9 {
        return;
    }
    let dir = direction * (1.0 / length);
    let normal = Vec2::new(-dir.y, dir.x);
    let half = width * 0.5;
    // Boundary particles are included for box pleats because a box fold can open on an edge.
    for (index, point) in points.iter().enumerate() {
        let rel = *point - start;
        let along = rel.x * dir.x + rel.y * dir.y;
        if along < 0.0 || along > length {
            continue;
        }
        let signed = rel.x * normal.x + rel.y * normal.y;
        if signed.abs() >= half {
            continue;
        }
        let profile = (std::f64::consts::PI * signed.abs() / half).sin();
        let side = if signed >= 0.0 { 1.0 } else { -1.0 };
        offsets[index] = offsets[index] + normal * (side * depth * profile);
        if depth > 0.0 {
            lifts[index] += depth * profile;
        }
    }
    let steps = ((length / (spacing * 0.5).max(1.0)).ceil() as usize).max(1);
    for step in 0..=steps {
        let sample = start + dir * (length * step as f64 / steps as f64);
        let mut best_pos = usize::MAX;
        let mut best_neg = usize::MAX;
        let mut best_pos_d = spacing * 2.5;
        let mut best_neg_d = spacing * 2.5;
        for (index, point) in points.iter().enumerate() {
            let dist = point.distance(sample);
            if dist > spacing * 2.5 {
                continue;
            }
            let rel = *point - sample;
            let signed = rel.x * normal.x + rel.y * normal.y;
            if signed > 0.0 && dist < best_pos_d {
                best_pos_d = dist;
                best_pos = index;
            } else if signed < 0.0 && dist < best_neg_d {
                best_neg_d = dist;
                best_neg = index;
            }
        }
        if best_pos != usize::MAX && best_neg != usize::MAX {
            let pair = if best_pos < best_neg {
                [best_pos, best_neg]
            } else {
                [best_neg, best_pos]
            };
            crease_pairs.push(pair);
        }
    }
}

/// Add one fold line's offsets, lifts, and crease pairs to the piece arrays.
#[allow(clippy::too_many_arguments)]
fn add_fold_line(
    points: &[Vec2],
    boundary_count: usize,
    spacing: f64,
    offsets: &mut [Vec2],
    lifts: &mut [f64],
    crease_pairs: &mut Vec<[usize; 2]>,
    start: Vec2,
    end: Vec2,
    width: f64,
    depth: f64,
    interior_only: bool,
) {
    add_fold_line_side(
        points,
        boundary_count,
        spacing,
        offsets,
        lifts,
        crease_pairs,
        start,
        end,
        width,
        depth,
        interior_only,
        1.0,
    );
}

/// Add one fold line's offsets, lifts, and crease pairs on the side selected by `side` (`1.0`
/// folds to the positive normal side, `-1.0` mirrors the fold to the negative side).
#[allow(clippy::too_many_arguments)]
fn add_fold_line_side(
    points: &[Vec2],
    boundary_count: usize,
    spacing: f64,
    offsets: &mut [Vec2],
    lifts: &mut [f64],
    crease_pairs: &mut Vec<[usize; 2]>,
    start: Vec2,
    end: Vec2,
    width: f64,
    depth: f64,
    interior_only: bool,
    side: f64,
) {
    let direction = end - start;
    let length = direction.length();
    if length <= 1e-9 || width <= 1e-9 {
        return;
    }
    let normal = Vec2::new(-direction.y / length, direction.x / length);
    for (index, point) in points.iter().enumerate() {
        if interior_only && index < boundary_count {
            continue;
        }
        let rel = *point - start;
        let along = rel.x * direction.x / length + rel.y * direction.y / length;
        if along < 0.0 || along > length {
            continue;
        }
        let signed = rel.x * normal.x + rel.y * normal.y;
        if side >= 0.0 {
            if signed <= 0.0 || signed >= width {
                continue;
            }
            let profile = (std::f64::consts::PI * signed / width).sin();
            offsets[index] = offsets[index] + normal * (depth * profile);
            if depth > 0.0 {
                lifts[index] += depth * profile;
            }
        } else {
            if signed >= 0.0 || signed <= -width {
                continue;
            }
            let distance = -signed;
            let profile = (std::f64::consts::PI * distance / width).sin();
            offsets[index] = offsets[index] - normal * (depth * profile);
            if depth > 0.0 {
                lifts[index] += depth * profile;
            }
        }
    }
    // Crease pairs: sample the line and pair nearest particles on opposite sides.
    let steps = ((length / (spacing * 0.5).max(1.0)).ceil() as usize).max(1);
    for step in 0..=steps {
        let sample = start + direction * (step as f64 / steps as f64);
        let mut best_pos = usize::MAX;
        let mut best_neg = usize::MAX;
        let mut best_pos_d = spacing * 2.5;
        let mut best_neg_d = spacing * 2.5;
        for (index, point) in points.iter().enumerate() {
            let dist = point.distance(sample);
            if dist > spacing * 2.5 {
                continue;
            }
            let rel = *point - sample;
            let signed = rel.x * normal.x + rel.y * normal.y;
            if signed > 0.0 && dist < best_pos_d {
                best_pos_d = dist;
                best_pos = index;
            } else if signed < 0.0 && dist < best_neg_d {
                best_neg_d = dist;
                best_neg = index;
            }
        }
        if best_pos != usize::MAX && best_neg != usize::MAX {
            let pair = if best_pos < best_neg {
                [best_pos, best_neg]
            } else {
                [best_neg, best_pos]
            };
            crease_pairs.push(pair);
        }
    }
}

/// Compute pleat/dart pattern offsets, crease pairs, and the material grain direction.
fn build_folds_and_grain(
    piece: &PatternPiece,
    points: &[Vec2],
    boundary_count: usize,
    spacing: f64,
    pleats: &[PleatFold],
) -> (Vec<Vec2>, Vec<f64>, Vec<[usize; 2]>, Vec2) {
    let mut offsets = vec![Vec2::zero(); points.len()];
    let mut lifts = vec![0.0f64; points.len()];
    let mut crease_pairs: Vec<[usize; 2]> = Vec::new();
    let mut grain = Vec2::new(1.0, 0.0);

    for line in &piece.internal_lines {
        let flat = line.path.flatten(0.5);
        if flat.len() < 2 {
            continue;
        }
        let start = flat[0];
        let end = *flat.last().unwrap_or(&start);
        match line.kind {
            InternalLineKind::Grainline => {
                let direction = end - start;
                if direction.length() > 1e-6 {
                    grain = direction;
                }
            }
            InternalLineKind::Dart => {
                if let Some(dart) = line.dart {
                    let apex = dart.apex;
                    let mouth = dart.mouth_center();
                    let axis = mouth - apex;
                    let length = axis.length();
                    if length > 1e-6 {
                        let direction = axis * (1.0 / length);
                        let normal = Vec2::new(-direction.y, direction.x);
                        let leg_a = dart.leg_a - apex;
                        let leg_b = dart.leg_b - apex;
                        let angle_a = direction.cross(leg_a).atan2(direction.dot(leg_a));
                        let angle_b = direction.cross(leg_b).atan2(direction.dot(leg_b));
                        let lo = angle_a.min(angle_b);
                        let hi = angle_a.max(angle_b);
                        let max_radius = leg_a.length().max(leg_b.length());
                        let depth = (dart.intake_mm() * 0.35).clamp(spacing * 0.15, spacing * 0.9);
                        if hi - lo < std::f64::consts::PI && max_radius > 1e-6 {
                            // Close the wedge: map every particle inside the dart wedge onto the
                            // dart axis at the same distance from the apex. The rest shape is the
                            // piece with its dart intake sewn closed; the lift gives the fold a
                            // little volume so the wedge does not start as a flat sliver.
                            for (index, point) in points.iter().enumerate() {
                                let rel = *point - apex;
                                let radius = rel.length();
                                if radius <= 1e-9 || radius > max_radius + spacing * 0.5 {
                                    continue;
                                }
                                let angle = direction.cross(rel).atan2(direction.dot(rel));
                                if angle < lo - 1e-6 || angle > hi + 1e-6 {
                                    continue;
                                }
                                let target = apex + direction * radius;
                                offsets[index] = offsets[index] + (target - *point);
                                let t = (radius / max_radius).clamp(0.0, 1.0);
                                lifts[index] += depth * (std::f64::consts::FRAC_PI_2 * t).sin();
                            }
                            // Crease pairs on both sides of the dart axis, sampled from the
                            // original pattern points before the wedge collapses.
                            let steps =
                                ((length / (spacing * 0.5).max(1.0)).ceil() as usize).max(1);
                            for step in 0..=steps {
                                let sample = apex + axis * (step as f64 / steps as f64);
                                let mut best_pos = usize::MAX;
                                let mut best_neg = usize::MAX;
                                let mut best_pos_d = spacing * 2.5;
                                let mut best_neg_d = spacing * 2.5;
                                for (index, point) in points.iter().enumerate() {
                                    let rel = *point - sample;
                                    let dist = rel.length();
                                    if dist > spacing * 2.5 {
                                        continue;
                                    }
                                    let signed = rel.x * normal.x + rel.y * normal.y;
                                    if signed > 1e-6 && dist < best_pos_d {
                                        best_pos_d = dist;
                                        best_pos = index;
                                    } else if signed < -1e-6 && dist < best_neg_d {
                                        best_neg_d = dist;
                                        best_neg = index;
                                    }
                                }
                                if best_pos != usize::MAX && best_neg != usize::MAX {
                                    let pair = if best_pos < best_neg {
                                        [best_pos, best_neg]
                                    } else {
                                        [best_neg, best_pos]
                                    };
                                    crease_pairs.push(pair);
                                }
                            }
                        }
                    }
                } else {
                    let length = start.distance(end);
                    let depth = (length * 0.12).clamp(spacing * 0.25, spacing * 1.2);
                    add_fold_line(
                        points,
                        boundary_count,
                        spacing,
                        &mut offsets,
                        &mut lifts,
                        &mut crease_pairs,
                        start,
                        end,
                        spacing * 1.2,
                        depth,
                        true,
                    );
                }
            }
            InternalLineKind::Hole => continue,
            InternalLineKind::Guide => {
                add_fold_line(
                    points,
                    boundary_count,
                    spacing,
                    &mut offsets,
                    &mut lifts,
                    &mut crease_pairs,
                    start,
                    end,
                    spacing * 0.9,
                    0.0,
                    true,
                );
            }
        }
    }
    for &(start, end, width, depth, kind, count, pitch, fold_direction) in pleats {
        add_pleat_folds(
            points,
            boundary_count,
            spacing,
            &mut offsets,
            &mut lifts,
            &mut crease_pairs,
            start,
            end,
            width,
            depth,
            kind,
            count,
            pitch,
            fold_direction,
        );
    }
    crease_pairs.sort_unstable();
    crease_pairs.dedup();
    (offsets, lifts, crease_pairs, grain)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pattern::PinTarget;
    use crate::templates::{create_pattern, TemplateKind};

    fn config() -> MeshConfig {
        MeshConfig {
            spacing_mm: 25.0,
            flatten_tolerance_mm: 0.2,
        }
    }

    fn triangle_area_mm2(topo: &ClothTopology) -> f64 {
        topo.triangles
            .iter()
            .map(|t| {
                let a = topo.pattern_positions_mm[t[0]];
                let b = topo.pattern_positions_mm[t[1]];
                let c = topo.pattern_positions_mm[t[2]];
                ((b - a).cross(c - a) * 0.5).abs()
            })
            .sum()
    }

    #[test]
    fn panel_mesh_is_connected_and_matches_area() {
        let pattern = create_pattern(TemplateKind::Panel, None);
        let topo = build_topology(&pattern, &config()).unwrap();
        assert_eq!(topo.pieces.len(), 1);
        assert!(topo.pattern_positions_mm.len() > 100);
        assert!(topo.triangles.len() > 200);
        assert!((topo.total_area_m2 - 0.12).abs() < 1e-9);
        assert!((triangle_area_mm2(&topo) - 120_000.0).abs() < 1e-2);
        assert!(topo.stitch_pairs.is_empty());
        // Top seam: 300 mm / 25 mm = 12 samples, plus the seam end point.
        assert_eq!(topo.pinned_particles.len(), 13);
        assert!(topo.stretch_edges.len() > topo.bend_edges.len());
        assert!(topo.bend_edges.len() > 100);
        assert!(topo.triangles.iter().all(|t| {
            let a = topo.pattern_positions_mm[t[0]];
            let b = topo.pattern_positions_mm[t[1]];
            let c = topo.pattern_positions_mm[t[2]];
            (b - a).cross(c - a) > 0.0
        }));
    }

    #[test]
    fn drape_seams_stitch_matching_points() {
        let pattern = create_pattern(TemplateKind::Drape, None);
        let topo = build_topology(&pattern, &config()).unwrap();
        assert_eq!(topo.pieces.len(), 2);
        assert_eq!(topo.sewing_reports.len(), 1);
        let report = &topo.sewing_reports[0];
        assert!((report.length_a_mm - 500.0).abs() < 1e-9);
        assert!((report.length_b_mm - 500.0).abs() < 1e-9);
        assert_eq!(report.stitch_constraints, 21);
        assert_eq!(topo.stitch_pairs.len(), 21);
        // Both 300 mm top edges are pinned: 12 samples plus the end point each.
        assert_eq!(topo.pinned_particles.len(), 26);
        for pair in &topo.stitch_pairs {
            let a = topo.pattern_positions_mm[pair[0]];
            let b = topo.pattern_positions_mm[pair[1]];
            assert!(a.distance(b) < 1e-9, "seam pair did not start together");
        }
        let (front, back) = (&topo.pieces[0], &topo.pieces[1]);
        assert!((front.area_m2 - 0.15).abs() < 1e-9);
        assert!((back.area_m2 - 0.15).abs() < 1e-9);
    }

    #[test]
    fn seam_ease_and_gather_redistribute_stitches_and_roundtrip() {
        use crate::pattern::SeamEase;
        let mut pattern = create_pattern(TemplateKind::Tshirt, None);
        // Lengthen seam B of the first relation so the pair has a real length difference.
        let relation = pattern.sewing[0].clone();
        let piece_index = pattern
            .pieces
            .iter()
            .position(|piece| piece.id == relation.b.piece)
            .unwrap();
        let segment_id = pattern.pieces[piece_index]
            .seam_lines
            .iter()
            .find(|seam| seam.id == relation.b.seam)
            .and_then(|seam| seam.segment_ids.first().cloned())
            .unwrap();
        let segment_index = pattern.pieces[piece_index]
            .outline
            .segment_index(&segment_id)
            .unwrap();
        let end = pattern.pieces[piece_index].outline.segments[segment_index]
            .geometry
            .to();
        crate::edit::set_outline_point(
            &mut pattern,
            &relation.b.piece,
            Some(&segment_id),
            crate::edit::PointField::To,
            Vec2::new(end.x + 60.0, end.y + 60.0),
        )
        .unwrap();

        let pair_set = |topo: &ClothTopology| -> BTreeSet<[usize; 2]> {
            topo.stitch_pairs.iter().copied().collect()
        };
        pattern.sewing[0].ease = None;
        let plain = build_topology(&pattern, &config()).unwrap();
        pattern.sewing[0].ease = Some(SeamEase::AEase);
        let eased = build_topology(&pattern, &config()).unwrap();
        pattern.sewing[0].ease = Some(SeamEase::AGather);
        let gathered = build_topology(&pattern, &config()).unwrap();
        assert!(eased.sewing_reports[0].length_a_mm != eased.sewing_reports[0].length_b_mm);
        assert_eq!(eased.sewing_reports[0].ease, Some(SeamEase::AEase));
        assert_eq!(gathered.sewing_reports[0].ease, Some(SeamEase::AGather));
        assert_ne!(
            pair_set(&eased),
            pair_set(&gathered),
            "ease and gather must pair different particles"
        );
        assert!(
            pair_set(&eased) != pair_set(&plain) || pair_set(&gathered) != pair_set(&plain),
            "ease/gather must change the stitch distribution from equal-fraction pairing"
        );
        assert!(eased.sewing_reports[0].stitch_constraints > 0);
        assert!(
            eased.sewing_reports[0].stitch_constraints
                >= plain.sewing_reports[0].stitch_constraints
        );
        // Spacing along the seams is reported and differs between ease and gather.
        let e = &eased.sewing_reports[0];
        let g = &gathered.sewing_reports[0];
        assert!(e.spacing_a_mean_mm > 0.0 && e.spacing_b_mean_mm > 0.0);
        assert!(
            (g.spacing_a_max_mm - g.spacing_a_min_mm) > (e.spacing_a_max_mm - e.spacing_a_min_mm),
            "gather must bunch the absorbing seam more than ease: ease span {:.3}-{:.3}, gather span {:.3}-{:.3}",
            e.spacing_a_min_mm, e.spacing_a_max_mm, g.spacing_a_min_mm, g.spacing_a_max_mm
        );
        // The choice and the resulting stitch pairs survive save and open.
        let json = serde_json::to_string(&pattern).unwrap();
        let reopened: Pattern = serde_json::from_str(&json).unwrap();
        assert_eq!(reopened.sewing[0].ease, Some(SeamEase::AGather));
        let reopened_topo = build_topology(&reopened, &config()).unwrap();
        assert_eq!(reopened_topo.stitch_pairs, gathered.stitch_pairs);
        assert_eq!(reopened_topo.sewing_reports, gathered.sewing_reports);
    }

    #[test]
    fn point_pin_chooses_nearest_particle() {
        let mut pattern = create_pattern(TemplateKind::Panel, None);
        pattern.pins[0].target = PinTarget::Point {
            at: Vec2::new(150.0, 400.0),
        };
        let topo = build_topology(&pattern, &config()).unwrap();
        assert_eq!(topo.pinned_particles.len(), 1);
        let pos = topo.pattern_positions_mm[topo.pinned_particles[0]];
        assert_eq!(pos, Vec2::new(150.0, 400.0));
    }

    #[test]
    fn rejects_bad_spacing() {
        let pattern = create_pattern(TemplateKind::Panel, None);
        let err = build_topology(
            &pattern,
            &MeshConfig {
                spacing_mm: 0.5,
                flatten_tolerance_mm: 0.2,
            },
        )
        .unwrap_err();
        assert!(err.to_string().contains("spacing_mm"));
    }
}
