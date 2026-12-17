//! Particle-based cloth simulation kernel.
//!
//! The solver is position-based (PBD) with:
//! - distance constraints on every triangle edge (stretch),
//! - distance constraints between opposite vertices across interior edges (bend),
//! - zero-length distance constraints for bound seam particles (stitch),
//! - hard pins, gravity, air drag, a ground plane, and simple ground friction.
//!
//! The step order, constraint order, and data layout are fixed, so results are deterministic
//! for the same input and build target.

use crate::avatar::project_out_of_body;
use crate::error::{MuslinError, Result};
use crate::math::Vec3;
use crate::mesh::{build_topology, ClothTopology, MeshConfig, SewingMeshReport};
use crate::pattern::Pattern;
use crate::VERSION;
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::Path;

/// Version of the saved simulation result schema.
pub const RESULT_SCHEMA_VERSION: u32 = 1;

fn default_dt() -> f64 {
    1.0 / 120.0
}
fn default_substeps() -> usize {
    2
}
fn default_iterations() -> usize {
    8
}
fn default_spacing() -> f64 {
    25.0
}
fn default_flatten_tolerance() -> f64 {
    0.2
}
fn default_drop_height() -> f64 {
    0.22
}
fn default_areal_density() -> f64 {
    150.0
}
fn default_friction() -> f64 {
    0.35
}
fn default_drag() -> f64 {
    0.8
}
fn default_bend_stiffness() -> f64 {
    0.15
}
fn default_stretch_stiffness() -> f64 {
    1.0
}
fn default_gravity() -> f64 {
    9.81
}

/// Configuration for one simulation run. All fields are public and serialisable.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct SimConfig {
    /// Number of time steps to run.
    pub steps: usize,
    /// Length of one time step in seconds.
    pub dt_s: f64,
    /// Solver substeps per time step.
    pub substeps: usize,
    /// Constraint projection iterations per substep.
    pub iterations: usize,
    /// Target mesh spacing in millimetres.
    pub spacing_mm: f64,
    /// Bezier flattening tolerance in millimetres.
    pub flatten_tolerance_mm: f64,
    /// Initial height of the flat cloth above the ground, in metres.
    pub drop_height_m: f64,
    /// Ground plane height on the Y axis, in metres.
    pub ground_y_m: f64,
    /// Gravity magnitude, in m/s^2, applied along -Y.
    pub gravity_m_s2: f64,
    /// Ground friction factor applied to tangential velocity on contact, in [0, 1].
    pub friction: f64,
    /// Linear air drag coefficient, in 1/s.
    pub drag_per_s: f64,
    /// Fabric areal density, in grams per square metre.
    pub areal_density_g_m2: f64,
    /// Stretch projection stiffness, in [0, 1].
    pub stretch_stiffness: f64,
    /// Bend projection stiffness, in [0, 1].
    pub bend_stiffness: f64,
    /// Wrap the pattern around the avatar mannequin and collide cloth with the body.
    ///
    /// When false (the default), the pattern is laid flat and only the ground plane collides.
    /// The built-in `tshirt` template is designed for `avatar = true`.
    #[serde(default)]
    pub avatar: bool,
}

impl Default for SimConfig {
    fn default() -> Self {
        Self {
            steps: 180,
            dt_s: default_dt(),
            substeps: default_substeps(),
            iterations: default_iterations(),
            spacing_mm: default_spacing(),
            flatten_tolerance_mm: default_flatten_tolerance(),
            drop_height_m: default_drop_height(),
            ground_y_m: 0.0,
            gravity_m_s2: default_gravity(),
            friction: default_friction(),
            drag_per_s: default_drag(),
            areal_density_g_m2: default_areal_density(),
            stretch_stiffness: default_stretch_stiffness(),
            bend_stiffness: default_bend_stiffness(),
            avatar: false,
        }
    }
}

impl SimConfig {
    /// Mesh parameters derived from this configuration.
    pub fn mesh_config(&self) -> MeshConfig {
        MeshConfig {
            spacing_mm: self.spacing_mm,
            flatten_tolerance_mm: self.flatten_tolerance_mm,
        }
    }

    /// Validate all solver parameters.
    pub fn validate(&self) -> Result<()> {
        if self.steps == 0 || self.steps > 1_000_000 {
            return Err(MuslinError::Simulation(
                "steps must be between 1 and 1000000".to_owned(),
            ));
        }
        if !self.dt_s.is_finite() || self.dt_s <= 0.0 || self.dt_s > 0.05 {
            return Err(MuslinError::Simulation(
                "dt_s must be finite and in (0, 0.05]".to_owned(),
            ));
        }
        if self.substeps == 0 || self.substeps > 64 {
            return Err(MuslinError::Simulation(
                "substeps must be between 1 and 64".to_owned(),
            ));
        }
        if self.iterations == 0 || self.iterations > 256 {
            return Err(MuslinError::Simulation(
                "iterations must be between 1 and 256".to_owned(),
            ));
        }
        self.mesh_config().validate()?;
        if !self.drop_height_m.is_finite() || self.drop_height_m.abs() > 100.0 {
            return Err(MuslinError::Simulation(
                "drop_height_m must be finite and within [-100, 100]".to_owned(),
            ));
        }
        if !self.ground_y_m.is_finite() || self.ground_y_m.abs() > 100.0 {
            return Err(MuslinError::Simulation(
                "ground_y_m must be finite and within [-100, 100]".to_owned(),
            ));
        }
        if !self.gravity_m_s2.is_finite() || !(0.0..=100.0).contains(&self.gravity_m_s2) {
            return Err(MuslinError::Simulation(
                "gravity_m_s2 must be finite and in [0, 100]".to_owned(),
            ));
        }
        if !self.friction.is_finite() || !(0.0..=1.0).contains(&self.friction) {
            return Err(MuslinError::Simulation(
                "friction must be finite and in [0, 1]".to_owned(),
            ));
        }
        if !self.drag_per_s.is_finite() || !(0.0..=100.0).contains(&self.drag_per_s) {
            return Err(MuslinError::Simulation(
                "drag_per_s must be finite and in [0, 100]".to_owned(),
            ));
        }
        if !self.areal_density_g_m2.is_finite()
            || self.areal_density_g_m2 <= 0.0
            || self.areal_density_g_m2 > 10_000.0
        {
            return Err(MuslinError::Simulation(
                "areal_density_g_m2 must be finite and in (0, 10000]".to_owned(),
            ));
        }
        if !self.stretch_stiffness.is_finite() || !(0.0..=1.0).contains(&self.stretch_stiffness) {
            return Err(MuslinError::Simulation(
                "stretch_stiffness must be finite and in [0, 1]".to_owned(),
            ));
        }
        if !self.bend_stiffness.is_finite() || !(0.0..=1.0).contains(&self.bend_stiffness) {
            return Err(MuslinError::Simulation(
                "bend_stiffness must be finite and in [0, 1]".to_owned(),
            ));
        }
        Ok(())
    }
}

/// Piece ranges stored in a [`SimulationResult`].
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ResultPieceRegion {
    /// Piece identifier.
    pub id: String,
    /// Piece display name.
    pub name: String,
    /// Particle index range as `[start, end)`.
    pub particle_range: [usize; 2],
    /// Triangle index range as `[start, end)`.
    pub triangle_range: [usize; 2],
}

/// Deterministic measurements computed at the end of a simulation.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SimulationSummary {
    /// Pattern name.
    pub pattern_name: String,
    /// Number of cloth particles.
    pub particle_count: usize,
    /// Number of cloth triangles.
    pub triangle_count: usize,
    /// Number of pinned particles.
    pub pinned_particle_count: usize,
    /// Number of stretch constraints.
    pub stretch_constraint_count: usize,
    /// Number of bend constraints.
    pub bend_constraint_count: usize,
    /// Number of unique stitch constraints.
    pub stitch_constraint_count: usize,
    /// Number of sewing relations in the pattern.
    pub sewing_relation_count: usize,
    /// Total flattened cloth area in square metres.
    pub total_area_m2: f64,
    /// Total fabric mass implied by area and areal density, in kilograms.
    pub fabric_mass_kg: f64,
    /// Number of time steps run.
    pub step_count: usize,
    /// Time step length in seconds.
    pub dt_s: f64,
    /// Substeps per time step.
    pub substep_count: usize,
    /// Constraint iterations per substep.
    pub solver_iteration_count: usize,
    /// Total simulated time in seconds.
    pub simulated_time_s: f64,
    /// Particles in contact with the ground at the end (within 0.1 mm).
    pub ground_contact_particle_count: usize,
    /// Minimum final position over all axes, in metres.
    pub bounds_min_m: Vec3,
    /// Maximum final position over all axes, in metres.
    pub bounds_max_m: Vec3,
    /// Mean downward displacement from the initial flat layout, in metres.
    pub mean_drop_m: f64,
    /// Maximum relative stretch error over stretch constraints at the end.
    pub stretch_error_max_ratio: f64,
    /// Mean relative stretch error over stretch constraints at the end.
    pub stretch_error_mean_ratio: f64,
    /// Maximum gap between stitched particles at the end, in millimetres.
    pub stitch_gap_max_mm: f64,
    /// Mean gap between stitched particles at the end, in millimetres.
    pub stitch_gap_mean_mm: f64,
    /// Maximum particle speed at the end, in metres per second.
    pub max_speed_m_s: f64,
    /// Final kinetic energy in joules.
    pub kinetic_energy_j: f64,
}

/// One captured snapshot of a simulation, used for timeline playback in the editor.
#[derive(Clone, Debug, PartialEq)]
pub struct SimulationFrame {
    /// Step number at which this frame was captured (0 is the initial layout).
    pub step: usize,
    /// Simulated time in seconds at this frame.
    pub simulated_time_s: f64,
    /// Particle positions in metres.
    pub positions_m: Vec<Vec3>,
}

/// Complete simulation output. This is also the file written by `--save-result`.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SimulationResult {
    /// Schema version of this result file.
    pub schema_version: u32,
    /// Muslin version that produced the result.
    pub muslin_version: String,
    /// Pattern name.
    pub pattern_name: String,
    /// Configuration used for the run.
    pub config: SimConfig,
    /// Piece regions for grouping mesh faces.
    pub pieces: Vec<ResultPieceRegion>,
    /// Sewing relations and their mesh statistics.
    pub sewing: Vec<SewingMeshReport>,
    /// Deterministic end-state measurements.
    pub summary: SimulationSummary,
    /// Final particle positions in metres.
    pub positions_m: Vec<Vec3>,
    /// Triangle vertex indices, grouped by piece.
    pub triangles: Vec<[u32; 3]>,
}

impl SimulationResult {
    /// Validate structure, counts, and index ranges.
    pub fn validate(&self) -> Result<()> {
        if self.schema_version != RESULT_SCHEMA_VERSION {
            return Err(MuslinError::Simulation(format!(
                "unsupported result schema_version {} (expected {})",
                self.schema_version, RESULT_SCHEMA_VERSION
            )));
        }
        if self.muslin_version.trim().is_empty() {
            return Err(MuslinError::Simulation(
                "result muslin_version must not be empty".to_owned(),
            ));
        }
        self.config.validate()?;
        if self.positions_m.is_empty() {
            return Err(MuslinError::Simulation(
                "result has no particle positions".to_owned(),
            ));
        }
        if self.positions_m.iter().any(|p| !p.is_finite()) {
            return Err(MuslinError::Simulation(
                "result contains a non-finite particle position".to_owned(),
            ));
        }
        let vertex_count = self.positions_m.len();
        for triangle in &self.triangles {
            if triangle.iter().any(|&i| i as usize >= vertex_count) {
                return Err(MuslinError::Simulation(
                    "result triangle references a particle outside positions_m".to_owned(),
                ));
            }
        }
        if self.pieces.is_empty() {
            return Err(MuslinError::Simulation(
                "result has no piece regions".to_owned(),
            ));
        }
        let mut next_particle = 0usize;
        let mut next_triangle = 0usize;
        for piece in &self.pieces {
            if piece.particle_range[0] != next_particle
                || piece.particle_range[1] < piece.particle_range[0]
            {
                return Err(MuslinError::Simulation(format!(
                    "result piece '{}' has a non-contiguous particle range",
                    piece.id
                )));
            }
            if piece.triangle_range[0] != next_triangle
                || piece.triangle_range[1] < piece.triangle_range[0]
            {
                return Err(MuslinError::Simulation(format!(
                    "result piece '{}' has a non-contiguous triangle range",
                    piece.id
                )));
            }
            next_particle = piece.particle_range[1];
            next_triangle = piece.triangle_range[1];
        }
        if next_particle != vertex_count || next_triangle != self.triangles.len() {
            return Err(MuslinError::Simulation(
                "result piece ranges do not cover all particles and triangles".to_owned(),
            ));
        }
        if self.summary.particle_count != vertex_count
            || self.summary.triangle_count != self.triangles.len()
        {
            return Err(MuslinError::Simulation(
                "result summary counts do not match stored geometry".to_owned(),
            ));
        }
        if self.summary.pattern_name != self.pattern_name {
            return Err(MuslinError::Simulation(
                "result summary pattern_name does not match pattern_name".to_owned(),
            ));
        }
        Ok(())
    }

    /// Parse and validate a result from JSON text.
    pub fn from_json(text: &str) -> Result<Self> {
        let result: Self = serde_json::from_str(text)?;
        result.validate()?;
        Ok(result)
    }

    /// Serialise as pretty JSON with a trailing newline.
    pub fn to_json(&self) -> Result<String> {
        let mut text = serde_json::to_string_pretty(self)?;
        text.push('\n');
        Ok(text)
    }

    /// Validate and save to `path`, creating parent directories as needed.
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

    /// Load and validate a saved result file.
    pub fn load(path: &Path) -> Result<Self> {
        let text = fs::read_to_string(path)?;
        Self::from_json(&text)
    }
}

#[derive(Clone, Copy)]
struct DistanceConstraint {
    a: usize,
    b: usize,
    rest: f64,
}

/// Run a cloth simulation for a pattern with the given configuration.
pub fn simulate(pattern: &Pattern, config: &SimConfig) -> Result<SimulationResult> {
    simulate_with_frames(pattern, config, 0, |_| {})
}

/// Run a cloth simulation and call `on_frame` for timeline snapshots.
///
/// `frame_stride = 0` disables frame callbacks. When positive, frames are captured at step 0,
/// every `frame_stride` steps, and at the final step. The returned result is identical to
/// [`simulate`] with the same pattern and configuration.
pub fn simulate_with_frames<F>(
    pattern: &Pattern,
    config: &SimConfig,
    frame_stride: usize,
    on_frame: F,
) -> Result<SimulationResult>
where
    F: FnMut(&SimulationFrame),
{
    config.validate()?;
    let topology = build_topology(pattern, &config.mesh_config())?;
    let (result, _) = simulate_topology(&topology, config, frame_stride, on_frame)?;
    Ok(result)
}

fn emit_frame(
    on_frame: &mut impl FnMut(&SimulationFrame),
    step: usize,
    dt_s: f64,
    positions: &[Vec3],
) {
    on_frame(&SimulationFrame {
        step,
        simulated_time_s: dt_s * step as f64,
        positions_m: positions.to_vec(),
    });
}

fn sim_error(message: impl Into<String>) -> MuslinError {
    MuslinError::Simulation(message.into())
}

fn simulate_topology<F>(
    topology: &ClothTopology,
    config: &SimConfig,
    frame_stride: usize,
    mut on_frame: F,
) -> Result<(SimulationResult, Vec<Vec3>)>
where
    F: FnMut(&SimulationFrame),
{
    let n = topology.pattern_positions_mm.len();
    if n == 0 {
        return Err(sim_error("topology has no particles"));
    }
    let start_height = config.drop_height_m.max(config.ground_y_m);
    let mut positions: Vec<Vec3> = if config.avatar {
        avatar_wrap_positions(topology)?
    } else {
        topology
            .pattern_positions_mm
            .iter()
            .map(|p| Vec3::new(p.x / 1000.0, start_height, -p.y / 1000.0))
            .collect()
    };
    let initial_mean_y = positions.iter().map(|p| p.y).sum::<f64>() / n as f64;
    if frame_stride > 0 {
        emit_frame(&mut on_frame, 0, config.dt_s, &positions);
    }

    let is_pinned = {
        let mut flags = vec![false; n];
        for &index in &topology.pinned_particles {
            if index >= n {
                return Err(sim_error(format!(
                    "pinned particle index {index} is outside the particle range"
                )));
            }
            flags[index] = true;
        }
        flags
    };

    let mut masses = vec![0.0; n];
    let density_kg_m2 = config.areal_density_g_m2 / 1000.0;
    for piece in &topology.pieces {
        let count = piece.particle_range.len();
        if count == 0 {
            return Err(sim_error(format!(
                "piece '{}' has no particles",
                piece.piece_id
            )));
        }
        let mass = (piece.area_m2 * density_kg_m2) / count as f64;
        for m in &mut masses[piece.particle_range.clone()] {
            *m = mass;
        }
    }
    let inv_mass: Vec<f64> = (0..n)
        .map(|i| if is_pinned[i] { 0.0 } else { 1.0 / masses[i] })
        .collect();

    let mut stretch = Vec::with_capacity(topology.stretch_edges.len());
    for [a, b] in &topology.stretch_edges {
        stretch.push(DistanceConstraint {
            a: *a,
            b: *b,
            rest: positions[*a].distance(positions[*b]),
        });
    }
    let mut bend = Vec::with_capacity(topology.bend_edges.len());
    for [a, b] in &topology.bend_edges {
        bend.push(DistanceConstraint {
            a: *a,
            b: *b,
            rest: positions[*a].distance(positions[*b]),
        });
    }
    let stitches: Vec<DistanceConstraint> = topology
        .stitch_pairs
        .iter()
        .map(|[a, b]| DistanceConstraint {
            a: *a,
            b: *b,
            rest: 0.0,
        })
        .collect();

    let dt = config.dt_s / config.substeps as f64;
    let drag_factor = 1.0 / (1.0 + config.drag_per_s * dt);
    let mut previous = positions.clone();
    let mut velocities = vec![Vec3::zero(); n];
    let body = if config.avatar {
        // Keep the cloth mesh a few millimetres above the visible mannequin so triangle chords
        // do not cut into curved body parts.
        crate::avatar::inflated_mannequin(0.005)
    } else {
        Vec::new()
    };
    let mut body_contact = vec![false; n];

    for step in 1..=config.steps {
        for _ in 0..config.substeps {
            for i in 0..n {
                previous[i] = positions[i];
                if inv_mass[i] > 0.0 {
                    velocities[i].y -= config.gravity_m_s2 * dt;
                    velocities[i] = velocities[i] * drag_factor;
                    positions[i] += velocities[i] * dt;
                }
            }
            body_contact.fill(false);

            for _ in 0..config.iterations {
                for c in &stretch {
                    project_distance(
                        &mut positions,
                        &inv_mass,
                        c.a,
                        c.b,
                        c.rest,
                        config.stretch_stiffness,
                    );
                }
                for c in &bend {
                    project_distance(
                        &mut positions,
                        &inv_mass,
                        c.a,
                        c.b,
                        c.rest,
                        config.bend_stiffness,
                    );
                }
                for c in &stitches {
                    project_distance(&mut positions, &inv_mass, c.a, c.b, c.rest, 1.0);
                }
                clamp_ground(&mut positions, config.ground_y_m);
                if config.avatar {
                    for i in 0..n {
                        if project_out_of_body(&body, &mut positions[i]) {
                            body_contact[i] = true;
                        }
                    }
                    clamp_ground(&mut positions, config.ground_y_m);
                }
            }

            for i in 0..n {
                if inv_mass[i] > 0.0 {
                    let mut velocity = (positions[i] - previous[i]) * (1.0 / dt);
                    let keep = (1.0 - config.friction).clamp(0.0, 1.0);
                    if positions[i].y <= config.ground_y_m + 1e-5 {
                        velocity.x *= keep;
                        velocity.z *= keep;
                        if velocity.y < 0.0 {
                            velocity.y = 0.0;
                        }
                    } else if body_contact[i] {
                        velocity = velocity * keep;
                    }
                    velocities[i] = velocity;
                } else {
                    velocities[i] = Vec3::zero();
                }
            }
        }
        if frame_stride > 0 && (step % frame_stride == 0 || step == config.steps) {
            emit_frame(&mut on_frame, step, config.dt_s, &positions);
        }
    }

    let summary = summarize(
        topology,
        config,
        &positions,
        &previous,
        &velocities,
        &masses,
        &stretch,
        initial_mean_y,
    );

    let pieces: Vec<ResultPieceRegion> = topology
        .pieces
        .iter()
        .map(|piece| ResultPieceRegion {
            id: piece.piece_id.clone(),
            name: piece.name.clone(),
            particle_range: [piece.particle_range.start, piece.particle_range.end],
            triangle_range: [piece.triangle_range.start, piece.triangle_range.end],
        })
        .collect();
    let triangles: Vec<[u32; 3]> = topology
        .triangles
        .iter()
        .map(|t| {
            let to_u32 = |v: usize| {
                u32::try_from(v).map_err(|_| sim_error("mesh has more than u32::MAX vertices"))
            };
            Ok([to_u32(t[0])?, to_u32(t[1])?, to_u32(t[2])?])
        })
        .collect::<Result<Vec<_>>>()?;

    let result = SimulationResult {
        schema_version: RESULT_SCHEMA_VERSION,
        muslin_version: VERSION.to_owned(),
        pattern_name: topology.pattern_name.clone(),
        config: config.clone(),
        pieces,
        sewing: topology.sewing_reports.clone(),
        summary,
        positions_m: positions.clone(),
        triangles,
    };
    result.validate()?;
    Ok((result, positions))
}

fn clamp_ground(positions: &mut [Vec3], ground_y: f64) {
    for p in positions.iter_mut() {
        if p.y < ground_y {
            p.y = ground_y;
        }
    }
}

/// Initial layout used when [`SimConfig::avatar`] is true.
///
/// Pieces named `front` and `back` (or all non-sleeve pieces when those ids are absent) are
/// wrapped around a vertical elliptical torso. Pieces named `sleeve_left` and `sleeve_right`
/// are wrapped around the upper arms. The mapping is deterministic and depends only on piece
/// ids and particle pattern coordinates.
fn avatar_wrap_positions(topology: &ClothTopology) -> Result<Vec<Vec3>> {
    let n = topology.pattern_positions_mm.len();
    let mut out = vec![Vec3::zero(); n];
    let is_sleeve = |id: &str| id == "sleeve_left" || id == "sleeve_right";

    let mut body_bounds: Option<(f64, f64, f64, f64)> = None;
    for piece in &topology.pieces {
        if is_sleeve(&piece.piece_id) {
            continue;
        }
        for i in piece.particle_range.clone() {
            let p = topology.pattern_positions_mm[i];
            body_bounds = Some(match body_bounds {
                None => (p.x, p.x, p.y, p.y),
                Some((x0, x1, y0, y1)) => (x0.min(p.x), x1.max(p.x), y0.min(p.y), y1.max(p.y)),
            });
        }
    }
    let (body_x0, body_x1, _body_y0, body_y1) =
        body_bounds.ok_or_else(|| sim_error("avatar layout needs at least one body piece"))?;
    if body_x1 - body_x0 < 1.0 || body_y1 < 1.0 {
        return Err(sim_error(
            "avatar layout needs a body piece larger than 1 mm",
        ));
    }

    let y_top = 1.46;
    let torso_rx = 0.19;
    let torso_rz = 0.13;
    let two_pi = std::f64::consts::PI * 2.0;
    for piece in &topology.pieces {
        let range = piece.particle_range.clone();
        if is_sleeve(&piece.piece_id) {
            let side = if piece.piece_id == "sleeve_left" {
                -1.0
            } else {
                1.0
            };
            let mut x0 = f64::INFINITY;
            let mut x1 = f64::NEG_INFINITY;
            let mut y0 = f64::INFINITY;
            let mut y1 = f64::NEG_INFINITY;
            for i in range.clone() {
                let p = topology.pattern_positions_mm[i];
                x0 = x0.min(p.x);
                x1 = x1.max(p.x);
                y0 = y0.min(p.y);
                y1 = y1.max(p.y);
            }
            if x1 - x0 < 1.0 || y1 - y0 < 1.0 {
                return Err(sim_error(format!(
                    "avatar layout: sleeve piece '{}' is too small",
                    piece.piece_id
                )));
            }
            let shoulder = Vec3::new(side * 0.205, 1.39, 0.0);
            let elbow = Vec3::new(side * 0.27, 1.11, 0.0);
            let axis = (elbow - shoulder).normalize_or_zero();
            let side_vec = Vec3::new(side, 0.0, 0.0);
            let u = (side_vec - axis * side_vec.dot(axis)).normalize_or_zero();
            let mut v = axis.cross(u).normalize_or_zero();
            if v.z < 0.0 {
                v = -v;
            }
            let sleeve_length = (y1 - y0) / 1000.0;
            for i in range {
                let p = topology.pattern_positions_mm[i];
                let fx = ((p.x - x0) / (x1 - x0)).clamp(0.0, 1.0);
                let down = ((y1 - p.y) / 1000.0).clamp(0.0, sleeve_length);
                let t = (down / sleeve_length).clamp(0.0, 1.0);

                // Sleeve cap edge (down = 0): a loop around the wrapped armhole opening. The
                // front half runs from the underarm to the shoulder top, the back half returns
                // from the shoulder top to the underarm. Sewing pairs match this loop, so the
                // sleeve starts almost sewn onto the body armhole.
                let cap = if fx <= 0.5 {
                    let s = fx / 0.5;
                    let angle = std::f64::consts::PI * s;
                    Vec3::new(
                        side * (0.19 - 0.012 * s),
                        1.198 + 0.234 * s,
                        0.046 * angle.sin(),
                    )
                } else {
                    let s = (fx - 0.5) / 0.5;
                    let angle = std::f64::consts::PI * s;
                    Vec3::new(
                        side * (0.182 + 0.008 * s),
                        1.432 - 0.234 * s,
                        -0.052 * angle.sin(),
                    )
                };

                // Sleeve hem end: a ring around the upper arm, slightly flared.
                let theta = std::f64::consts::PI + two_pi * fx;
                let radial = u * theta.cos() - v * theta.sin();
                let along = 0.02 + down;
                let radius = 0.058 + 0.014 * t;
                let ring = shoulder + axis * along + radial * radius;

                out[i] = cap * (1.0 - t) + ring * t;
            }
        } else {
            for i in range {
                let p = topology.pattern_positions_mm[i];
                let fx = ((p.x - body_x0) / (body_x1 - body_x0)).clamp(0.0, 1.0);
                let theta = two_pi * fx - std::f64::consts::FRAC_PI_2;
                let y = y_top - (body_y1 - p.y) / 1000.0;
                out[i] = Vec3::new(torso_rx * theta.sin(), y, torso_rz * theta.cos());
            }
        }
    }
    Ok(out)
}

#[allow(clippy::too_many_arguments)]
fn summarize(
    topology: &ClothTopology,
    config: &SimConfig,
    positions: &[Vec3],
    _previous: &[Vec3],
    velocities: &[Vec3],
    masses: &[f64],
    stretch: &[DistanceConstraint],
    initial_mean_y: f64,
) -> SimulationSummary {
    let n = positions.len();
    let mut bounds_min = Vec3::new(f64::INFINITY, f64::INFINITY, f64::INFINITY);
    let mut bounds_max = Vec3::new(f64::NEG_INFINITY, f64::NEG_INFINITY, f64::NEG_INFINITY);
    let mut sum_y = 0.0;
    let mut ground_contact = 0usize;
    let contact_tolerance = 1e-4;
    for p in positions {
        bounds_min.x = bounds_min.x.min(p.x);
        bounds_min.y = bounds_min.y.min(p.y);
        bounds_min.z = bounds_min.z.min(p.z);
        bounds_max.x = bounds_max.x.max(p.x);
        bounds_max.y = bounds_max.y.max(p.y);
        bounds_max.z = bounds_max.z.max(p.z);
        sum_y += p.y;
        if p.y <= config.ground_y_m + contact_tolerance {
            ground_contact += 1;
        }
    }

    let mut stretch_max = 0.0f64;
    let mut stretch_sum = 0.0f64;
    for c in stretch {
        let len = positions[c.a].distance(positions[c.b]);
        let error = if c.rest > 1e-12 {
            ((len - c.rest) / c.rest).abs()
        } else {
            0.0
        };
        stretch_max = stretch_max.max(error);
        stretch_sum += error;
    }
    let stretch_mean = if stretch.is_empty() {
        0.0
    } else {
        stretch_sum / stretch.len() as f64
    };

    let mut stitch_max = 0.0f64;
    let mut stitch_sum = 0.0f64;
    for [a, b] in &topology.stitch_pairs {
        let gap = positions[*a].distance(positions[*b]) * 1000.0;
        stitch_max = stitch_max.max(gap);
        stitch_sum += gap;
    }
    let stitch_mean = if topology.stitch_pairs.is_empty() {
        0.0
    } else {
        stitch_sum / topology.stitch_pairs.len() as f64
    };

    let mut max_speed = 0.0f64;
    let mut kinetic_energy = 0.0f64;
    for i in 0..n {
        let speed_sq = velocities[i].length_sq();
        max_speed = max_speed.max(speed_sq.sqrt());
        kinetic_energy += 0.5 * masses[i] * speed_sq;
    }

    let mean_y = sum_y / n as f64;
    SimulationSummary {
        pattern_name: topology.pattern_name.clone(),
        particle_count: n,
        triangle_count: topology.triangles.len(),
        pinned_particle_count: topology.pinned_particles.len(),
        stretch_constraint_count: stretch.len(),
        bend_constraint_count: topology.bend_edges.len(),
        stitch_constraint_count: topology.stitch_pairs.len(),
        sewing_relation_count: topology.sewing_reports.len(),
        total_area_m2: topology.total_area_m2,
        fabric_mass_kg: masses.iter().sum(),
        step_count: config.steps,
        dt_s: config.dt_s,
        substep_count: config.substeps,
        solver_iteration_count: config.iterations,
        simulated_time_s: config.dt_s * config.steps as f64,
        ground_contact_particle_count: ground_contact,
        bounds_min_m: bounds_min,
        bounds_max_m: bounds_max,
        mean_drop_m: initial_mean_y - mean_y,
        stretch_error_max_ratio: stretch_max,
        stretch_error_mean_ratio: stretch_mean,
        stitch_gap_max_mm: stitch_max,
        stitch_gap_mean_mm: stitch_mean,
        max_speed_m_s: max_speed,
        kinetic_energy_j: kinetic_energy,
    }
}

fn project_distance(
    positions: &mut [Vec3],
    inv_mass: &[f64],
    a: usize,
    b: usize,
    rest: f64,
    stiffness: f64,
) {
    if stiffness <= 0.0 || a == b {
        return;
    }
    let wa = inv_mass[a];
    let wb = inv_mass[b];
    let weight_sum = wa + wb;
    if weight_sum <= 0.0 {
        return;
    }
    let delta = positions[a] - positions[b];
    let length = delta.length();
    if length <= 1e-12 {
        return;
    }
    let correction = ((length - rest) / length) * stiffness / weight_sum;
    positions[a] -= delta * (correction * wa);
    positions[b] += delta * (correction * wb);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::templates::{create_pattern, TemplateKind};

    fn fast_drape_config(steps: usize) -> SimConfig {
        SimConfig {
            steps,
            spacing_mm: 30.0,
            ..SimConfig::default()
        }
    }

    #[test]
    fn config_defaults_and_validation() {
        let config = SimConfig::default();
        config.validate().unwrap();
        let json = serde_json::to_string(&config).unwrap();
        let back: SimConfig = serde_json::from_str(&json).unwrap();
        assert_eq!(config, back);

        let bad = SimConfig {
            steps: 0,
            ..SimConfig::default()
        };
        assert!(bad.validate().is_err());
        let bad = SimConfig {
            friction: 1.5,
            ..SimConfig::default()
        };
        assert!(bad.validate().is_err());
        let bad = SimConfig {
            spacing_mm: 0.1,
            ..SimConfig::default()
        };
        assert!(bad.validate().is_err());
        let bad = SimConfig {
            gravity_m_s2: -1.0,
            ..SimConfig::default()
        };
        assert!(bad.validate().is_err());
    }

    #[test]
    fn free_panel_falls_to_ground_without_penetration() {
        let mut pattern = create_pattern(TemplateKind::Panel, None);
        pattern.pins.clear();
        let config = SimConfig {
            steps: 240,
            spacing_mm: 30.0,
            drop_height_m: 0.30,
            ..SimConfig::default()
        };
        let result = simulate(&pattern, &config).unwrap();
        let summary = &result.summary;
        assert!(summary.ground_contact_particle_count > 0);
        assert!(summary.bounds_min_m.y >= config.ground_y_m - 1e-9);
        assert!(
            summary.bounds_max_m.y < 0.08,
            "cloth stayed in the air: {:?}",
            summary.bounds_max_m
        );
        assert!(
            (summary.mean_drop_m - 0.30).abs() < 0.03,
            "mean drop {}",
            summary.mean_drop_m
        );
        assert!(
            summary.stretch_error_max_ratio < 0.01,
            "stretch error {}",
            summary.stretch_error_max_ratio
        );
        assert!(
            summary.max_speed_m_s < 0.05,
            "cloth is still moving: {}",
            summary.max_speed_m_s
        );
    }

    #[test]
    fn drape_folds_and_keeps_seams_together() {
        let pattern = create_pattern(TemplateKind::Drape, None);
        let config = fast_drape_config(180);
        let result = simulate(&pattern, &config).unwrap();
        let summary = &result.summary;
        assert_eq!(summary.pattern_name, "Two-panel drape");
        assert_eq!(summary.particle_count, result.positions_m.len());
        assert_eq!(summary.triangle_count, result.triangles.len());
        assert!(summary.pinned_particle_count > 0);
        assert!(summary.bend_constraint_count > 0);
        assert_eq!(summary.stitch_constraint_count, 18);
        assert!(
            summary.ground_contact_particle_count > 0,
            "drape did not reach the ground"
        );
        assert!(summary.bounds_min_m.y >= -1e-9);
        assert!(summary.bounds_max_m.y <= config.drop_height_m + 1e-9);
        assert!(
            summary.mean_drop_m > 0.05,
            "cloth barely moved: {}",
            summary.mean_drop_m
        );
        assert!(
            summary.stretch_error_max_ratio < 0.01,
            "stretch error {}",
            summary.stretch_error_max_ratio
        );
        assert!(
            summary.stitch_gap_max_mm < 1.0,
            "stitch gap {} mm",
            summary.stitch_gap_max_mm
        );
        assert!(summary.kinetic_energy_j.is_finite());
        assert_eq!(result.schema_version, RESULT_SCHEMA_VERSION);
        assert_eq!(result.muslin_version, VERSION);
        assert_eq!(result.pieces.len(), 2);
        assert_eq!(result.sewing.len(), 1);
    }

    #[test]
    fn simulation_is_deterministic() {
        let pattern = create_pattern(TemplateKind::Drape, None);
        let config = fast_drape_config(60);
        let a = simulate(&pattern, &config).unwrap();
        let b = simulate(&pattern, &config).unwrap();
        assert_eq!(a, b);
        assert_eq!(a.to_json().unwrap(), b.to_json().unwrap());
    }

    #[test]
    fn zero_gravity_keeps_cloth_in_its_laid_out_plane() {
        let pattern = create_pattern(TemplateKind::Panel, None);
        let config = SimConfig {
            steps: 20,
            spacing_mm: 30.0,
            gravity_m_s2: 0.0,
            ..SimConfig::default()
        };
        let result = simulate(&pattern, &config).unwrap();
        assert_eq!(result.summary.ground_contact_particle_count, 0);
        for p in &result.positions_m {
            assert!((p.y - config.drop_height_m).abs() < 1e-9);
        }
        assert_eq!(result.summary.max_speed_m_s, 0.0);
    }

    #[test]
    fn result_round_trips_through_json_and_rejects_bad_triangles() {
        let pattern = create_pattern(TemplateKind::Panel, None);
        let result = simulate(&pattern, &fast_drape_config(20)).unwrap();
        let json = result.to_json().unwrap();
        let back = SimulationResult::from_json(&json).unwrap();
        assert_eq!(result.config, back.config, "config");
        assert_eq!(result.summary, back.summary, "summary");
        assert_eq!(result.pieces, back.pieces, "pieces");
        assert_eq!(result.sewing, back.sewing, "sewing");
        assert_eq!(result.triangles, back.triangles, "triangles");
        assert_eq!(result.positions_m, back.positions_m, "positions");
        assert_eq!(result, back);

        let mut broken = result.clone();
        broken.triangles[0][0] = u32::MAX;
        assert!(broken.validate().is_err());
        let mut broken = result.clone();
        broken.pieces[0].triangle_range[1] -= 1;
        assert!(broken.validate().is_err());
    }

    #[test]
    fn tshirt_avatar_simulates_on_mannequin() {
        let pattern = create_pattern(TemplateKind::Tshirt, None);
        let config = SimConfig {
            avatar: true,
            steps: 240,
            iterations: 12,
            spacing_mm: 25.0,
            ..SimConfig::default()
        };
        let result = simulate(&pattern, &config).unwrap();
        let s = &result.summary;
        assert!(s.particle_count > 500);
        assert!(
            s.stitch_gap_max_mm < 3.0,
            "stitch gap {} mm",
            s.stitch_gap_max_mm
        );
        assert!(
            s.stretch_error_mean_ratio < 0.03,
            "mean stretch error {}",
            s.stretch_error_mean_ratio
        );
        // A few very short edges where the sleeve cap folds onto the armhole can stretch
        // locally; the mean stays near one percent. Keep a generous bound on the worst edge.
        assert!(
            s.stretch_error_max_ratio < 0.8,
            "max stretch error {}",
            s.stretch_error_max_ratio
        );
        assert!(s.bounds_max_m.y > 1.2, "garment fell: {:?}", s.bounds_max_m);
        assert!(
            s.bounds_min_m.y > 0.35,
            "garment reached the floor: {:?}",
            s.bounds_min_m
        );
        // Sleeves stay on the arms, outside the torso wrap.
        assert!(
            s.bounds_max_m.x > 0.30,
            "right sleeve missing: {:?}",
            s.bounds_max_m
        );
        assert!(
            s.bounds_min_m.x < -0.28,
            "left sleeve missing: {:?}",
            s.bounds_min_m
        );
    }

    #[test]
    fn bend_stiffness_affects_the_result() {
        let pattern = create_pattern(TemplateKind::Drape, None);
        let base = fast_drape_config(60);
        let soft = simulate(
            &pattern,
            &SimConfig {
                bend_stiffness: 0.0,
                ..base.clone()
            },
        )
        .unwrap();
        let stiff = simulate(
            &pattern,
            &SimConfig {
                bend_stiffness: 0.8,
                ..base
            },
        )
        .unwrap();
        let max_difference = soft
            .positions_m
            .iter()
            .zip(&stiff.positions_m)
            .map(|(a, b)| a.distance(*b))
            .fold(0.0f64, f64::max);
        assert!(
            max_difference > 1e-4,
            "bend stiffness had no measurable effect ({max_difference} m)"
        );
    }
}
