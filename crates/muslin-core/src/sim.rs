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

use crate::avatar::{
    inflated_mannequin_custom, project_out_of_body, AvatarMeasurements, AvatarSpec, BodyMotion,
    BodyPose, BodySize, PoseBlend,
};
use crate::body::{AvatarCollider, ImportedAvatar};
use crate::error::{MuslinError, Result};
use crate::fabric::{FabricKind, FabricParams};
use crate::math::{Vec2, Vec3};
use crate::mesh::{build_topology, ClothTopology, MeshConfig, SewingMeshReport, TackTargetPair};
use crate::pattern::{Pattern, TrimKind};
use crate::trims::{TrimBinding, TrimBodyKind};
use crate::VERSION;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::fmt;
use std::fs;
use std::path::Path;
use std::str::FromStr;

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
fn default_fabric() -> FabricKind {
    FabricKind::CottonPoplin
}
fn default_body_size() -> BodySize {
    BodySize::Medium
}
fn default_body_pose() -> BodyPose {
    BodyPose::APose
}
fn default_wind_direction() -> Vec3 {
    Vec3::new(0.0, 0.0, 1.0)
}
fn default_self_collision() -> bool {
    true
}
fn default_self_collision_margin_mm() -> f64 {
    4.0
}
fn default_layer_gap_mm() -> f64 {
    2.0
}
fn default_wind_drag_coefficient() -> f64 {
    1.2
}
fn default_wind_gust_hz() -> f64 {
    0.8
}

/// Pressure integration mode. `Direct` is the v0.3/v0.4 explicit normal force. `Implicit` adds a
/// per-substep CFL velocity limit on the pressure component so high pressure on light fabric does
/// not destabilise the explicit step.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PressureMode {
    /// Explicit pressure force along cloth normals (existing behaviour).
    #[default]
    Direct,
    /// Implicit/CFL-limited pressure velocity update along cloth normals.
    Implicit,
}

impl PressureMode {
    /// Identifier used in files, CLI, and MCP.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Direct => "direct",
            Self::Implicit => "implicit",
        }
    }
}

impl fmt::Display for PressureMode {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

impl FromStr for PressureMode {
    type Err = MuslinError;

    fn from_str(value: &str) -> Result<Self> {
        match value.trim().to_ascii_lowercase().as_str() {
            "direct" | "explicit" => Ok(Self::Direct),
            "implicit" | "cfl" => Ok(Self::Implicit),
            other => Err(MuslinError::Simulation(format!(
                "unknown pressure mode '{other}' (expected direct or implicit)"
            ))),
        }
    }
}

/// Constraint solver variant. `Pbd` is the default v0.3/v0.4 position-based projection. `Xpbd`
/// is an optional extended position-based variant with compliance and Lagrange multipliers,
/// kept for comparison and evaluation.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SolverKind {
    /// Position-based dynamics projection (default).
    #[default]
    Pbd,
    /// Extended position-based dynamics with compliance and Lagrange multipliers.
    Xpbd,
}

impl SolverKind {
    /// Identifier used in files, CLI, and MCP.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Pbd => "pbd",
            Self::Xpbd => "xpbd",
        }
    }
}

impl fmt::Display for SolverKind {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

impl FromStr for SolverKind {
    type Err = MuslinError;

    fn from_str(value: &str) -> Result<Self> {
        match value.trim().to_ascii_lowercase().as_str() {
            "pbd" | "position_based" => Ok(Self::Pbd),
            "xpbd" | "extended" => Ok(Self::Xpbd),
            other => Err(MuslinError::Simulation(format!(
                "unknown solver '{other}' (expected pbd or xpbd)"
            ))),
        }
    }
}

/// Per-layer material and pressure override for layered garments.
///
/// Layer numbers match [`crate::pattern::PatternPiece::layer`] and higher layers sit outside
/// lower layers. A layer setting overrides the global fabric for pieces on that layer that do
/// not have an explicit `piece_fabrics` entry, and scales `pressure_pa` by `pressure_scale`
/// (0 = uninflated, 1 = base pressure, 2 = double pressure).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct LayerSetting {
    /// Collision layer number matching the pattern pieces.
    pub layer: i32,
    /// Fabric preset for this layer. `None` uses the global fabric.
    #[serde(default)]
    pub fabric: Option<FabricKind>,
    /// Pressure multiplier in `[0, 2]`.
    #[serde(default = "default_pressure_scale")]
    pub pressure_scale: f64,
}

fn default_pressure_scale() -> f64 {
    1.0
}

impl Default for LayerSetting {
    fn default() -> Self {
        Self {
            layer: 0,
            fabric: None,
            pressure_scale: 1.0,
        }
    }
}

impl LayerSetting {
    /// Validate the pressure multiplier.
    pub fn validate(&self) -> Result<()> {
        if !self.pressure_scale.is_finite() || !(0.0..=2.0).contains(&self.pressure_scale) {
            return Err(sim_error(format!(
                "layer {} pressure_scale must be finite and in [0, 2]",
                self.layer
            )));
        }
        Ok(())
    }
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
    /// Fabric preset that supplied the default material values.
    #[serde(default = "default_fabric")]
    pub fabric: FabricKind,
    /// Cloth thickness in millimetres.
    #[serde(default = "default_thickness")]
    pub thickness_mm: f64,
    /// Extra shear projection stiffness on bias edges, in [0, 1].
    #[serde(default)]
    pub shear_stiffness: f64,
    /// Enable particle cloth self-collision with a spatial hash.
    #[serde(default = "default_self_collision")]
    pub self_collision: bool,
    /// Minimum separation margin for cloth self-collision in millimetres.
    #[serde(default = "default_self_collision_margin_mm")]
    pub self_collision_margin_mm: f64,
    /// Extra separation per layer difference in millimetres.
    #[serde(default = "default_layer_gap_mm")]
    pub layer_gap_mm: f64,
    /// Constant wind speed in metres per second.
    #[serde(default)]
    pub wind_speed_m_s: f64,
    /// Wind direction vector (normalised by the solver).
    #[serde(default = "default_wind_direction")]
    pub wind_direction: Vec3,
    /// Peak gust speed added to constant wind, in metres per second.
    #[serde(default)]
    pub wind_gust_m_s: f64,
    /// Gust frequency in hertz.
    #[serde(default = "default_wind_gust_hz")]
    pub wind_gust_hz: f64,
    /// Aerodynamic drag coefficient used for wind force.
    #[serde(default = "default_wind_drag_coefficient")]
    pub wind_drag_coefficient: f64,
    /// Pressure in pascals applied along cloth normals. Positive inflates, negative deflates.
    #[serde(default)]
    pub pressure_pa: f64,
    /// Pieces affected by pressure. Empty means all pieces.
    #[serde(default)]
    pub pressure_pieces: Vec<String>,
    /// Avatar body size preset.
    #[serde(default = "default_body_size")]
    pub body_size: BodySize,
    /// Avatar pose preset.
    #[serde(default = "default_body_pose")]
    pub body_pose: BodyPose,
    /// Optional custom avatar measurements overriding the size preset.
    #[serde(default)]
    pub avatar_measurements: Option<AvatarMeasurements>,
    /// Optional linear blend between two poses. Overrides `body_pose` when set.
    #[serde(default)]
    pub pose_blend: Option<PoseBlend>,
    /// Per-piece fabric overrides keyed by piece id. Pieces without an entry use the global
    /// fabric and material fields.
    #[serde(default)]
    pub piece_fabrics: BTreeMap<String, FabricKind>,
    /// Pressure integration mode. Default is the existing direct force.
    #[serde(default)]
    pub pressure_mode: PressureMode,
    /// Constraint solver variant. Default is `pbd`.
    #[serde(default)]
    pub solver: SolverKind,
    /// Number of steps over which sewing stages activate one by one when a pattern has more
    /// than one sewing stage. `None` spreads the stages over the whole run (default).
    #[serde(default)]
    pub sewing_ramp_steps: Option<usize>,
    /// Generate the skeleton, skin weights, and walk/turn clips and attach them to the result.
    #[serde(default)]
    pub rig_animation: bool,
    /// Imported triangle-mesh avatar (OBJ or glTF/GLB). When set, cloth collides with this body
    /// instead of the parametric mannequin, and an animation clip is played over the run.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub imported_avatar: Option<ImportedAvatar>,
    /// Per-layer fabric and pressure settings for layered garments. Empty uses the global
    /// fabric and pressure scale 1.0 for every layer.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub layer_settings: Vec<LayerSetting>,
    /// Built-in procedural body motion played during the run (requires `avatar = true` and no
    /// imported avatar).
    #[serde(default)]
    pub body_motion: BodyMotion,
    /// Number of full motion cycles over the run when `body_motion` is not `None`.
    #[serde(default = "default_motion_cycles")]
    pub body_motion_cycles: u32,
}

fn default_motion_cycles() -> u32 {
    1
}

fn default_thickness() -> f64 {
    0.25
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
            fabric: default_fabric(),
            thickness_mm: default_thickness(),
            shear_stiffness: 0.35,
            self_collision: default_self_collision(),
            self_collision_margin_mm: default_self_collision_margin_mm(),
            layer_gap_mm: default_layer_gap_mm(),
            wind_speed_m_s: 0.0,
            wind_direction: default_wind_direction(),
            wind_gust_m_s: 0.0,
            wind_gust_hz: default_wind_gust_hz(),
            wind_drag_coefficient: default_wind_drag_coefficient(),
            pressure_pa: 0.0,
            pressure_pieces: Vec::new(),
            body_size: default_body_size(),
            body_pose: default_body_pose(),
            avatar_measurements: None,
            pose_blend: None,
            piece_fabrics: BTreeMap::new(),
            pressure_mode: PressureMode::Direct,
            solver: SolverKind::Pbd,
            sewing_ramp_steps: None,
            rig_animation: false,
            imported_avatar: None,
            layer_settings: Vec::new(),
            body_motion: BodyMotion::None,
            body_motion_cycles: default_motion_cycles(),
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

    /// Apply a fabric preset to the material fields. Other fields stay unchanged.
    pub fn apply_fabric(&mut self, kind: FabricKind) {
        let params = kind.params();
        self.fabric = kind;
        self.areal_density_g_m2 = params.density_g_m2;
        self.thickness_mm = params.thickness_mm;
        self.stretch_stiffness = params.stretch_stiffness;
        self.bend_stiffness = params.bend_stiffness;
        self.shear_stiffness = params.shear_stiffness;
        self.friction = params.friction;
        self.drag_per_s = params.drag_per_s;
    }

    /// Create a default configuration with a fabric preset applied.
    pub fn with_fabric(kind: FabricKind) -> Self {
        let mut config = Self::default();
        config.apply_fabric(kind);
        config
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
        if !self.thickness_mm.is_finite() || !(0.01..=20.0).contains(&self.thickness_mm) {
            return Err(MuslinError::Simulation(
                "thickness_mm must be finite and in [0.01, 20]".to_owned(),
            ));
        }
        if !self.shear_stiffness.is_finite() || !(0.0..=1.0).contains(&self.shear_stiffness) {
            return Err(MuslinError::Simulation(
                "shear_stiffness must be finite and in [0, 1]".to_owned(),
            ));
        }
        if !self.self_collision_margin_mm.is_finite()
            || !(0.0..=50.0).contains(&self.self_collision_margin_mm)
        {
            return Err(MuslinError::Simulation(
                "self_collision_margin_mm must be finite and in [0, 50]".to_owned(),
            ));
        }
        if !self.layer_gap_mm.is_finite() || !(0.0..=50.0).contains(&self.layer_gap_mm) {
            return Err(MuslinError::Simulation(
                "layer_gap_mm must be finite and in [0, 50]".to_owned(),
            ));
        }
        if !self.wind_speed_m_s.is_finite()
            || !(0.0..=100.0).contains(&self.wind_speed_m_s)
            || !self.wind_gust_m_s.is_finite()
            || !(0.0..=100.0).contains(&self.wind_gust_m_s)
        {
            return Err(MuslinError::Simulation(
                "wind_speed_m_s and wind_gust_m_s must be finite and in [0, 100]".to_owned(),
            ));
        }
        if !self.wind_gust_hz.is_finite() || !(0.0..=20.0).contains(&self.wind_gust_hz) {
            return Err(MuslinError::Simulation(
                "wind_gust_hz must be finite and in [0, 20]".to_owned(),
            ));
        }
        if !self.wind_direction.is_finite() {
            return Err(MuslinError::Simulation(
                "wind_direction must be finite".to_owned(),
            ));
        }
        if (self.wind_speed_m_s > 0.0 || self.wind_gust_m_s > 0.0)
            && self.wind_direction.length_sq() <= 1e-18
        {
            return Err(MuslinError::Simulation(
                "wind_direction must not be zero when wind is enabled".to_owned(),
            ));
        }
        if !self.wind_drag_coefficient.is_finite()
            || !(0.0..=5.0).contains(&self.wind_drag_coefficient)
        {
            return Err(MuslinError::Simulation(
                "wind_drag_coefficient must be finite and in [0, 5]".to_owned(),
            ));
        }
        if !self.pressure_pa.is_finite() || !(-200_000.0..=200_000.0).contains(&self.pressure_pa) {
            return Err(MuslinError::Simulation(
                "pressure_pa must be finite and in [-200000, 200000]".to_owned(),
            ));
        }
        if let Some(measurements) = &self.avatar_measurements {
            measurements.validate()?;
        }
        if let Some(avatar) = &self.imported_avatar {
            avatar.validate()?;
        }
        if let Some(blend) = &self.pose_blend {
            blend.validate()?;
        }
        if let Some(ramp) = self.sewing_ramp_steps {
            if ramp == 0 || ramp > self.steps {
                return Err(MuslinError::Simulation(
                    "sewing_ramp_steps must be between 1 and steps".to_owned(),
                ));
            }
        }
        let mut seen_layers = std::collections::BTreeSet::new();
        for setting in &self.layer_settings {
            setting.validate()?;
            if !seen_layers.insert(setting.layer) {
                return Err(MuslinError::Simulation(format!(
                    "duplicate layer setting for layer {}",
                    setting.layer
                )));
            }
        }
        if self.body_motion_cycles == 0 || self.body_motion_cycles > 100 {
            return Err(MuslinError::Simulation(
                "body_motion_cycles must be in [1, 100]".to_owned(),
            ));
        }
        if self.body_motion != BodyMotion::None && self.imported_avatar.is_some() {
            return Err(MuslinError::Simulation(
                "body_motion cannot be combined with an imported_avatar".to_owned(),
            ));
        }
        if self.body_motion != BodyMotion::None && !self.avatar {
            return Err(MuslinError::Simulation(
                "body_motion requires avatar = true".to_owned(),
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
    /// Highest sewing stage used by the pattern (0 when all relations are in the first stage).
    #[serde(default)]
    pub sewing_max_stage: u32,
    /// Number of steps used to activate sewing stages (0 when there is only one stage).
    #[serde(default)]
    pub sewing_ramp_steps: usize,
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
    /// Number of extra shear constraints on bias edges.
    #[serde(default)]
    pub shear_constraint_count: usize,
    /// Number of crease and fold constraints from pleats, darts, and guide lines.
    #[serde(default)]
    pub fold_constraint_count: usize,
    /// Number of resolved tack constraints.
    #[serde(default)]
    pub tack_constraint_count: usize,
    /// Number of trim objects (buttons, zippers, piping) attached to the cloth.
    #[serde(default)]
    pub trim_count: usize,
    /// Number of buttonholes in the pattern.
    #[serde(default)]
    pub buttonhole_count: usize,
    /// Number of button closures active in the simulation.
    #[serde(default)]
    pub fastened_button_count: usize,
    /// Number of zipper cross-line constraints.
    #[serde(default)]
    pub zipper_constraint_count: usize,
    /// Number of zipper stations that are open.
    #[serde(default)]
    pub zipper_open_count: usize,
    /// Number of cloth-trim collision projections in the final solver iteration.
    #[serde(default)]
    pub trim_collision_count: usize,
    /// Number of trim collision volumes active in the solver.
    #[serde(default)]
    pub trim_collider_count: usize,
    /// Number of rigid trim bodies solved against cloth.
    #[serde(default)]
    pub trim_body_count: usize,
    /// Number of cloth contacts resolved for rigid trim bodies during the run.
    #[serde(default)]
    pub trim_body_collision_count: usize,
    /// Number of zipper teeth in all zippers.
    #[serde(default)]
    pub zipper_tooth_count: usize,
    /// Number of zipper teeth passed by the slider (open).
    #[serde(default)]
    pub zipper_open_tooth_count: usize,
    /// Fabric preset that produced the material values.
    #[serde(default)]
    pub fabric: FabricKind,
    /// Whether self-collision was enabled.
    #[serde(default)]
    pub self_collision: bool,
    /// Avatar size preset.
    #[serde(default)]
    pub body_size: BodySize,
    /// Avatar pose preset.
    #[serde(default)]
    pub body_pose: BodyPose,
    /// Pressure applied along cloth normals, in pascals.
    #[serde(default)]
    pub pressure_pa: f64,
    /// Wind speed used (constant component), in metres per second.
    #[serde(default)]
    pub wind_speed_m_s: f64,
    /// Pressure integration mode used.
    #[serde(default)]
    pub pressure_mode: PressureMode,
    /// Constraint solver used.
    #[serde(default)]
    pub solver: SolverKind,
    /// Per-layer fabric and pressure settings used.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub layer_settings: Vec<LayerSetting>,
    /// Built-in body motion played during the run.
    #[serde(default)]
    pub body_motion: BodyMotion,
    /// First step of the body motion cycle (1 when body motion is active, 0 otherwise).
    #[serde(default)]
    pub body_motion_start_step: usize,
    /// Last step of the body motion cycle (0 when body motion is inactive).
    #[serde(default)]
    pub body_motion_end_step: usize,
    /// Number of full motion cycles over the run.
    #[serde(default)]
    pub body_motion_cycles: u32,
    /// Largest horizontal displacement of the cloth centroid from its initial position during
    /// the motion run, in metres.
    #[serde(default)]
    pub body_motion_peak_displacement_m: f64,
}

/// One captured snapshot of a simulation, used for timeline playback in the editor.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SimulationFrame {
    /// Step number at which this frame was captured (0 is the initial layout).
    pub step: usize,
    /// Simulated time in seconds at this frame.
    pub simulated_time_s: f64,
    /// Particle positions in metres.
    pub positions_m: Vec<Vec3>,
    /// Imported avatar vertex positions at this frame, in metres. Present only when the
    /// simulation used an imported avatar and frame capture was enabled.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub body_positions_m: Option<Vec<Vec3>>,
}

/// One seam line's particle chain stored for 3D inspection overlays.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ResultSeamLine {
    /// Piece identifier.
    pub piece: String,
    /// Seam line identifier on that piece.
    pub seam: String,
    /// Global particle indices along the seam.
    pub particles: Vec<usize>,
}

/// A pattern notch mapped to one cloth particle in a simulation result.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ResultNotchMark {
    /// Notch identifier.
    pub notch: String,
    /// Piece identifier that owns the notch.
    pub piece: String,
    /// Global particle index at the notch position.
    pub particle: usize,
    /// Optional matching label.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub label: Option<String>,
    /// Notch shape.
    #[serde(default)]
    pub kind: crate::pattern::NotchKind,
}

/// Target of a resolved tack overlay.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum ResultTackTarget {
    /// Pin to one target particle.
    Point {
        /// Target particle index.
        b: usize,
    },
    /// Pin to a line between two target particles.
    Line {
        /// First line particle index.
        start: usize,
        /// Second line particle index.
        end: usize,
    },
}

/// One resolved tack stored for 3D inspection overlays.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ResultTack {
    /// Tack identifier.
    pub id: String,
    /// Moving particle index.
    pub a: usize,
    /// Target particle or line.
    pub target: ResultTackTarget,
}

/// Per-tooth zipper state stored in the result.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ResultZipperTooth {
    /// Tooth index from the start of the zipper edge.
    pub index: usize,
    /// Arc length along the edge in millimetres.
    pub s_mm: f64,
    /// True when the slider has passed this tooth.
    pub open: bool,
    /// Side of an open tooth (-1, +1) or 0 when closed.
    #[serde(default)]
    pub side: i8,
}

/// One rigid hardware body state at the final simulation pose.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ResultTrimBody {
    /// Button, slider, or pull.
    pub kind: TrimBodyKind,
    /// Final body centre in metres.
    pub position_m: Vec3,
    /// Cloth anchor position the body is tethered to, in metres.
    pub anchor_m: Vec3,
    /// Collision radius in metres.
    pub radius_m: f64,
    /// Mass in kilograms.
    pub mass_kg: f64,
    /// Friction coefficient against cloth.
    pub friction: f64,
    /// Number of cloth contacts resolved for this body.
    #[serde(default)]
    pub contacts: usize,
}

/// One resolved trim with its mesh and bindings to the cloth triangles.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ResultTrim {
    /// Trim identifier.
    pub id: String,
    /// Display name.
    pub name: String,
    /// Piece identifier that the trim is attached to.
    pub piece: String,
    /// Button, zipper, or piping.
    pub kind: TrimKind,
    /// Fabric preset that supplies the trim material.
    pub material: FabricKind,
    /// Trim vertex positions at the final pose, in metres.
    pub vertices: Vec<Vec3>,
    /// Trim body triangle vertex indices.
    pub triangles: Vec<[u32; 3]>,
    /// Thread and accent triangle vertex indices (thread bars, zipper teeth and pull).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub thread_triangles: Vec<[u32; 3]>,
    /// One binding per vertex, referencing triangles in [`SimulationResult::triangles`].
    pub bindings: Vec<TrimBinding>,
    /// Buttonhole identifier that a button trim is linked to, if any.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub buttonhole: Option<String>,
    /// True when a linked button is fastened through its buttonhole.
    #[serde(default = "default_true_value")]
    pub fastened: bool,
    /// Zipper opening fraction, 0 (closed) to 1 (fully open).
    #[serde(default)]
    pub open_fraction: f64,
    /// True when this trim has collision volumes active in the solver.
    #[serde(default)]
    pub collides: bool,
    /// Per-tooth zipper states; empty for buttons and piping.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub teeth: Vec<ResultZipperTooth>,
    /// Rigid hardware bodies solved against cloth; empty for piping.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub bodies: Vec<ResultTrimBody>,
}

fn default_true_value() -> bool {
    true
}

impl ResultTrim {
    /// Evaluate the trim vertex positions for the given cloth particle positions.
    pub fn evaluated_vertices(
        &self,
        positions: &[Vec3],
        cloth_triangles: &[[u32; 3]],
    ) -> Vec<Vec3> {
        self.bindings
            .iter()
            .enumerate()
            .map(|(index, binding)| {
                binding
                    .position(positions, cloth_triangles)
                    .unwrap_or_else(|| self.vertices.get(index).copied().unwrap_or(Vec3::zero()))
            })
            .collect()
    }

    /// Evaluate the trim vertex positions for one captured frame.
    pub fn evaluated_frame_vertices(
        &self,
        result: &SimulationResult,
        positions: &[Vec3],
    ) -> Vec<Vec3> {
        self.evaluated_vertices(positions, &result.triangles)
    }

    /// Validate indices, counts, and finite values.
    pub fn validate(&self, cloth_triangle_count: usize) -> Result<()> {
        if self.id.trim().is_empty() {
            return Err(sim_error("result trim id must not be empty"));
        }
        let vertex_count = self.vertices.len();
        if vertex_count == 0 || self.triangles.is_empty() {
            return Err(sim_error(format!(
                "result trim '{}' has no geometry",
                self.id
            )));
        }
        if self.vertices.iter().any(|v| !v.is_finite()) {
            return Err(sim_error(format!(
                "result trim '{}' has a non-finite vertex",
                self.id
            )));
        }
        for triangle in self.triangles.iter().chain(&self.thread_triangles) {
            if triangle.iter().any(|&i| i as usize >= vertex_count) {
                return Err(sim_error(format!(
                    "result trim '{}' references a vertex outside its range",
                    self.id
                )));
            }
        }
        if self.bindings.len() != vertex_count {
            return Err(sim_error(format!(
                "result trim '{}' binding count does not match its vertices",
                self.id
            )));
        }
        for binding in &self.bindings {
            if binding.triangle as usize >= cloth_triangle_count {
                return Err(sim_error(format!(
                    "result trim '{}' binding references a cloth triangle outside the mesh",
                    self.id
                )));
            }
            if binding.weights.iter().any(|w| !w.is_finite())
                || binding.offset.iter().any(|o| !o.is_finite())
            {
                return Err(sim_error(format!(
                    "result trim '{}' has a non-finite binding",
                    self.id
                )));
            }
        }
        if self.teeth.iter().any(|tooth| !tooth.s_mm.is_finite()) {
            return Err(sim_error(format!(
                "result trim '{}' has a non-finite zipper tooth",
                self.id
            )));
        }
        for body in &self.bodies {
            if !body.position_m.is_finite()
                || !body.anchor_m.is_finite()
                || !body.radius_m.is_finite()
                || !body.mass_kg.is_finite()
                || !body.friction.is_finite()
                || body.radius_m <= 0.0
                || body.mass_kg <= 0.0
            {
                return Err(sim_error(format!(
                    "result trim '{}' has an invalid rigid body",
                    self.id
                )));
            }
        }
        Ok(())
    }
}

/// One buttonhole with its geometry bound to cloth triangles.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ResultButtonhole {
    /// Buttonhole identifier.
    pub id: String,
    /// Display name.
    pub name: String,
    /// Piece identifier that owns the buttonhole.
    pub piece: String,
    /// Button trim identifier fastened through this hole, if any.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub button: Option<String>,
    /// True when the linked button is fastened.
    #[serde(default)]
    pub fastened: bool,
    /// Buttonhole vertex positions at the final pose, in metres.
    pub vertices: Vec<Vec3>,
    /// Buttonhole triangle vertex indices.
    pub triangles: Vec<[u32; 3]>,
    /// One binding per vertex, referencing triangles in [`SimulationResult::triangles`].
    pub bindings: Vec<TrimBinding>,
}

impl ResultButtonhole {
    /// Evaluate the buttonhole vertices for the given cloth particle positions.
    pub fn evaluated_vertices(
        &self,
        positions: &[Vec3],
        cloth_triangles: &[[u32; 3]],
    ) -> Vec<Vec3> {
        self.bindings
            .iter()
            .enumerate()
            .map(|(index, binding)| {
                binding
                    .position(positions, cloth_triangles)
                    .unwrap_or_else(|| self.vertices.get(index).copied().unwrap_or(Vec3::zero()))
            })
            .collect()
    }

    /// Validate indices, counts, and finite values.
    pub fn validate(&self, cloth_triangle_count: usize) -> Result<()> {
        if self.id.trim().is_empty() {
            return Err(sim_error("result buttonhole id must not be empty"));
        }
        if self.vertices.is_empty() || self.triangles.is_empty() {
            return Err(sim_error(format!(
                "result buttonhole '{}' has no geometry",
                self.id
            )));
        }
        if self.vertices.len() != self.bindings.len() {
            return Err(sim_error(format!(
                "result buttonhole '{}' binding count does not match its vertices",
                self.id
            )));
        }
        for triangle in &self.triangles {
            if triangle.iter().any(|&i| i as usize >= self.vertices.len()) {
                return Err(sim_error(format!(
                    "result buttonhole '{}' references a vertex outside its range",
                    self.id
                )));
            }
        }
        for binding in &self.bindings {
            if binding.triangle as usize >= cloth_triangle_count {
                return Err(sim_error(format!(
                    "result buttonhole '{}' binding references a cloth triangle outside the mesh",
                    self.id
                )));
            }
        }
        Ok(())
    }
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
    /// Pattern-space position of each particle in millimetres, used for UV layout.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub pattern_positions_mm: Vec<Vec2>,
    /// Captured animation frames. Empty for `simulate`; populated by `simulate_with_frames`.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub frames: Vec<SimulationFrame>,
    /// Seam particle chains for 3D seam overlays.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub seam_lines: Vec<ResultSeamLine>,
    /// Pattern notches mapped to cloth particles.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub notch_marks: Vec<ResultNotchMark>,
    /// Pinned particle indices for 3D pin overlays.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub pinned_particles: Vec<usize>,
    /// Resolved tacks for 3D tack overlays.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub tacks: Vec<ResultTack>,
    /// Resolved trims bound to cloth triangles so they follow the drape.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub trims: Vec<ResultTrim>,
    /// Resolved buttonholes with their cloth bindings.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub buttonholes: Vec<ResultButtonhole>,
    /// Imported avatar mesh at the final pose. Present only when the run used an imported
    /// avatar. Frame captures store per-frame body vertex positions in `frames`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub avatar_mesh: Option<ImportedAvatar>,
    /// Generated skeleton, skin weights, and baked walk/turn clips. Present when
    /// `config.rig_animation` is true.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rig: Option<crate::rig::RigData>,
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
        if !self.pattern_positions_mm.is_empty() && self.pattern_positions_mm.len() != vertex_count
        {
            return Err(MuslinError::Simulation(
                "result pattern_positions_mm length does not match positions_m".to_owned(),
            ));
        }
        if self.pattern_positions_mm.iter().any(|p| !p.is_finite()) {
            return Err(MuslinError::Simulation(
                "result contains a non-finite pattern position".to_owned(),
            ));
        }
        for seam in &self.seam_lines {
            if seam.particles.iter().any(|&index| index >= vertex_count) {
                return Err(MuslinError::Simulation(
                    "result seam line references a particle outside the particle range".to_owned(),
                ));
            }
        }
        for notch in &self.notch_marks {
            if notch.notch.trim().is_empty() {
                return Err(MuslinError::Simulation(
                    "result notch mark has an empty notch id".to_owned(),
                ));
            }
            if notch.particle >= vertex_count {
                return Err(MuslinError::Simulation(
                    "result notch mark references a particle outside the particle range".to_owned(),
                ));
            }
        }
        if self
            .pinned_particles
            .iter()
            .any(|&index| index >= vertex_count)
        {
            return Err(MuslinError::Simulation(
                "result pinned particle index is outside the particle range".to_owned(),
            ));
        }
        for tack in &self.tacks {
            let target_ok = match tack.target {
                ResultTackTarget::Point { b } => b < vertex_count,
                ResultTackTarget::Line { start, end } => start < vertex_count && end < vertex_count,
            };
            if tack.a >= vertex_count || !target_ok {
                return Err(MuslinError::Simulation(
                    "result tack references a particle outside the particle range".to_owned(),
                ));
            }
        }
        for trim in &self.trims {
            trim.validate(self.triangles.len())?;
        }
        for hole in &self.buttonholes {
            hole.validate(self.triangles.len())?;
        }
        if let Some(rig) = &self.rig {
            rig.validate(self.positions_m.len())?;
        }
        if let Some(avatar) = &self.avatar_mesh {
            avatar.validate()?;
        }
        for frame in &self.frames {
            if frame.positions_m.len() != vertex_count {
                return Err(MuslinError::Simulation(
                    "result frame position count does not match positions_m".to_owned(),
                ));
            }
            if let Some(body) = &frame.body_positions_m {
                let expected = self
                    .avatar_mesh
                    .as_ref()
                    .map(|avatar| avatar.vertices_m.len())
                    .unwrap_or(body.len());
                if body.len() != expected || body.iter().any(|p| !p.is_finite()) {
                    return Err(MuslinError::Simulation(
                        "result frame body positions do not match the avatar mesh".to_owned(),
                    ));
                }
            }
            if frame.positions_m.iter().any(|p| !p.is_finite())
                || !frame.simulated_time_s.is_finite()
            {
                return Err(MuslinError::Simulation(
                    "result frame contains a non-finite value".to_owned(),
                ));
            }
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

#[derive(Clone, Copy)]
struct TrimBodyRuntime {
    trim_index: usize,
    owner_piece: usize,
    kind: TrimBodyKind,
    binding: TrimBinding,
    position: Vec3,
    velocity: Vec3,
    radius: f64,
    mass: f64,
    friction: f64,
    contacts: usize,
}

/// Run a cloth simulation for a pattern with the given configuration.
pub fn simulate(pattern: &Pattern, config: &SimConfig) -> Result<SimulationResult> {
    simulate_with_frames(pattern, config, 0, |_| {})
}

/// Run a cloth simulation and call `on_frame` for timeline snapshots.
///
/// `frame_stride = 0` disables frame callbacks. When positive, frames are captured at step 0,
/// every `frame_stride` steps, and at the final step. Captured frames are also stored in
/// [`SimulationResult::frames`]. The final positions are identical to [`simulate`] with the
/// Result of mapping a 2D pattern onto the avatar body without running the solver.
///
/// This is the same initial wrap placement the simulation uses in avatar mode: the
/// desktop drape and this preview call the same `avatar_wrap_positions` code, so the
/// positions, triangles and error messages match. Body pieces wrap around the torso
/// ellipse, sleeves around the upper arms and legs around the legs; pleats and darts
/// become radial flutes and layers step outward.
#[derive(Clone, Debug, PartialEq)]
pub struct AvatarWrapMap {
    /// Wrapped particle positions in metres (Y up, standing on the ground).
    pub positions_m: Vec<Vec3>,
    /// Pattern-space position of each particle in millimetres.
    pub pattern_positions_mm: Vec<Vec2>,
    /// Triangle vertex indices, grouped by piece.
    pub triangles: Vec<[u32; 3]>,
    /// Piece id and particle index range for each mapped piece.
    pub pieces: Vec<(String, [usize; 2])>,
    /// Radial distance between cloth layers in metres.
    pub layer_spacing_m: f64,
}

/// Map a pattern onto the avatar body with the same numbers and errors as the
/// desktop drape (`simulate` in avatar mode).
pub fn avatar_wrap_map(pattern: &Pattern, config: &SimConfig) -> Result<AvatarWrapMap> {
    let topology = build_topology(pattern, &config.mesh_config())?;
    if topology.pattern_positions_mm.is_empty() {
        return Err(sim_error("avatar layout needs at least one body piece"));
    }
    let layer_spacing =
        (config.self_collision_margin_mm + config.thickness_mm + config.layer_gap_mm) / 1000.0;
    let min_layer = topology
        .layer_of_particle
        .iter()
        .copied()
        .min()
        .unwrap_or(0);
    let positions = avatar_wrap_positions(&topology, config, layer_spacing, min_layer)?;
    Ok(AvatarWrapMap {
        positions_m: positions,
        pattern_positions_mm: topology.pattern_positions_mm.clone(),
        triangles: topology
            .triangles
            .iter()
            .map(|t| [t[0] as u32, t[1] as u32, t[2] as u32])
            .collect(),
        pieces: topology
            .pieces
            .iter()
            .map(|p| {
                (
                    p.piece_id.clone(),
                    [p.particle_range.start, p.particle_range.end],
                )
            })
            .collect(),
        layer_spacing_m: layer_spacing,
    })
}

/// same pattern and configuration.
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
    captured: &mut Vec<SimulationFrame>,
    frame_stride: usize,
    step: usize,
    dt_s: f64,
    positions: &[Vec3],
    body_positions: Option<&[Vec3]>,
) {
    if frame_stride == 0 {
        return;
    }
    let frame = SimulationFrame {
        step,
        simulated_time_s: dt_s * step as f64,
        positions_m: positions.to_vec(),
        body_positions_m: body_positions.map(<[Vec3]>::to_vec),
    };
    captured.push(frame.clone());
    on_frame(&frame);
}

fn sim_error(message: impl Into<String>) -> MuslinError {
    MuslinError::Simulation(message.into())
}

fn build_distance_constraints(edges: &[[usize; 2]], positions: &[Vec3]) -> Vec<DistanceConstraint> {
    edges
        .iter()
        .map(|[a, b]| DistanceConstraint {
            a: *a,
            b: *b,
            rest: positions[*a].distance(positions[*b]),
        })
        .collect()
}

fn flat_positions(
    topology: &ClothTopology,
    start_height: f64,
    layer_spacing: f64,
    min_layer: i32,
) -> Vec<Vec3> {
    topology
        .pattern_positions_mm
        .iter()
        .enumerate()
        .map(|(index, p)| {
            let offset = topology.pleat_offsets_mm[index];
            let lift = topology.pleat_lifts_mm[index] / 1000.0;
            let layer_offset =
                (topology.layer_of_particle[index] - min_layer) as f64 * layer_spacing;
            Vec3::new(
                (p.x + offset.x) / 1000.0,
                start_height + lift + layer_offset,
                -(p.y + offset.y) / 1000.0,
            )
        })
        .collect()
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
    let frame_stride = if frame_stride == 0 && config.rig_animation {
        (config.steps / 24).max(1)
    } else {
        frame_stride
    };
    let start_height = config.drop_height_m.max(config.ground_y_m);
    let layer_spacing =
        (config.self_collision_margin_mm + config.thickness_mm + config.layer_gap_mm) / 1000.0;
    let min_layer = topology
        .layer_of_particle
        .iter()
        .copied()
        .min()
        .unwrap_or(0);
    let avatar_mode = config.avatar || config.imported_avatar.is_some();
    let mut positions = if avatar_mode {
        avatar_wrap_positions(topology, config, layer_spacing, min_layer)?
    } else {
        flat_positions(topology, start_height, layer_spacing, min_layer)
    };
    let initial_mean_y = positions.iter().map(|p| p.y).sum::<f64>() / n as f64;
    let initial_body = if let Some(imported) = &config.imported_avatar {
        Some(imported.posed_vertices_at(0.0)?)
    } else {
        None
    };
    let mut body_positions = initial_body.clone();
    let mut captured_frames = Vec::new();
    emit_frame(
        &mut on_frame,
        &mut captured_frames,
        frame_stride,
        0,
        config.dt_s,
        &positions,
        body_positions.as_deref(),
    );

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
    // Release step for each pinned particle: 0 means not pinned, usize::MAX means never release.
    let mut pin_release_at = vec![0usize; n];
    for (slot, &index) in topology.pinned_particles.iter().enumerate() {
        let release = topology
            .pin_release_steps
            .get(slot)
            .copied()
            .unwrap_or(usize::MAX)
            .max(1);
        pin_release_at[index] = pin_release_at[index].max(release);
    }

    for piece_id in config.piece_fabrics.keys() {
        if !topology.pieces.iter().any(|p| &p.piece_id == piece_id) {
            return Err(sim_error(format!(
                "piece_fabrics references unknown piece '{piece_id}'"
            )));
        }
    }
    let mut masses = vec![0.0; n];
    let mut particle_area = vec![0.0; n];
    let mut pressure_particle = vec![false; n];
    let mut stretch_particle = vec![config.stretch_stiffness; n];
    let mut shear_particle = vec![config.shear_stiffness; n];
    let mut bend_particle = vec![config.bend_stiffness; n];
    let mut friction_particle = vec![config.friction; n];
    let mut drag_particle = vec![config.drag_per_s; n];
    let mut thickness_particle = vec![config.thickness_mm; n];
    let mut pressure_scale_particle = vec![1.0_f64; n];
    let layer_settings: BTreeMap<i32, &LayerSetting> = config
        .layer_settings
        .iter()
        .map(|setting| (setting.layer, setting))
        .collect();
    let default_params = FabricParams {
        density_g_m2: config.areal_density_g_m2,
        thickness_mm: config.thickness_mm,
        stretch_stiffness: config.stretch_stiffness,
        bend_stiffness: config.bend_stiffness,
        shear_stiffness: config.shear_stiffness,
        friction: config.friction,
        drag_per_s: config.drag_per_s,
    };
    for piece in &topology.pieces {
        let count = piece.particle_range.len();
        if count == 0 {
            return Err(sim_error(format!(
                "piece '{}' has no particles",
                piece.piece_id
            )));
        }
        let piece_layer = topology
            .layer_of_particle
            .get(piece.particle_range.start)
            .copied()
            .unwrap_or(0);
        let layer_setting = layer_settings.get(&piece_layer).copied();
        let params = config
            .piece_fabrics
            .get(&piece.piece_id)
            .map(|kind| kind.params())
            .or_else(|| layer_setting.and_then(|setting| setting.fabric.map(|kind| kind.params())))
            .unwrap_or(default_params);
        let pressure_scale = layer_setting
            .map(|setting| setting.pressure_scale)
            .unwrap_or(1.0);
        let density_kg_m2 = params.density_g_m2 / 1000.0;
        let mass = (piece.area_m2 * density_kg_m2) / count as f64;
        let area = piece.area_m2 / count as f64;
        let pressure =
            config.pressure_pieces.is_empty() || config.pressure_pieces.contains(&piece.piece_id);
        for i in piece.particle_range.clone() {
            masses[i] = mass;
            particle_area[i] = area;
            pressure_particle[i] = pressure;
            stretch_particle[i] = params.stretch_stiffness;
            shear_particle[i] = params.shear_stiffness;
            bend_particle[i] = params.bend_stiffness;
            friction_particle[i] = params.friction;
            drag_particle[i] = params.drag_per_s;
            thickness_particle[i] = params.thickness_mm;
            pressure_scale_particle[i] = pressure_scale;
        }
    }
    let mut inv_mass: Vec<f64> = (0..n)
        .map(|i| if is_pinned[i] { 0.0 } else { 1.0 / masses[i] })
        .collect();

    let stretch = build_distance_constraints(&topology.stretch_edges, &positions);
    let shear = build_distance_constraints(&topology.shear_edges, &positions);
    let bend = build_distance_constraints(&topology.bend_edges, &positions);
    let crease = build_distance_constraints(&topology.crease_edges, &positions);
    let stitches: Vec<DistanceConstraint> = topology
        .stitch_pairs
        .iter()
        .map(|[a, b]| DistanceConstraint {
            a: *a,
            b: *b,
            rest: 0.0,
        })
        .collect();
    let stitch_stage: Vec<u32> = if topology.stitch_stage.len() == stitches.len() {
        topology.stitch_stage.clone()
    } else {
        vec![0; stitches.len()]
    };
    let stitch_start_step: Vec<usize> = if topology.stitch_start_step.len() == stitches.len() {
        topology.stitch_start_step.clone()
    } else {
        vec![0; stitches.len()]
    };
    let stitch_release_step: Vec<usize> = if topology.stitch_release_step.len() == stitches.len() {
        topology.stitch_release_step.clone()
    } else {
        vec![usize::MAX; stitches.len()]
    };
    let max_sewing_stage = stitch_stage.iter().copied().max().unwrap_or(0);
    let sewing_ramp = config
        .sewing_ramp_steps
        .unwrap_or(config.steps)
        .clamp(1, config.steps.max(1));
    // Stage k activates at step 1 + ceil(ramp * k / (max_stage + 1)). With a single stage
    // every stitch is active from step 1, which keeps v1.0.0 simulations bit-identical.
    let active_sewing_stage = |step: usize| -> u32 {
        if max_sewing_stage == 0 {
            return 0;
        }
        let denominator = max_sewing_stage as usize + 1;
        let mut active = 0u32;
        for k in 1..=max_sewing_stage {
            let activation = 1 + (sewing_ramp * k as usize).div_ceil(denominator);
            if step >= activation {
                active = k;
            }
        }
        active
    };
    // A stitch is active from its explicit start step (or from the step its stage activates)
    // until its release step. Unset explicit timing keeps the v1.0 stage behaviour.
    let stitch_active = |index: usize, step: usize, active_stage: u32| -> bool {
        let started = if stitch_start_step[index] > 0 {
            step >= stitch_start_step[index]
        } else {
            stitch_stage[index] <= active_stage
        };
        started && step < stitch_release_step[index]
    };
    let per_constraint = |constraints: &[DistanceConstraint], values: &[f64]| -> Vec<f64> {
        constraints
            .iter()
            .map(|c| 0.5 * (values[c.a] + values[c.b]))
            .collect()
    };
    let stretch_stiff = per_constraint(&stretch, &stretch_particle);
    let shear_stiff = per_constraint(&shear, &shear_particle);
    let bend_stiff = per_constraint(&bend, &bend_particle);
    let crease_stiff: Vec<f64> = per_constraint(&crease, &bend_particle)
        .into_iter()
        .map(|b| (0.30 + 0.70 * b).clamp(0.0, 1.0))
        .collect();

    let dt = config.dt_s / config.substeps as f64;
    let mut previous = positions.clone();
    let mut velocities = vec![Vec3::zero(); n];
    let mut body_contact = vec![false; n];
    let base_body = if config.avatar && config.imported_avatar.is_none() {
        // Keep the cloth mesh a few millimetres above the visible mannequin so triangle chords
        // do not cut into curved body parts.
        inflated_mannequin_custom(
            config.body_size,
            config.body_pose,
            config.avatar_measurements,
            config.pose_blend,
            0.005,
        )
    } else {
        Vec::new()
    };
    let mut body = base_body.clone();
    let mut avatar_collider: Option<AvatarCollider> = match &config.imported_avatar {
        Some(imported) => {
            Some(imported.collider_at(body_positions.as_deref().unwrap_or(&imported.vertices_m))?)
        }
        None => None,
    };
    let mut self_scratch = SelfCollisionScratch::default();
    let mut stretch_lambda = vec![0.0; stretch.len()];
    let mut shear_lambda = vec![0.0; shear.len()];
    let mut bend_lambda = vec![0.0; bend.len()];
    let mut crease_lambda = vec![0.0; crease.len()];
    let mut stitch_lambda = vec![0.0; stitches.len()];

    // Neighbour lists for self-collision exclusion (1-ring from triangles).
    let mut neighbours: Vec<Vec<usize>> = vec![Vec::new(); n];
    if config.self_collision {
        for triangle in &topology.triangles {
            for (a, b) in [
                (triangle[0], triangle[1]),
                (triangle[1], triangle[2]),
                (triangle[2], triangle[0]),
            ] {
                neighbours[a].push(b);
                neighbours[b].push(a);
            }
        }
        for list in &mut neighbours {
            list.sort_unstable();
            list.dedup();
        }
    }
    let mut constrained_pairs: PairSet = PairSet::default();
    for [a, b] in &topology.stitch_pairs {
        let pair = if a < b { (*a, *b) } else { (*b, *a) };
        constrained_pairs.insert(pair);
        // Also exclude 1-ring neighbours on both sides of a stitch so seam edges can be
        // projected together without self-collision pushing the seam open.
        if config.self_collision {
            let mut side_a = neighbours[*a].clone();
            side_a.push(*a);
            let mut side_b = neighbours[*b].clone();
            side_b.push(*b);
            for &na in &side_a {
                for &nb in &side_b {
                    let pair = if na < nb { (na, nb) } else { (nb, na) };
                    constrained_pairs.insert(pair);
                }
            }
        }
    }
    for tack in &topology.tack_pairs {
        let mut add = |b: usize| {
            let pair = if tack.a < b { (tack.a, b) } else { (b, tack.a) };
            constrained_pairs.insert(pair);
        };
        match tack.target {
            TackTargetPair::Point(b) => add(b),
            TackTargetPair::Line(b0, b1) => {
                add(b0);
                add(b1);
            }
        }
    }
    for closure in &topology.button_closures {
        let pair = if closure.button < closure.hole {
            (closure.button, closure.hole)
        } else {
            (closure.hole, closure.button)
        };
        constrained_pairs.insert(pair);
    }
    for zipper in &topology.zipper_pairs {
        let pair = if zipper.a < zipper.b {
            (zipper.a, zipper.b)
        } else {
            (zipper.b, zipper.a)
        };
        constrained_pairs.insert(pair);
    }
    // Pieces joined by a sewing relation are excluded from self-collision with each other:
    // they are meant to meet at seams, and the stitch projection owns their relative position.
    let mut joined_pieces: PairSet = PairSet::default();
    for report in &topology.sewing_reports {
        if let (Some(a), Some(b)) = (
            topology
                .pieces
                .iter()
                .position(|p| p.piece_id == report.piece_a),
            topology
                .pieces
                .iter()
                .position(|p| p.piece_id == report.piece_b),
        ) {
            joined_pieces.insert(if a < b { (a, b) } else { (b, a) });
        }
    }
    let active_closures: Vec<(usize, usize)> = topology
        .button_closures
        .iter()
        .filter(|closure| closure.fastened)
        .map(|closure| (closure.button, closure.hole))
        .collect();
    let active_zippers: Vec<(usize, usize, f64)> = topology
        .zipper_pairs
        .iter()
        .map(|pair| {
            (
                pair.a,
                pair.b,
                if pair.is_open {
                    pair.open_gap_mm / 1000.0
                } else {
                    0.0
                },
            )
        })
        .collect();
    let mut trim_collision_count = 0usize;
    let mut trim_body_collision_count = 0usize;
    let mut trim_bodies: Vec<TrimBodyRuntime> = Vec::new();
    for (trim_index, trim) in topology.trims.iter().enumerate() {
        let owner_piece = topology
            .pieces
            .iter()
            .position(|piece| piece.piece_id == trim.spec.piece)
            .unwrap_or(usize::MAX);
        for body in &trim.bodies {
            let position =
                trim_binding_position(&body.binding, &positions, topology).unwrap_or(Vec3::zero());
            trim_bodies.push(TrimBodyRuntime {
                trim_index,
                owner_piece,
                kind: body.kind,
                binding: body.binding,
                position,
                velocity: Vec3::zero(),
                radius: body.radius_m,
                mass: body.mass_kg.max(1e-6),
                friction: body.friction.clamp(0.0, 1.0),
                contacts: 0,
            });
        }
    }
    let wind_direction = config.wind_direction.normalize_or_zero();
    let pressure_active = config.pressure_pa.abs() > 0.0
        && pressure_scale_particle
            .iter()
            .any(|scale| scale.abs() > 0.0);
    let mut self_contacts: Vec<(usize, usize, Vec3)> = Vec::new();
    let initial_centroid = centroid_xz(&positions);
    let mut motion_peak_displacement = 0.0_f64;

    for step in 1..=config.steps {
        if let Some(imported) = &config.imported_avatar {
            if imported.is_animated() {
                let step_time = (step as f64 - 1.0) * config.dt_s;
                body_positions = Some(imported.posed_vertices_at(step_time)?);
                avatar_collider = Some(
                    imported
                        .collider_at(body_positions.as_deref().unwrap_or(&imported.vertices_m))?,
                );
            }
        }
        if config.body_motion != BodyMotion::None && !base_body.is_empty() {
            let progress = if config.steps > 1 {
                (step as f64 - 1.0) / (config.steps as f64 - 1.0)
            } else {
                0.0
            };
            let phase = std::f64::consts::TAU * config.body_motion_cycles as f64 * progress;
            body = animate_body_primitives(&base_body, config.body_motion, phase);
        }
        let active_sewing_stage = active_sewing_stage(step);
        for i in 0..n {
            let release = pin_release_at[i];
            if release != 0 {
                inv_mass[i] = if step >= release {
                    1.0 / masses[i]
                } else {
                    0.0
                };
            }
        }
        let active_tacks: Vec<crate::mesh::TackPair> = topology
            .tack_pairs
            .iter()
            .enumerate()
            .filter(|(slot, _)| {
                step < topology
                    .tack_release_steps
                    .get(*slot)
                    .copied()
                    .unwrap_or(usize::MAX)
            })
            .map(|(_, tack)| tack.clone())
            .collect();
        for substep in 0..config.substeps {
            let substep_time =
                (step as f64 - 1.0 + substep as f64 / config.substeps as f64) * config.dt_s;
            let gust = if config.wind_gust_hz > 0.0 {
                config.wind_gust_m_s
                    * (0.5
                        - 0.5
                            * (2.0 * std::f64::consts::PI * config.wind_gust_hz * substep_time)
                                .cos())
            } else {
                config.wind_gust_m_s
            };
            let wind_speed = config.wind_speed_m_s + gust;
            let wind_velocity = wind_direction * wind_speed;
            let normals = if pressure_active {
                vertex_normals(topology, &positions, avatar_mode)
            } else {
                Vec::new()
            };
            for i in 0..n {
                previous[i] = positions[i];
                if inv_mass[i] <= 0.0 {
                    continue;
                }
                velocities[i].y -= config.gravity_m_s2 * dt;
                if wind_speed > 0.0 && wind_direction.length_sq() > 0.5 {
                    let relative = wind_velocity - velocities[i];
                    let relative_len = relative.length();
                    if relative_len > 1e-9 {
                        let coefficient = 0.5
                            * 1.225
                            * config.wind_drag_coefficient
                            * particle_area[i]
                            * relative_len
                            / masses[i];
                        // Backward-Euler drag update: unconditionally stable for light fabric and
                        // high wind speeds, where the explicit update would overshoot and diverge.
                        let factor = coefficient * dt;
                        let v = velocities[i];
                        velocities[i] = (v + wind_velocity * factor) * (1.0 / (1.0 + factor));
                    }
                }
                if pressure_active && pressure_particle[i] {
                    let normal = normals[i];
                    if normal.length_sq() > 0.25 {
                        let coefficient =
                            config.pressure_pa * pressure_scale_particle[i] * particle_area[i]
                                / masses[i];
                        let impulse = coefficient * dt;
                        match config.pressure_mode {
                            PressureMode::Direct => {
                                velocities[i] += normal * impulse;
                            }
                            PressureMode::Implicit => {
                                // Treat the pressure impulse implicitly with a CFL cap so a large
                                // pressure on low-density cloth cannot inject unbounded velocity.
                                let normal_velocity = velocities[i].dot(normal);
                                let cap = (0.35 * config.spacing_mm / 1000.0 / dt).max(0.05);
                                let target = (normal_velocity + impulse)
                                    / (1.0 + (impulse.abs() / cap).min(50.0) * 0.05);
                                let limited = target.clamp(-cap, cap);
                                velocities[i] += normal * (limited - normal_velocity);
                            }
                        }
                    }
                }
                velocities[i] = velocities[i] * (1.0 / (1.0 + drag_particle[i] * dt));
                positions[i] += velocities[i] * dt;
            }
            body_contact.fill(false);

            if config.solver == SolverKind::Xpbd {
                stretch_lambda.fill(0.0);
                shear_lambda.fill(0.0);
                bend_lambda.fill(0.0);
                crease_lambda.fill(0.0);
                stitch_lambda.fill(0.0);
            }
            for _ in 0..config.iterations {
                match config.solver {
                    SolverKind::Pbd => {
                        for (index, c) in stretch.iter().enumerate() {
                            project_distance(
                                &mut positions,
                                &inv_mass,
                                c.a,
                                c.b,
                                c.rest,
                                stretch_stiff[index],
                            );
                        }
                        if config.shear_stiffness > 0.0 {
                            for (index, c) in shear.iter().enumerate() {
                                project_distance(
                                    &mut positions,
                                    &inv_mass,
                                    c.a,
                                    c.b,
                                    c.rest,
                                    shear_stiff[index],
                                );
                            }
                        }
                        for (index, c) in bend.iter().enumerate() {
                            project_distance(
                                &mut positions,
                                &inv_mass,
                                c.a,
                                c.b,
                                c.rest,
                                bend_stiff[index],
                            );
                        }
                        for (index, c) in crease.iter().enumerate() {
                            project_distance(
                                &mut positions,
                                &inv_mass,
                                c.a,
                                c.b,
                                c.rest,
                                crease_stiff[index],
                            );
                        }
                        for (index, c) in stitches.iter().enumerate() {
                            if stitch_active(index, step, active_sewing_stage) {
                                project_distance(&mut positions, &inv_mass, c.a, c.b, c.rest, 1.0);
                            }
                        }
                    }
                    SolverKind::Xpbd => {
                        for (index, c) in stretch.iter().enumerate() {
                            project_distance_xpbd(
                                &mut positions,
                                &inv_mass,
                                c,
                                stretch_stiff[index],
                                dt,
                                &mut stretch_lambda[index],
                            );
                        }
                        if config.shear_stiffness > 0.0 {
                            for (index, c) in shear.iter().enumerate() {
                                project_distance_xpbd(
                                    &mut positions,
                                    &inv_mass,
                                    c,
                                    shear_stiff[index],
                                    dt,
                                    &mut shear_lambda[index],
                                );
                            }
                        }
                        for (index, c) in bend.iter().enumerate() {
                            project_distance_xpbd(
                                &mut positions,
                                &inv_mass,
                                c,
                                bend_stiff[index],
                                dt,
                                &mut bend_lambda[index],
                            );
                        }
                        for (index, c) in crease.iter().enumerate() {
                            project_distance_xpbd(
                                &mut positions,
                                &inv_mass,
                                c,
                                crease_stiff[index],
                                dt,
                                &mut crease_lambda[index],
                            );
                        }
                        for (index, c) in stitches.iter().enumerate() {
                            if stitch_active(index, step, active_sewing_stage) {
                                project_distance_xpbd(
                                    &mut positions,
                                    &inv_mass,
                                    c,
                                    1.0,
                                    dt,
                                    &mut stitch_lambda[index],
                                );
                            }
                        }
                    }
                }
                project_tacks(&mut positions, &inv_mass, &active_tacks);
                for &(a, b) in &active_closures {
                    project_distance(&mut positions, &inv_mass, a, b, 0.0, 1.0);
                }
                for &(a, b, rest) in &active_zippers {
                    project_distance(&mut positions, &inv_mass, a, b, rest, 1.0);
                }
                trim_body_collision_count += solve_trim_bodies(
                    topology,
                    &mut trim_bodies,
                    &mut positions,
                    dt,
                    config.gravity_m_s2,
                );
                trim_collision_count = project_trim_collisions(topology, &mut positions);
                clamp_ground(&mut positions, config.ground_y_m);
                if avatar_mode {
                    collide_body(
                        &body,
                        avatar_collider.as_ref(),
                        &mut positions,
                        &mut body_contact,
                    );
                    clamp_ground(&mut positions, config.ground_y_m);
                }
            }

            self_contacts.clear();
            if config.self_collision {
                project_self_collision(
                    &mut positions,
                    &inv_mass,
                    topology,
                    &neighbours,
                    &constrained_pairs,
                    &joined_pieces,
                    &topology.layer_of_particle,
                    &thickness_particle,
                    config.self_collision_margin_mm / 1000.0,
                    config.layer_gap_mm / 1000.0,
                    &mut self_contacts,
                    &mut self_scratch,
                );
                clamp_ground(&mut positions, config.ground_y_m);
                if avatar_mode {
                    collide_body(
                        &body,
                        avatar_collider.as_ref(),
                        &mut positions,
                        &mut body_contact,
                    );
                    clamp_ground(&mut positions, config.ground_y_m);
                }
            }

            for i in 0..n {
                if inv_mass[i] > 0.0 {
                    let mut velocity = (positions[i] - previous[i]) * (1.0 / dt);
                    let keep = (1.0 - friction_particle[i]).clamp(0.0, 1.0);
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
            // Coulomb-style velocity damping along cloth-cloth contact tangents. Normal
            // separation in `project_self_collision` stops pass-through; this tangential damping
            // is what lets an outer layer rest on an inner layer instead of sliding down it.
            if !self_contacts.is_empty() {
                for &(i, j, normal) in &self_contacts {
                    let wi = inv_mass[i];
                    let wj = inv_mass[j];
                    let total = wi + wj;
                    if total <= 0.0 {
                        continue;
                    }
                    let cloth_friction =
                        (0.5 * (friction_particle[i] + friction_particle[j])).clamp(0.0, 1.0);
                    if cloth_friction <= 0.0 {
                        continue;
                    }
                    let relative = velocities[j] - velocities[i];
                    let vn = relative.dot(normal);
                    let tangent = relative - normal * vn;
                    let impulse = tangent * cloth_friction;
                    velocities[i] += impulse * (wi / total);
                    velocities[j] -= impulse * (wj / total);
                }
            }
        }
        if config.body_motion != BodyMotion::None {
            let centroid = centroid_xz(&positions);
            let dx = centroid.x - initial_centroid.x;
            let dz = centroid.y - initial_centroid.y;
            motion_peak_displacement = motion_peak_displacement.max((dx * dx + dz * dz).sqrt());
        }
        if frame_stride > 0 && (step % frame_stride == 0 || step == config.steps) {
            let frame_body = if let Some(imported) = &config.imported_avatar {
                if imported.is_animated() {
                    Some(imported.posed_vertices_at(config.dt_s * step as f64)?)
                } else {
                    body_positions.clone()
                }
            } else {
                None
            };
            emit_frame(
                &mut on_frame,
                &mut captured_frames,
                frame_stride,
                step,
                config.dt_s,
                &positions,
                frame_body.as_deref(),
            );
        }
    }

    let summary = summarize(
        topology,
        config,
        &positions,
        &velocities,
        &masses,
        &stretch,
        &shear,
        &crease,
        initial_mean_y,
        trim_collision_count,
        trim_bodies.len(),
        trim_body_collision_count,
        motion_peak_displacement,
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

    let seam_lines: Vec<ResultSeamLine> = topology
        .seam_particles
        .iter()
        .map(|seam| ResultSeamLine {
            piece: seam.piece.clone(),
            seam: seam.seam.clone(),
            particles: seam.particles.clone(),
        })
        .collect();
    let notch_marks: Vec<ResultNotchMark> = topology
        .notch_particles
        .iter()
        .map(|notch| ResultNotchMark {
            notch: notch.notch.clone(),
            piece: notch.piece.clone(),
            particle: notch.particle,
            label: notch.label.clone(),
            kind: notch.kind,
        })
        .collect();
    let tacks: Vec<ResultTack> = topology
        .tack_pairs
        .iter()
        .enumerate()
        .map(|(index, tack)| ResultTack {
            id: format!("tack_{index}"),
            a: tack.a,
            target: match tack.target {
                crate::mesh::TackTargetPair::Point(b) => ResultTackTarget::Point { b },
                crate::mesh::TackTargetPair::Line(start, end) => {
                    ResultTackTarget::Line { start, end }
                }
            },
        })
        .collect();
    let trims: Vec<ResultTrim> = topology
        .trims
        .iter()
        .enumerate()
        .map(|(trim_index, built)| {
            let bindings = built.bindings.clone();
            let teeth: Vec<ResultZipperTooth> = built
                .teeth
                .iter()
                .map(|tooth| ResultZipperTooth {
                    index: tooth.index,
                    s_mm: tooth.s_mm,
                    open: tooth.open,
                    side: tooth.side,
                })
                .collect();
            let provisional = ResultTrim {
                id: built.spec.id.clone(),
                name: built.spec.name.clone(),
                piece: built.spec.piece.clone(),
                kind: built.spec.kind,
                material: built.spec.material,
                vertices: Vec::new(),
                triangles: built.triangles.clone(),
                thread_triangles: built.thread_triangles.clone(),
                bindings,
                buttonhole: built.spec.buttonhole.clone(),
                fastened: built.spec.fastened,
                open_fraction: built.spec.open_fraction,
                collides: !built.colliders.is_empty(),
                teeth,
                bodies: Vec::new(),
            };
            let vertices = provisional.evaluated_vertices(&positions, &triangles);
            let bodies: Vec<ResultTrimBody> = trim_bodies
                .iter()
                .filter(|body| body.trim_index == trim_index)
                .map(|body| ResultTrimBody {
                    kind: body.kind,
                    position_m: body.position,
                    anchor_m: trim_binding_position(&body.binding, &positions, topology)
                        .unwrap_or(body.position),
                    radius_m: body.radius,
                    mass_kg: body.mass,
                    friction: body.friction,
                    contacts: body.contacts,
                })
                .collect();
            ResultTrim {
                vertices,
                bodies,
                ..provisional
            }
        })
        .collect();
    let buttonholes: Vec<ResultButtonhole> = topology
        .buttonholes
        .iter()
        .map(|built| {
            let linked = topology
                .button_closures
                .iter()
                .find(|closure| closure.buttonhole_id == built.spec.id);
            let provisional = ResultButtonhole {
                id: built.spec.id.clone(),
                name: built.spec.name.clone(),
                piece: built.spec.piece.clone(),
                button: linked.map(|closure| closure.trim_id.clone()),
                fastened: linked.is_some_and(|closure| closure.fastened),
                vertices: Vec::new(),
                triangles: built.triangles.clone(),
                bindings: built.bindings.clone(),
            };
            let vertices = provisional.evaluated_vertices(&positions, &triangles);
            ResultButtonhole {
                vertices,
                ..provisional
            }
        })
        .collect();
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
        pattern_positions_mm: topology.pattern_positions_mm.clone(),
        frames: captured_frames,
        seam_lines,
        notch_marks,
        pinned_particles: topology.pinned_particles.clone(),
        tacks,
        trims,
        buttonholes,
        avatar_mesh: config.imported_avatar.as_ref().map(|imported| {
            if imported.is_animated() {
                imported.posed_at(config.dt_s * config.steps as f64)
            } else {
                imported.clone()
            }
        }),
        rig: None,
    };
    let mut result = result;
    if config.rig_animation {
        if result.frames.len() < 2 {
            return Err(sim_error(
                "rig animation needs at least two captured solver frames",
            ));
        }
        result.rig = Some(crate::rig::generate_rig(&result));
    }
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

fn vertex_normals(topology: &ClothTopology, positions: &[Vec3], avatar: bool) -> Vec<Vec3> {
    let mut normals = vec![Vec3::zero(); positions.len()];
    for triangle in &topology.triangles {
        let [a, b, c] = *triangle;
        if a >= positions.len() || b >= positions.len() || c >= positions.len() {
            continue;
        }
        let normal = (positions[b] - positions[a]).cross(positions[c] - positions[a]);
        normals[a] += normal;
        normals[b] += normal;
        normals[c] += normal;
    }
    for normal in &mut normals {
        *normal = normal.normalize_or_zero();
    }
    if avatar {
        // On the avatar, positive pressure must push away from the torso axis.
        for (normal, position) in normals.iter_mut().zip(positions) {
            let radial = Vec3::new(position.x, 0.0, position.z);
            if normal.dot(radial) < 0.0 {
                *normal = -*normal;
            }
        }
    } else {
        // Flat layouts: positive pressure pushes toward +Y (up), negative toward -Y.
        for piece in &topology.pieces {
            let range = piece.particle_range.clone();
            let average_y: f64 = normals[range.clone()].iter().map(|n| n.y).sum();
            if average_y < 0.0 {
                for normal in &mut normals[range] {
                    *normal = -*normal;
                }
            }
        }
    }
    normals
}

fn project_distance_xpbd(
    positions: &mut [Vec3],
    inv_mass: &[f64],
    constraint: &DistanceConstraint,
    stiffness: f64,
    dt: f64,
    lambda: &mut f64,
) {
    let a = constraint.a;
    let b = constraint.b;
    if a >= positions.len() || b >= positions.len() || a == b {
        return;
    }
    let wa = inv_mass[a];
    let wb = inv_mass[b];
    let w = wa + wb;
    if w <= 1e-18 {
        return;
    }
    let delta = positions[a] - positions[b];
    let len = delta.length();
    if len <= 1e-12 {
        return;
    }
    let normal = delta * (1.0 / len);
    let c = len - constraint.rest;
    let compliance = (1.0 - stiffness.clamp(0.0, 1.0)).max(0.0) * 1e-4;
    let alpha_tilde = compliance / (dt * dt).max(1e-12);
    let delta_lambda = (-c - alpha_tilde * *lambda) / (w + alpha_tilde);
    *lambda += delta_lambda;
    let correction = normal * delta_lambda;
    positions[a] += correction * wa;
    positions[b] -= correction * wb;
}

fn trim_binding_position(
    binding: &TrimBinding,
    positions: &[Vec3],
    topology: &ClothTopology,
) -> Option<Vec3> {
    let tri = topology.triangles.get(binding.triangle as usize)?;
    let (a, b, c) = (tri[0], tri[1], tri[2]);
    let pa = *positions.get(a)?;
    let pb = *positions.get(b)?;
    let pc = *positions.get(c)?;
    let e1 = (pb - pa).normalize_or_zero();
    let normal = (pb - pa).cross(pc - pa).normalize_or_zero();
    let e2 = normal.cross(e1);
    let bary = pa * binding.weights[0] + pb * binding.weights[1] + pc * binding.weights[2];
    Some(bary + e1 * binding.offset[0] + e2 * binding.offset[1] + normal * binding.offset[2])
}

fn closest_point_on_triangle(p: Vec3, a: Vec3, b: Vec3, c: Vec3) -> Vec3 {
    let ab = b - a;
    let ac = c - a;
    let ap = p - a;
    let d1 = ab.dot(ap);
    let d2 = ac.dot(ap);
    if d1 <= 0.0 && d2 <= 0.0 {
        return a;
    }
    let bp = p - b;
    let d3 = ab.dot(bp);
    let d4 = ac.dot(bp);
    if d3 >= 0.0 && d4 <= d3 {
        return b;
    }
    let vc = d1 * d4 - d3 * d2;
    if vc <= 0.0 && d1 >= 0.0 && d3 <= 0.0 {
        let v = d1 / (d1 - d3).max(1e-15);
        return a + ab * v;
    }
    let cp = p - c;
    let d5 = ab.dot(cp);
    let d6 = ac.dot(cp);
    if d6 >= 0.0 && d5 <= d6 {
        return c;
    }
    let vb = d5 * d2 - d1 * d6;
    if vb <= 0.0 && d2 >= 0.0 && d6 <= 0.0 {
        let w = d2 / (d2 - d6).max(1e-15);
        return a + ac * w;
    }
    let va = d3 * d6 - d5 * d4;
    if va <= 0.0 && (d4 - d3) >= 0.0 && (d5 - d6) >= 0.0 {
        let w = (d4 - d3) / ((d4 - d3) + (d5 - d6)).max(1e-15);
        return b + (c - b) * w;
    }
    let denom = 1.0 / (va + vb + vc).max(1e-15);
    let v = vb * denom;
    let w = vc * denom;
    a + ab * v + ac * w
}

/// Solve rigid trim hardware bodies against the cloth. Each body integrates gravity and a
/// tether spring to its cloth anchor, collides with non-owning cloth triangles, applies
/// tangential friction, and pushes non-owning cloth particles out of its sphere.
fn solve_trim_bodies(
    topology: &ClothTopology,
    bodies: &mut [TrimBodyRuntime],
    positions: &mut [Vec3],
    dt: f64,
    gravity_m_s2: f64,
) -> usize {
    let mut hits = 0usize;
    for body in bodies.iter_mut() {
        let anchor =
            trim_binding_position(&body.binding, positions, topology).unwrap_or(body.position);
        let stiffness = 320.0;
        let damping = 22.0;
        let accel = Vec3::new(0.0, -gravity_m_s2, 0.0) + (anchor - body.position) * stiffness
            - body.velocity * damping;
        body.velocity += accel * dt;
        body.velocity = body.velocity * (1.0 / (1.0 + body.friction * 2.5 * dt));
        body.position += body.velocity * dt;
        let tether = (body.radius * 1.35 + 0.006).max(0.008);
        let offset = body.position - anchor;
        let distance = offset.length();
        if distance > tether {
            let normal = offset * (1.0 / distance);
            body.position = anchor + normal * tether;
            let outward = body.velocity.dot(normal);
            if outward > 0.0 {
                body.velocity -= normal * outward;
            }
        }
        let owner_range = if body.owner_piece < topology.pieces.len() {
            topology.pieces[body.owner_piece].triangle_range.clone()
        } else {
            0..0
        };
        for (triangle_index, triangle) in topology.triangles.iter().enumerate() {
            if owner_range.contains(&triangle_index) {
                continue;
            }
            let a = positions[triangle[0]];
            let b = positions[triangle[1]];
            let c = positions[triangle[2]];
            let closest = closest_point_on_triangle(body.position, a, b, c);
            let delta = body.position - closest;
            let distance = delta.length();
            if distance >= body.radius {
                continue;
            }
            let triangle_normal = (b - a).cross(c - a).normalize_or_zero();
            let normal = if distance > 1e-9 {
                delta * (1.0 / distance)
            } else if triangle_normal.dot(body.position - anchor) >= 0.0 {
                triangle_normal
            } else {
                -triangle_normal
            };
            body.position += normal * (body.radius - distance);
            let vn = body.velocity.dot(normal);
            if vn < 0.0 {
                body.velocity -= normal * vn;
            }
            let vn = body.velocity.dot(normal);
            let tangent = body.velocity - normal * vn;
            body.velocity -= tangent * body.friction.clamp(0.0, 1.0);
            body.contacts += 1;
            hits += 1;
        }
        if body.owner_piece < topology.pieces.len() {
            let owner = &topology.pieces[body.owner_piece];
            for (index, position) in positions.iter_mut().enumerate() {
                if owner.particle_range.contains(&index) {
                    continue;
                }
                let delta = *position - body.position;
                let distance = delta.length();
                let radius = body.radius + 0.0004;
                if distance >= radius {
                    continue;
                }
                let normal = if distance > 1e-9 {
                    delta * (1.0 / distance)
                } else {
                    Vec3::up()
                };
                *position += normal * (radius - distance);
                hits += 1;
            }
        }
    }
    hits
}

fn project_trim_collisions(topology: &ClothTopology, positions: &mut [Vec3]) -> usize {
    let margin = 0.0004_f64;
    let mut hits = 0usize;
    for trim in &topology.trims {
        for collider in &trim.colliders {
            let Some(a) = trim_binding_position(&collider.a, positions, topology) else {
                continue;
            };
            let Some(b) = trim_binding_position(&collider.b, positions, topology) else {
                continue;
            };
            let radius = collider.radius_m + margin;
            for (index, position) in positions.iter_mut().enumerate() {
                if topology.piece_of_particle[index] == collider.piece {
                    continue;
                }
                let closest = closest_point_on_segment(*position, a, b);
                let delta = *position - closest;
                let distance = delta.length();
                if distance >= radius {
                    continue;
                }
                let normal = if distance > 1e-9 {
                    delta * (1.0 / distance)
                } else {
                    Vec3::up()
                };
                *position += normal * (radius - distance);
                hits += 1;
            }
        }
    }
    hits
}

fn project_tacks(positions: &mut [Vec3], inv_mass: &[f64], tacks: &[crate::mesh::TackPair]) {
    for tack in tacks {
        let a = tack.a;
        if a >= positions.len() || inv_mass[a] <= 0.0 {
            continue;
        }
        match tack.target {
            TackTargetPair::Point(b) => {
                if b >= positions.len() {
                    continue;
                }
                project_distance(positions, inv_mass, a, b, 0.0, 1.0);
            }
            TackTargetPair::Line(b0, b1) => {
                if b0 >= positions.len() || b1 >= positions.len() {
                    continue;
                }
                let closest = closest_point_on_segment(positions[a], positions[b0], positions[b1]);
                positions[a] += closest - positions[a];
            }
        }
    }
}

fn closest_point_on_segment(point: Vec3, a: Vec3, b: Vec3) -> Vec3 {
    let ab = b - a;
    let denom = ab.length_sq();
    if denom <= 1e-15 {
        return a;
    }
    let t = ((point - a).dot(ab) / denom).clamp(0.0, 1.0);
    a + ab * t
}

fn collide_body(
    body: &[crate::avatar::BodyPrimitive],
    collider: Option<&AvatarCollider>,
    positions: &mut [Vec3],
    body_contact: &mut [bool],
) {
    if let Some(collider) = collider {
        for (i, position) in positions.iter_mut().enumerate() {
            if collider.project_out(position, 0.005) {
                body_contact[i] = true;
            }
        }
    } else {
        for (i, position) in positions.iter_mut().enumerate() {
            if project_out_of_body(body, position) {
                body_contact[i] = true;
            }
        }
    }
}

/// A small deterministic hasher for integer grid keys (FNV-1a).
#[derive(Default)]
struct GridHasher(u64);
impl std::hash::Hasher for GridHasher {
    fn finish(&self) -> u64 {
        self.0
    }
    fn write(&mut self, bytes: &[u8]) {
        let mut hash = if self.0 == 0 {
            0xcbf29ce484222325
        } else {
            self.0
        };
        for &byte in bytes {
            hash ^= byte as u64;
            hash = hash.wrapping_mul(0x100000001b3);
        }
        self.0 = hash;
    }
}
type PairSet = std::collections::HashSet<(usize, usize), std::hash::BuildHasherDefault<GridHasher>>;

/// Reusable compact spatial hash for self-collision broad phase.
///
/// Cell coordinates are packed into one `u64` key and mapped through an open-addressed table to
/// contiguous particle buckets. Particle order inside each bucket is the ascending particle
/// index, so the contact pairs are visited in the same order as the original hash-map grid and
/// the projection result stays bit-identical.
#[derive(Default)]
struct SelfCollisionScratch {
    cells: Vec<(i32, i32, i32)>,
    particle_buckets: Vec<u32>,
    table_keys: Vec<u64>,
    table_buckets: Vec<u32>,
    counts: Vec<u32>,
    offsets: Vec<u32>,
    cursor: Vec<u32>,
    particles: Vec<u32>,
}

impl SelfCollisionScratch {
    const EMPTY: u64 = u64::MAX;

    fn pack(cell: (i32, i32, i32)) -> u64 {
        let x = (cell.0 as i64 + 1_048_576) as u64 & 0x1f_ffff;
        let y = (cell.1 as i64 + 1_048_576) as u64 & 0x1f_ffff;
        let z = (cell.2 as i64 + 1_048_576) as u64 & 0x1f_ffff;
        (x << 42) | (y << 21) | z
    }

    fn hash(key: u64) -> usize {
        let mut h = key.wrapping_mul(0x9e37_79b9_7f4a_7c15);
        h ^= h >> 29;
        h = h.wrapping_mul(0xbf58_476d_1ce4_e5b9);
        (h ^ (h >> 32)) as usize
    }

    fn prepare(&mut self, n: usize) {
        let wanted = (n * 2).max(16).next_power_of_two();
        if self.table_keys.len() < wanted {
            self.table_keys.resize(wanted, Self::EMPTY);
        }
        self.table_keys.fill(Self::EMPTY);
        self.table_buckets.clear();
        self.table_buckets.resize(self.table_keys.len(), 0);
        self.counts.clear();
        self.cells.clear();
        self.cells.reserve(n);
        self.particle_buckets.clear();
        self.particle_buckets.reserve(n);
    }

    fn insert_particle(&mut self, key: u64) {
        let mask = self.table_keys.len() - 1;
        let mut slot = Self::hash(key) & mask;
        loop {
            let entry = self.table_keys[slot];
            if entry == key {
                let bucket = self.table_buckets[slot];
                self.particle_buckets.push(bucket);
                self.counts[bucket as usize] += 1;
                return;
            }
            if entry == Self::EMPTY {
                let bucket = self.counts.len() as u32;
                self.table_keys[slot] = key;
                self.table_buckets[slot] = bucket;
                self.counts.push(1);
                self.particle_buckets.push(bucket);
                return;
            }
            slot = (slot + 1) & mask;
        }
    }

    fn finish(&mut self, n: usize) {
        self.offsets.clear();
        self.offsets.reserve(self.counts.len() + 1);
        let mut total = 0u32;
        self.offsets.push(0);
        for &count in &self.counts {
            total += count;
            self.offsets.push(total);
        }
        self.cursor.clear();
        self.cursor
            .extend_from_slice(&self.offsets[..self.counts.len()]);
        self.particles.clear();
        self.particles.resize(n, 0);
        for particle in 0..n {
            let bucket = self.particle_buckets[particle] as usize;
            let slot = self.cursor[bucket] as usize;
            self.particles[slot] = particle as u32;
            self.cursor[bucket] += 1;
        }
    }

    fn lookup(&self, key: u64) -> Option<u32> {
        let mask = self.table_keys.len() - 1;
        let mut slot = Self::hash(key) & mask;
        loop {
            let entry = self.table_keys[slot];
            if entry == key {
                return Some(self.table_buckets[slot]);
            }
            if entry == Self::EMPTY {
                return None;
            }
            slot = (slot + 1) & mask;
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn project_self_collision(
    positions: &mut [Vec3],
    inv_mass: &[f64],
    topology: &ClothTopology,
    neighbours: &[Vec<usize>],
    constrained_pairs: &PairSet,
    joined_pieces: &PairSet,
    layers: &[i32],
    thickness_particle: &[f64],
    margin_m: f64,
    layer_gap_m: f64,
    contacts: &mut Vec<(usize, usize, Vec3)>,
    scratch: &mut SelfCollisionScratch,
) {
    let n = positions.len();
    if n < 2 {
        return;
    }
    let (min_layer, max_layer) = layers
        .iter()
        .fold((i32::MAX, i32::MIN), |(lo, hi), &l| (lo.min(l), hi.max(l)));
    let max_diff = ((max_layer - min_layer) as f64).min(8.0);
    let max_thickness = thickness_particle.iter().copied().fold(0.0_f64, f64::max) / 1000.0;
    let mut cell_size = margin_m + max_thickness + layer_gap_m * max_diff;
    if cell_size <= 1e-9 {
        cell_size = 1e-3;
    }
    let clamp_cell = |v: f64| -> i32 {
        if !v.is_finite() {
            return 0;
        }
        (v / cell_size).floor().clamp(-1_000_000.0, 1_000_000.0) as i32
    };
    scratch.prepare(n);
    for position in positions.iter() {
        scratch.cells.push((
            clamp_cell(position.x),
            clamp_cell(position.y),
            clamp_cell(position.z),
        ));
    }
    for index in 0..n {
        let key = SelfCollisionScratch::pack(scratch.cells[index]);
        scratch.insert_particle(key);
    }
    scratch.finish(n);
    let piece_of = &topology.piece_of_particle;
    let max_target = margin_m + max_thickness + layer_gap_m * max_diff;
    let max_target_sq = max_target * max_target;
    for i in 0..n {
        let movable_i = inv_mass[i] > 0.0;
        let (cx, cy, cz) = scratch.cells[i];
        for dx in -1..=1 {
            for dy in -1..=1 {
                for dz in -1..=1 {
                    let key = SelfCollisionScratch::pack((
                        cx.saturating_add(dx),
                        cy.saturating_add(dy),
                        cz.saturating_add(dz),
                    ));
                    let Some(bucket) = scratch.lookup(key) else {
                        continue;
                    };
                    let start = scratch.offsets[bucket as usize] as usize;
                    let end = scratch.offsets[bucket as usize + 1] as usize;
                    for &j_u32 in &scratch.particles[start..end] {
                        let j = j_u32 as usize;
                        if j <= i || j >= n {
                            continue;
                        }
                        if !movable_i && inv_mass[j] <= 0.0 {
                            continue;
                        }
                        if piece_of[i] == piece_of[j] && neighbours[i].binary_search(&j).is_ok() {
                            continue;
                        }
                        // Cheap distance reject before any hash-set lookups. The neighbour search
                        // covers a 3x3x3 cell block, which is wider than the largest contact
                        // target, so most candidate pairs stop here.
                        let delta = positions[i] - positions[j];
                        let dist_sq = delta.length_sq();
                        if dist_sq >= max_target_sq {
                            continue;
                        }
                        let layer_diff = (layers[i] - layers[j]).abs().min(8);
                        if layer_diff == 0 && piece_of[i] != piece_of[j] {
                            let (pa, pb) = if piece_of[i] < piece_of[j] {
                                (piece_of[i], piece_of[j])
                            } else {
                                (piece_of[j], piece_of[i])
                            };
                            if joined_pieces.contains(&(pa, pb)) {
                                continue;
                            }
                        }
                        let pair = if i < j { (i, j) } else { (j, i) };
                        if constrained_pairs.contains(&pair) {
                            continue;
                        }
                        let layer_diff = layer_diff as f64;
                        let average_thickness =
                            0.5 * (thickness_particle[i] + thickness_particle[j]) / 1000.0;
                        let target = margin_m + average_thickness + layer_gap_m * layer_diff;
                        if dist_sq >= target * target {
                            continue;
                        }
                        let dist = dist_sq.sqrt();
                        let direction = if dist > 1e-12 {
                            delta * (1.0 / dist)
                        } else if layers[i] > layers[j] {
                            Vec3::new(0.0, 1.0, 0.0)
                        } else if layers[i] < layers[j] {
                            Vec3::new(0.0, -1.0, 0.0)
                        } else {
                            Vec3::new(0.0, 1.0, 0.0)
                        };
                        let overlap = target - dist;
                        let total = inv_mass[i] + inv_mass[j];
                        if total <= 0.0 {
                            continue;
                        }
                        // Mass-weighted split in both directions. Keeping the split symmetric for
                        // cross-layer contacts lets stacks of three or more layers settle without
                        // the lower layer being pushed through the ground while the outer layer
                        // sinks into it.
                        let (fi, fj) = (inv_mass[i] / total, inv_mass[j] / total);
                        positions[i] += direction * (overlap * fi);
                        positions[j] -= direction * (overlap * fj);
                        contacts.push((i, j, direction));
                    }
                }
            }
        }
    }
}

/// Initial layout used when [`SimConfig::avatar`] is true.
///
/// Body pieces are wrapped around the torso ellipse from the avatar preset; sleeves wrap around
/// the upper arms of the chosen pose. Pleat offsets in pattern X become radial flutes around the
/// torso, and each layer is offset outward so outer layers start above inner layers. Pleat and
/// dart lifts become radial flutes and darts so folds start open on the body, too.
fn avatar_wrap_positions(
    topology: &ClothTopology,
    config: &SimConfig,
    layer_spacing: f64,
    min_layer: i32,
) -> Result<Vec<Vec3>> {
    let n = topology.pattern_positions_mm.len();
    let mut out = vec![Vec3::zero(); n];
    let is_sleeve = |id: &str| id.starts_with("sleeve");
    let is_leg = |id: &str| id == "leg_left" || id == "leg_right";
    let spec = AvatarSpec::resolve_with(
        config.body_size,
        config.body_pose,
        config.avatar_measurements,
        config.pose_blend,
    )
    .unwrap_or_else(|_| AvatarSpec::resolve(config.body_size, config.body_pose));
    let scale = spec.scale;
    let y_at = |base: f64| base * scale + spec.offset_y;

    let mut body_bounds: Option<(f64, f64, f64, f64)> = None;
    for piece in &topology.pieces {
        if is_sleeve(&piece.piece_id) || is_leg(&piece.piece_id) {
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

    let torso_rx = spec.torso_rx;
    let torso_rz = spec.torso_rz;
    let y_top = spec.y_top;
    let two_pi = std::f64::consts::PI * 2.0;
    for piece in &topology.pieces {
        let range = piece.particle_range.clone();
        let radial_offset =
            (topology.layer_of_particle[range.start] - min_layer) as f64 * layer_spacing;
        if is_leg(&piece.piece_id) {
            let side = if piece.piece_id == "leg_left" {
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
                    "avatar layout: leg piece '{}' is too small",
                    piece.piece_id
                )));
            }
            let hip = Vec3::new(side * 0.085 * scale, y_at(0.88), 0.0);
            let ankle = Vec3::new(side * 0.09 * scale, y_at(0.10), 0.0);
            let axis = (ankle - hip).normalize_or_zero();
            let side_vec = Vec3::new(side, 0.0, 0.0);
            let mut u = side_vec - axis * side_vec.dot(axis);
            if u.length_sq() < 1e-6 {
                let up = Vec3::up();
                u = up - axis * up.dot(axis);
            }
            let u = u.normalize_or_zero();
            let v = axis.cross(u).normalize_or_zero();
            let leg_length = (y1 - y0) / 1000.0;
            for i in range {
                let p = topology.pattern_positions_mm[i];
                let offset = topology.pleat_offsets_mm[i];
                let fx = ((p.x + offset.x - x0) / (x1 - x0)).clamp(0.0, 1.0);
                let down = ((p.y + offset.y - y0) / 1000.0).clamp(0.0, leg_length);
                let theta = std::f64::consts::PI + two_pi * fx;
                let radial = u * theta.cos() + v * theta.sin();
                let radius =
                    (0.078 * scale + 0.028 * scale * (down / leg_length.max(0.2))) + radial_offset;
                out[i] = hip + axis * (down + 0.04) + radial * radius;
            }
        } else if is_sleeve(&piece.piece_id) {
            let side = if piece.piece_id.contains("left") {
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
            let shoulder = Vec3::new(side * spec.shoulder.x, spec.shoulder.y, 0.0);
            let elbow = Vec3::new(side * spec.elbow.x, spec.elbow.y, 0.0);
            let axis = (elbow - shoulder).normalize_or_zero();
            let side_vec = Vec3::new(side, 0.0, 0.0);
            let mut u = side_vec - axis * side_vec.dot(axis);
            if u.length_sq() < 1e-6 {
                let up = Vec3::up();
                u = up - axis * up.dot(axis);
            }
            let u = u.normalize_or_zero();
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

                // Sleeve cap edge: a loop around the wrapped armhole opening. The front half runs
                // from the underarm to the shoulder top, the back half returns to the underarm.
                let cap = if fx <= 0.5 {
                    let s = fx / 0.5;
                    let angle = std::f64::consts::PI * s;
                    Vec3::new(
                        side * (0.19 - 0.012 * s) * scale,
                        shoulder.y + (-0.192 + 0.234 * s) * scale,
                        0.046 * scale * angle.sin(),
                    )
                } else {
                    let s = (fx - 0.5) / 0.5;
                    let angle = std::f64::consts::PI * s;
                    Vec3::new(
                        side * (0.182 + 0.008 * s) * scale,
                        shoulder.y + (0.042 - 0.234 * s) * scale,
                        -0.052 * scale * angle.sin(),
                    )
                };

                // Sleeve hem end: a ring around the upper arm, slightly flared.
                let theta = std::f64::consts::PI + two_pi * fx;
                let radial = u * theta.cos() - v * theta.sin();
                let along = 0.02 * scale + down;
                let radius = (0.058 + 0.014 * t) * scale + radial_offset;
                let ring = shoulder + axis * along + radial * radius;

                out[i] = cap * (1.0 - t) + ring * t;
            }
        } else {
            for i in range {
                let p = topology.pattern_positions_mm[i];
                let offset = topology.pleat_offsets_mm[i];
                let fold_lift = topology.pleat_lifts_mm[i] / 1000.0;
                let fx = ((p.x + offset.x - body_x0) / (body_x1 - body_x0)).clamp(0.0, 1.0);
                let theta = two_pi * fx - std::f64::consts::FRAC_PI_2;
                let anchor_y = if piece.piece_id.starts_with("skirt") {
                    // Skirts hang from the natural waist instead of the shoulder line.
                    y_at(1.04)
                } else {
                    y_top
                };
                let y = anchor_y - (body_y1 - (p.y + offset.y)) / 1000.0;
                let base = Vec3::new(torso_rx * theta.sin(), y, torso_rz * theta.cos());
                let outward = Vec3::new(theta.sin() / torso_rx, 0.0, theta.cos() / torso_rz)
                    .normalize_or_zero();
                out[i] = base + outward * (radial_offset + fold_lift);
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
    velocities: &[Vec3],
    masses: &[f64],
    stretch: &[DistanceConstraint],
    shear: &[DistanceConstraint],
    crease: &[DistanceConstraint],
    initial_mean_y: f64,
    trim_collision_count: usize,
    trim_body_count: usize,
    trim_body_collision_count: usize,
    body_motion_peak_displacement_m: f64,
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
        sewing_max_stage: topology.stitch_stage.iter().copied().max().unwrap_or(0),
        sewing_ramp_steps: if topology.stitch_stage.iter().copied().max().unwrap_or(0) > 0 {
            config
                .sewing_ramp_steps
                .unwrap_or(config.steps)
                .clamp(1, config.steps.max(1))
        } else {
            0
        },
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
        shear_constraint_count: shear.len(),
        fold_constraint_count: crease.len(),
        tack_constraint_count: topology.tack_pairs.len(),
        trim_count: topology.trims.len(),
        buttonhole_count: topology.buttonholes.len(),
        fastened_button_count: topology
            .button_closures
            .iter()
            .filter(|closure| closure.fastened)
            .count(),
        zipper_constraint_count: topology.zipper_pairs.len(),
        zipper_open_count: topology
            .zipper_pairs
            .iter()
            .filter(|pair| pair.is_open)
            .count(),
        trim_collision_count,
        trim_collider_count: topology.trims.iter().map(|trim| trim.colliders.len()).sum(),
        trim_body_count,
        trim_body_collision_count,
        zipper_tooth_count: topology.trims.iter().map(|trim| trim.teeth.len()).sum(),
        zipper_open_tooth_count: topology
            .trims
            .iter()
            .flat_map(|trim| trim.teeth.iter())
            .filter(|tooth| tooth.open)
            .count(),
        fabric: config.fabric,
        self_collision: config.self_collision,
        body_size: config.body_size,
        body_pose: config.body_pose,
        pressure_pa: config.pressure_pa,
        wind_speed_m_s: config.wind_speed_m_s,
        pressure_mode: config.pressure_mode,
        solver: config.solver,
        layer_settings: config.layer_settings.clone(),
        body_motion: config.body_motion,
        body_motion_start_step: if config.body_motion == BodyMotion::None {
            0
        } else {
            1
        },
        body_motion_end_step: if config.body_motion == BodyMotion::None {
            0
        } else {
            config.steps
        },
        body_motion_cycles: config.body_motion_cycles,
        body_motion_peak_displacement_m,
    }
}

fn centroid_xz(positions: &[Vec3]) -> Vec2 {
    if positions.is_empty() {
        return Vec2::zero();
    }
    let mut sum = Vec2::zero();
    for p in positions {
        sum.x += p.x;
        sum.y += p.z;
    }
    sum * (1.0 / positions.len() as f64)
}

/// Apply a procedural walk or turn pose to the inflated mannequin primitives. Limb parts are
/// classified by their anchor position, so no per-pose index table is needed.
fn animate_body_primitives(
    base: &[crate::avatar::BodyPrimitive],
    motion: BodyMotion,
    phase: f64,
) -> Vec<crate::avatar::BodyPrimitive> {
    use crate::avatar::BodyPrimitive;
    let anchor = |part: &BodyPrimitive| -> Vec3 {
        match part {
            BodyPrimitive::Ellipsoid { center, .. } => *center,
            BodyPrimitive::Capsule { a, b, .. } => (*a + *b) * 0.5,
        }
    };
    let rotate_x = |point: Vec3, pivot: Vec3, angle: f64| -> Vec3 {
        let local = point - pivot;
        let (s, c) = angle.sin_cos();
        pivot
            + Vec3::new(
                local.x,
                local.y * c - local.z * s,
                local.y * s + local.z * c,
            )
    };
    let rotate_y = |point: Vec3, angle: f64| -> Vec3 {
        let (s, c) = angle.sin_cos();
        Vec3::new(
            point.x * c + point.z * s,
            point.y,
            -point.x * s + point.z * c,
        )
    };
    match motion {
        BodyMotion::None => base.to_vec(),
        BodyMotion::Walk => {
            let swing = 0.38 * phase.sin();
            let bob = 0.004 * (1.0 - (2.0 * phase).cos());
            base.iter()
                .map(|part| {
                    let a = anchor(part);
                    let y_shift = Vec3::new(0.0, bob, 0.0);
                    if a.y < 0.90 && a.x.abs() > 0.02 {
                        // Leg: rotate about the hip joint on its side.
                        let side = if a.x >= 0.0 { 1.0 } else { -1.0 };
                        let hip = Vec3::new(side * 0.085, 0.88 + bob, 0.0);
                        let angle = side * swing;
                        match part {
                            BodyPrimitive::Ellipsoid { center, radii } => {
                                BodyPrimitive::Ellipsoid {
                                    center: rotate_x(*center, hip, angle),
                                    radii: *radii,
                                }
                            }
                            BodyPrimitive::Capsule { a, b, radius } => BodyPrimitive::Capsule {
                                a: rotate_x(*a, hip, angle),
                                b: rotate_x(*b, hip, angle),
                                radius: *radius,
                            },
                        }
                    } else if a.y > 1.02 && a.x.abs() > 0.20 {
                        // Arm: swing opposite the same-side leg from the shoulder.
                        let side = if a.x >= 0.0 { 1.0 } else { -1.0 };
                        let shoulder = Vec3::new(side * 0.205, 1.39 + bob, 0.0);
                        let angle = -side * 0.55 * swing;
                        match part {
                            BodyPrimitive::Ellipsoid { center, radii } => {
                                BodyPrimitive::Ellipsoid {
                                    center: rotate_x(*center, shoulder, angle),
                                    radii: *radii,
                                }
                            }
                            BodyPrimitive::Capsule { a, b, radius } => BodyPrimitive::Capsule {
                                a: rotate_x(*a, shoulder, angle),
                                b: rotate_x(*b, shoulder, angle),
                                radius: *radius,
                            },
                        }
                    } else {
                        match part {
                            BodyPrimitive::Ellipsoid { center, radii } => {
                                BodyPrimitive::Ellipsoid {
                                    center: *center + y_shift,
                                    radii: *radii,
                                }
                            }
                            BodyPrimitive::Capsule { a, b, radius } => BodyPrimitive::Capsule {
                                a: *a + y_shift,
                                b: *b + y_shift,
                                radius: *radius,
                            },
                        }
                    }
                })
                .collect()
        }
        BodyMotion::Turn => {
            let yaw = 0.85 * phase.sin();
            base.iter()
                .map(|part| match part {
                    BodyPrimitive::Ellipsoid { center, radii } => BodyPrimitive::Ellipsoid {
                        center: rotate_y(*center, yaw),
                        radii: *radii,
                    },
                    BodyPrimitive::Capsule { a, b, radius } => BodyPrimitive::Capsule {
                        a: rotate_y(*a, yaw),
                        b: rotate_y(*b, yaw),
                        radius: *radius,
                    },
                })
                .collect()
        }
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

    fn nearest_particle(result: &SimulationResult, piece_id: &str, pattern_point: Vec2) -> usize {
        let piece = result
            .pieces
            .iter()
            .find(|p| p.id == piece_id)
            .unwrap_or_else(|| panic!("missing piece {piece_id}"));
        let mut best = piece.particle_range[0];
        let mut best_dist = f64::INFINITY;
        for (i, point) in result
            .pattern_positions_mm
            .iter()
            .enumerate()
            .take(piece.particle_range[1])
            .skip(piece.particle_range[0])
        {
            let d = point.distance(pattern_point);
            if d < best_dist {
                best_dist = d;
                best = i;
            }
        }
        best
    }

    #[test]
    fn fabric_presets_parameterize_material_and_affect_simulation() {
        for kind in crate::fabric::FabricKind::ALL {
            let config = SimConfig::with_fabric(kind);
            config.validate().unwrap();
            assert_eq!(config.fabric, kind);
            let params = kind.params();
            assert_eq!(config.areal_density_g_m2, params.density_g_m2);
            assert_eq!(config.stretch_stiffness, params.stretch_stiffness);
            assert_eq!(config.bend_stiffness, params.bend_stiffness);
            assert_eq!(config.shear_stiffness, params.shear_stiffness);
            assert_eq!(config.friction, params.friction);
            assert_eq!(config.thickness_mm, params.thickness_mm);
        }
        assert!(
            crate::fabric::FabricKind::Silk.params().density_g_m2
                < crate::fabric::FabricKind::Denim.params().density_g_m2
        );
        assert!(
            crate::fabric::FabricKind::Denim.params().bend_stiffness
                > crate::fabric::FabricKind::Silk.params().bend_stiffness
        );
        let pattern = create_pattern(TemplateKind::Panel, None);
        let base = SimConfig {
            steps: 40,
            spacing_mm: 60.0,
            ..SimConfig::default()
        };
        let mut silk_config = base.clone();
        silk_config.apply_fabric(crate::fabric::FabricKind::Silk);
        let silk = simulate(&pattern, &silk_config).unwrap();
        let mut denim_config = base;
        denim_config.apply_fabric(crate::fabric::FabricKind::Denim);
        let denim = simulate(&pattern, &denim_config).unwrap();
        assert_eq!(silk.summary.fabric, crate::fabric::FabricKind::Silk);
        assert_eq!(denim.summary.fabric, crate::fabric::FabricKind::Denim);
        let max_difference = silk
            .positions_m
            .iter()
            .zip(&denim.positions_m)
            .map(|(a, b)| a.distance(*b))
            .fold(0.0f64, f64::max);
        assert!(max_difference > 1e-4, "fabric presets had no effect");
    }

    #[test]
    fn wind_and_gust_push_cloth_in_the_wind_direction() {
        let pattern = create_pattern(TemplateKind::Panel, None);
        let base = SimConfig {
            steps: 80,
            spacing_mm: 60.0,
            ..SimConfig::default()
        };
        let calm = simulate(&pattern, &base).unwrap();
        let windy = simulate(
            &pattern,
            &SimConfig {
                wind_speed_m_s: 8.0,
                wind_direction: Vec3::new(1.0, 0.0, 0.0),
                ..base.clone()
            },
        )
        .unwrap();
        let mean_x = |r: &SimulationResult| {
            r.positions_m.iter().map(|p| p.x).sum::<f64>() / r.positions_m.len() as f64
        };
        assert!(
            mean_x(&windy) > mean_x(&calm) + 0.05,
            "wind did not move cloth in +X: calm {} windy {}",
            mean_x(&calm),
            mean_x(&windy)
        );
        let gusty = simulate(
            &pattern,
            &SimConfig {
                wind_speed_m_s: 4.0,
                wind_direction: Vec3::new(1.0, 0.0, 0.0),
                wind_gust_m_s: 12.0,
                wind_gust_hz: 1.5,
                ..base
            },
        )
        .unwrap();
        let diff = windy
            .positions_m
            .iter()
            .zip(&gusty.positions_m)
            .map(|(a, b)| a.distance(*b))
            .fold(0.0f64, f64::max);
        assert!(diff > 1e-3, "gust had no effect ({diff} m)");
        assert_eq!(gusty.summary.wind_speed_m_s, 4.0);
    }

    #[test]
    fn pressure_inflates_and_deflates_cloth_along_normals() {
        let pattern = create_pattern(TemplateKind::Drape, None);
        let base = SimConfig {
            steps: 40,
            spacing_mm: 50.0,
            gravity_m_s2: 0.0,
            ..SimConfig::default()
        };
        let neutral = simulate(&pattern, &base).unwrap();
        let front_range = {
            let piece = neutral.pieces.iter().find(|p| p.id == "front").unwrap();
            piece.particle_range[0]..piece.particle_range[1]
        };
        let mean_y = |r: &SimulationResult, range: std::ops::Range<usize>| {
            r.positions_m[range.clone()]
                .iter()
                .map(|p| p.y)
                .sum::<f64>()
                / range.len() as f64
        };
        let inflate = simulate(
            &pattern,
            &SimConfig {
                pressure_pa: 30.0,
                pressure_pieces: vec!["front".to_owned()],
                ..base.clone()
            },
        )
        .unwrap();
        let deflate = simulate(
            &pattern,
            &SimConfig {
                pressure_pa: -30.0,
                pressure_pieces: vec!["front".to_owned()],
                ..base
            },
        )
        .unwrap();
        let neutral_y = mean_y(&neutral, front_range.clone());
        let inflate_y = mean_y(&inflate, front_range.clone());
        let deflate_y = mean_y(&deflate, front_range.clone());
        assert!(
            inflate_y > neutral_y + 0.002,
            "positive pressure did not inflate: neutral {neutral_y:.4} inflate {inflate_y:.4}"
        );
        assert!(
            deflate_y < neutral_y - 0.002,
            "negative pressure did not deflate: neutral {neutral_y:.4} deflate {deflate_y:.4}"
        );
        assert_eq!(inflate.summary.pressure_pa, 30.0);
    }

    #[test]
    fn layers_and_self_collision_keep_pieces_separated() {
        let mut pattern = create_pattern(TemplateKind::Panel, None);
        pattern.pins.clear();
        let mut upper = pattern.pieces[0].clone();
        upper.id = "upper".to_owned();
        upper.name = "Upper".to_owned();
        upper.layer = 1;
        pattern.pieces.push(upper);
        let config = SimConfig {
            steps: 60,
            spacing_mm: 50.0,
            iterations: 10,
            ..SimConfig::default()
        };
        let with = simulate(&pattern, &config).unwrap();
        let without = simulate(
            &pattern,
            &SimConfig {
                self_collision: false,
                ..config.clone()
            },
        )
        .unwrap();
        let lower_range = 0..with.pieces[0].particle_range[1];
        let upper_range = with.pieces[1].particle_range[0]..with.pieces[1].particle_range[1];
        let min_gap = |r: &SimulationResult| {
            let mut gap = f64::INFINITY;
            for i in lower_range.clone() {
                let p = r.positions_m[i];
                for j in upper_range.clone() {
                    let q = r.positions_m[j];
                    if (p.x - q.x).abs() < 1e-6 && (p.z - q.z).abs() < 1e-6 {
                        gap = gap.min(q.y - p.y);
                    }
                }
            }
            gap
        };
        let gap_with = min_gap(&with);
        let gap_without = min_gap(&without);
        assert!(
            gap_with > 0.002,
            "layers overlapped with self-collision: gap {gap_with}"
        );
        assert!(
            gap_without.abs() < 0.001,
            "layers did not overlap without self-collision: gap {gap_without}"
        );
        let mean_layer_y = |r: &SimulationResult, range: std::ops::Range<usize>| {
            r.positions_m[range].iter().map(|p| p.y).sum::<f64>()
        };
        assert!(mean_layer_y(&with, lower_range) < mean_layer_y(&with, upper_range));
        assert!(with.summary.self_collision);
    }

    #[test]
    fn pleats_darts_and_internal_lines_drive_the_solver() {
        let pattern = create_pattern(TemplateKind::Panel, None);
        let base = SimConfig {
            steps: 30,
            spacing_mm: 50.0,
            ..SimConfig::default()
        };
        let plain = simulate(&pattern, &base).unwrap();
        assert_eq!(plain.summary.fold_constraint_count, 0);
        assert!(plain.summary.shear_constraint_count > 0);

        let mut pleated = pattern.clone();
        crate::edit::add_pleat(
            &mut pleated,
            crate::pattern::Pleat {
                id: "pleat-1".to_owned(),
                name: "Test pleat".to_owned(),
                piece: "panel".to_owned(),
                start: Vec2::new(0.0, 80.0),
                end: Vec2::new(0.0, 320.0),
                width_mm: 80.0,
                depth_mm: 20.0,
                kind: crate::pattern::PleatKind::Knife,
                count: 1,
                spacing_mm: 0.0,
                fold_direction: 1,
            },
        )
        .unwrap();
        let pleat_result = simulate(&pleated, &base).unwrap();
        assert!(pleat_result.summary.fold_constraint_count > 0);
        let max_difference = plain
            .positions_m
            .iter()
            .zip(&pleat_result.positions_m)
            .map(|(a, b)| a.distance(*b))
            .fold(0.0f64, f64::max);
        assert!(
            max_difference > 1e-3,
            "pleat had no effect ({max_difference} m)"
        );

        let mut dart = pattern.clone();
        crate::edit::add_internal_line(
            &mut dart,
            "panel",
            "dart-1",
            "Dart",
            crate::pattern::InternalLineKind::Dart,
            Vec2::new(0.0, 80.0),
            Vec2::new(0.0, 320.0),
        )
        .unwrap();
        let dart_result = simulate(&dart, &base).unwrap();
        assert!(dart_result.summary.fold_constraint_count > 0);
        let max_difference = plain
            .positions_m
            .iter()
            .zip(&dart_result.positions_m)
            .map(|(a, b)| a.distance(*b))
            .fold(0.0f64, f64::max);
        assert!(
            max_difference > 1e-4,
            "dart had no effect ({max_difference} m)"
        );

        let mut line = pattern.clone();
        crate::edit::add_internal_line(
            &mut line,
            "panel",
            "guide-1",
            "Guide",
            crate::pattern::InternalLineKind::Guide,
            Vec2::new(-100.0, 60.0),
            Vec2::new(100.0, 340.0),
        )
        .unwrap();
        let line_result = simulate(&line, &base).unwrap();
        assert!(line_result.summary.fold_constraint_count > 0);
    }

    #[test]
    fn tacks_pin_layered_pieces_and_layered_outfit_simulates() {
        let pattern = create_pattern(TemplateKind::Layered, None);
        let config = SimConfig {
            avatar: true,
            steps: 30,
            iterations: 8,
            spacing_mm: 60.0,
            ..SimConfig::default()
        };
        let result = simulate(&pattern, &config).unwrap();
        let summary = &result.summary;
        assert_eq!(result.pieces.len(), 8);
        assert!(summary.particle_count > 400);
        assert_eq!(summary.tack_constraint_count, 4);
        assert!(summary.fold_constraint_count > 0);
        assert_eq!(pattern.pleats.len(), 6);
        assert_eq!(summary.body_size, crate::avatar::BodySize::Medium);
        result.validate().unwrap();
        // The skirt front waist tack must sit on the shirt front waist target line.
        let a = nearest_particle(&result, "skirt_front", Vec2::new(-240.0, 450.0));
        let target_start = nearest_particle(&result, "shirt_front", Vec2::new(-420.0, 430.0));
        let target_end = nearest_particle(&result, "shirt_front", Vec2::new(-60.0, 430.0));
        let point = result.positions_m[a];
        let s = result.positions_m[target_start];
        let e = result.positions_m[target_end];
        let ab = e - s;
        let t = ((point - s).dot(ab) / ab.length_sq().max(1e-12)).clamp(0.0, 1.0);
        let distance = point.distance(s + ab * t);
        // Cross-layer collision keeps layers apart by the self-collision margin plus layer gap
        // plus thickness (4 + 2 + 0.25 mm at defaults), so the tacked skirt point sits that far
        // from the shirt target line instead of exactly on it.
        assert!(
            distance < 0.008,
            "tack point is {:.1} mm from its target line",
            distance * 1000.0
        );
    }

    #[test]
    fn avatar_sizes_and_poses_change_wrap_and_work_with_the_solver() {
        let pattern = create_pattern(TemplateKind::Tshirt, None);
        let base = SimConfig {
            avatar: true,
            steps: 40,
            iterations: 8,
            spacing_mm: 60.0,
            ..SimConfig::default()
        };
        let a_pose = simulate(&pattern, &base).unwrap();
        assert_eq!(a_pose.summary.body_pose, crate::avatar::BodyPose::APose);
        for pose in [
            crate::avatar::BodyPose::TPose,
            crate::avatar::BodyPose::ArmsDown,
            crate::avatar::BodyPose::Sitting,
        ] {
            let posed = simulate(
                &pattern,
                &SimConfig {
                    body_pose: pose,
                    ..base.clone()
                },
            )
            .unwrap();
            assert_eq!(posed.summary.body_pose, pose);
            assert!(posed.summary.bounds_min_m.y.is_finite());
            assert!(posed.positions_m.iter().all(|p| p.is_finite()));
        }
        let t_pose = simulate(
            &pattern,
            &SimConfig {
                body_pose: crate::avatar::BodyPose::TPose,
                ..base.clone()
            },
        )
        .unwrap();
        let width = |r: &SimulationResult| r.summary.bounds_max_m.x - r.summary.bounds_min_m.x;
        assert!(
            width(&t_pose) > width(&a_pose) * 0.9,
            "T-pose sleeves did not extend: A {:.3} T {:.3}",
            width(&a_pose),
            width(&t_pose)
        );
        for size in [
            crate::avatar::BodySize::Small,
            crate::avatar::BodySize::Large,
        ] {
            let sized = simulate(
                &pattern,
                &SimConfig {
                    body_size: size,
                    ..base.clone()
                },
            )
            .unwrap();
            assert_eq!(sized.summary.body_size, size);
            assert!(sized.positions_m.iter().all(|p| p.is_finite()));
            let body_width = sized.summary.bounds_max_m.x - sized.summary.bounds_min_m.x;
            assert!(body_width > 0.3);
        }
    }

    #[test]
    fn frames_and_pattern_positions_are_recorded_without_changing_final_pose() {
        let pattern = create_pattern(TemplateKind::Panel, None);
        let config = fast_drape_config(20);
        let plain = simulate(&pattern, &config).unwrap();
        let framed = simulate_with_frames(&pattern, &config, 5, |_| {}).unwrap();
        assert_eq!(plain.positions_m, framed.positions_m);
        assert!(plain.frames.is_empty());
        assert!(!framed.frames.is_empty());
        assert_eq!(framed.frames.first().unwrap().step, 0);
        assert_eq!(framed.frames.last().unwrap().step, 20);
        assert_eq!(framed.pattern_positions_mm.len(), framed.positions_m.len());
        assert_eq!(
            framed.frames.last().unwrap().positions_m,
            framed.positions_m
        );
    }

    #[test]
    fn new_config_fields_are_validated() {
        let base = SimConfig::default();
        assert!(SimConfig {
            thickness_mm: 0.0,
            ..base.clone()
        }
        .validate()
        .is_err());
        assert!(SimConfig {
            pressure_pa: f64::NAN,
            ..base.clone()
        }
        .validate()
        .is_err());
        assert!(SimConfig {
            wind_speed_m_s: -1.0,
            ..base.clone()
        }
        .validate()
        .is_err());
        assert!(SimConfig {
            wind_speed_m_s: 5.0,
            wind_direction: Vec3::zero(),
            ..base
        }
        .validate()
        .is_err());
    }

    #[test]
    fn implicit_pressure_stays_stable_on_light_fabric_at_high_pressure() {
        let pattern = create_pattern(TemplateKind::Panel, None);
        let mut config = fast_drape_config(40);
        config.apply_fabric(FabricKind::Organza);
        config.pressure_pa = 5_000.0;
        config.pressure_mode = PressureMode::Implicit;
        let result = simulate(&pattern, &config).unwrap();
        assert_eq!(result.summary.pressure_mode, PressureMode::Implicit);
        assert_eq!(result.summary.pressure_pa, 5_000.0);
        assert!(result.positions_m.iter().all(|p| p.is_finite()));
        let max_abs = result
            .positions_m
            .iter()
            .map(|p| p.x.abs().max(p.y.abs()).max(p.z.abs()))
            .fold(0.0_f64, f64::max);
        assert!(max_abs < 2.0, "pressure blew up the cloth: max {max_abs}");
        assert!(
            result.summary.max_speed_m_s < 10.0,
            "implicit pressure left large speed: {}",
            result.summary.max_speed_m_s
        );
        let max_z = result
            .positions_m
            .iter()
            .map(|p| p.z.abs())
            .fold(0.0_f64, f64::max);
        assert!(max_z > 0.001, "implicit pressure did not move the cloth");
    }

    #[test]
    fn per_piece_fabric_override_changes_mass_and_rejects_unknown_piece() {
        let pattern = create_pattern(TemplateKind::Panel, None);
        let base = fast_drape_config(10);
        let plain = simulate(&pattern, &base).unwrap();
        let piece_id = pattern.pieces[0].id.clone();
        let mut overridden = base.clone();
        overridden
            .piece_fabrics
            .insert(piece_id.clone(), FabricKind::Denim);
        let heavy = simulate(&pattern, &overridden).unwrap();
        assert!(
            heavy.summary.fabric_mass_kg > plain.summary.fabric_mass_kg * 1.5,
            "denim override did not change mass: {} vs {}",
            heavy.summary.fabric_mass_kg,
            plain.summary.fabric_mass_kg
        );
        assert!(heavy.positions_m.iter().all(|p| p.is_finite()));

        let mut bad = base;
        bad.piece_fabrics
            .insert("missing_piece".to_owned(), FabricKind::Silk);
        let err = simulate(&pattern, &bad).unwrap_err().to_string();
        assert!(err.contains("missing_piece"), "unexpected error: {err}");
    }

    #[test]
    fn xpbd_solver_runs_and_stays_finite() {
        let pattern = create_pattern(TemplateKind::Panel, None);
        let base = fast_drape_config(20);
        let pbd = simulate(&pattern, &base).unwrap();
        let mut xpbd_config = base;
        xpbd_config.solver = SolverKind::Xpbd;
        let xpbd = simulate(&pattern, &xpbd_config).unwrap();
        assert_eq!(pbd.summary.solver, SolverKind::Pbd);
        assert_eq!(xpbd.summary.solver, SolverKind::Xpbd);
        assert_eq!(xpbd.positions_m.len(), pbd.positions_m.len());
        assert!(xpbd.positions_m.iter().all(|p| p.is_finite()));
        assert!(xpbd.summary.stretch_error_mean_ratio.is_finite());
        let max_abs = xpbd
            .positions_m
            .iter()
            .map(|p| p.x.abs().max(p.y.abs()).max(p.z.abs()))
            .fold(0.0_f64, f64::max);
        assert!(max_abs < 2.0, "xpbd left the scene: max {max_abs}");
    }

    #[test]
    fn fast_tight_wind_scene_does_not_tunnel_or_explode() {
        let pattern = create_pattern(TemplateKind::Tshirt, None);
        let mut config = fast_drape_config(40);
        config.avatar = true;
        config.spacing_mm = 30.0;
        config.apply_fabric(FabricKind::Silk);
        config.wind_speed_m_s = 45.0;
        config.wind_gust_m_s = 15.0;
        config.self_collision = true;
        let result = simulate(&pattern, &config).unwrap();
        assert!(result.positions_m.iter().all(|p| p.is_finite()));
        let max_abs = result
            .positions_m
            .iter()
            .map(|p| p.x.abs().max(p.y.abs()).max(p.z.abs()))
            .fold(0.0_f64, f64::max);
        assert!(
            max_abs < 100.0,
            "fast wind blew cloth out of bounds: {max_abs}"
        );
        assert!(
            result.summary.max_speed_m_s < 100.0,
            "fast wind left runaway speed: {}",
            result.summary.max_speed_m_s
        );
        assert!(result.summary.stretch_error_mean_ratio < 0.5);
        // Tunnelling check: no particle ends inside the inflated avatar body.
        let body = crate::avatar::inflated_mannequin_custom(
            config.body_size,
            config.body_pose,
            config.avatar_measurements,
            config.pose_blend,
            0.0,
        );
        for p in &result.positions_m {
            assert!(
                !body.iter().any(|part| crate::avatar::is_inside(part, *p)),
                "particle tunnelled inside the avatar body at {p:?}"
            );
        }
    }

    #[test]
    fn seam_length_report_lists_pairs_and_detects_mismatch() {
        let pattern = create_pattern(TemplateKind::Tshirt, None);
        let report = crate::sewing::seam_length_report(&pattern, 2.0);
        assert_eq!(report.len(), pattern.sewing.len());
        assert!(!report.is_empty());
        for item in &report {
            assert!(item.length_a_mm > 1.0);
            assert!(item.length_b_mm > 1.0);
            assert!((item.diff_mm - (item.length_a_mm - item.length_b_mm)).abs() < 1e-9);
            let longer = item.length_a_mm.max(item.length_b_mm);
            assert!((item.diff_percent - item.diff_mm / longer * 100.0).abs() < 1e-9);
        }
        let mut modified = pattern.clone();
        let relation = modified.sewing[0].clone();
        let piece_idx = modified
            .pieces
            .iter()
            .position(|piece| piece.id == relation.b.piece)
            .unwrap();
        let seam_id = relation.b.seam.clone();
        let segment_id = modified.pieces[piece_idx]
            .seam_lines
            .iter()
            .find(|seam| seam.id == seam_id)
            .and_then(|seam| seam.segment_ids.first().cloned())
            .unwrap();
        let segment_index = modified.pieces[piece_idx]
            .outline
            .segment_index(&segment_id)
            .unwrap();
        let end = modified.pieces[piece_idx].outline.segments[segment_index]
            .geometry
            .to();
        crate::edit::set_outline_point(
            &mut modified,
            &relation.b.piece,
            Some(&segment_id),
            crate::edit::PointField::To,
            Vec2::new(end.x + 40.0, end.y + 40.0),
        )
        .unwrap();
        let changed = crate::sewing::seam_length_report(&modified, 2.0);
        assert!(changed[0].over_tolerance);
        assert!(changed[0].diff_mm.abs() > report[0].diff_mm.abs());
    }

    #[test]
    fn preview_seam_mapping_warns_before_adding_and_stores_ease_choice() {
        let pattern = create_pattern(TemplateKind::Tshirt, None);
        let a = pattern.sewing[0].a.clone();
        let b = pattern.sewing[0].b.clone();
        let preview = crate::sewing::preview_seam_mapping(&pattern, &a, &b, 15.0).unwrap();
        assert!(preview.length_a_mm > 1.0 && preview.length_b_mm > 1.0);
        assert!((preview.diff_mm - (preview.length_a_mm - preview.length_b_mm)).abs() < 1e-9);
        let mut modified = pattern.clone();
        let relation = modified.sewing[0].clone();
        let piece_idx = modified
            .pieces
            .iter()
            .position(|piece| piece.id == relation.b.piece)
            .unwrap();
        let piece_id = relation.b.piece.clone();
        let seam_id = relation.b.seam.clone();
        let segment_id = modified.pieces[piece_idx]
            .seam_lines
            .iter()
            .find(|seam| seam.id == seam_id)
            .and_then(|seam| seam.segment_ids.first().cloned())
            .unwrap();
        let segment_index = modified.pieces[piece_idx]
            .outline
            .segment_index(&segment_id)
            .unwrap();
        let end = modified.pieces[piece_idx].outline.segments[segment_index]
            .geometry
            .to();
        crate::edit::set_outline_point(
            &mut modified,
            &piece_id,
            Some(&segment_id),
            crate::edit::PointField::To,
            Vec2::new(end.x + 120.0, end.y + 120.0),
        )
        .unwrap();
        let warned = crate::sewing::preview_seam_mapping(&modified, &a, &b, 15.0).unwrap();
        assert!(warned.over_tolerance);
        assert!(warned.warning.contains("pick which side absorbs"));
        modified.sewing[0].ease = Some(crate::pattern::SeamEase::AGather);
        assert_eq!(modified.sewing[0].ease.unwrap().as_str(), "a_gather");
        let json = serde_json::to_string(&modified.sewing[0]).unwrap();
        assert!(json.contains("\"a_gather\""));
        let round: crate::pattern::SewingRelation = serde_json::from_str(&json).unwrap();
        assert_eq!(round.ease, Some(crate::pattern::SeamEase::AGather));
    }

    #[test]
    fn config_validates_measurements_blends_and_pressure_mode_parsing() {
        let base = SimConfig::default();
        let mut bad_measure = base.clone();
        bad_measure.avatar_measurements = Some(crate::avatar::AvatarMeasurements {
            height_cm: 10.0,
            chest_cm: 98.0,
            waist_cm: 82.0,
            hip_cm: 100.0,
        });
        assert!(bad_measure.validate().is_err());
        let mut bad_blend = base;
        bad_blend.pose_blend = Some(crate::avatar::PoseBlend {
            from: BodyPose::APose,
            to: BodyPose::TPose,
            t: 2.0,
        });
        assert!(bad_blend.validate().is_err());
        assert_eq!(
            "direct".parse::<PressureMode>().unwrap(),
            PressureMode::Direct
        );
        assert_eq!(
            "implicit".parse::<PressureMode>().unwrap(),
            PressureMode::Implicit
        );
        assert_eq!("pbd".parse::<SolverKind>().unwrap(), SolverKind::Pbd);
        assert_eq!("xpbd".parse::<SolverKind>().unwrap(), SolverKind::Xpbd);
    }

    #[test]
    fn result_stores_overlay_geometry_and_validates_indices() {
        let pattern =
            crate::templates::create_pattern(crate::templates::TemplateKind::Tshirt, None);
        let config = SimConfig {
            avatar: true,
            steps: 4,
            spacing_mm: 60.0,
            substeps: 1,
            iterations: 2,
            ..SimConfig::default()
        };
        let result = simulate(&pattern, &config).unwrap();
        assert!(!result.seam_lines.is_empty());
        assert!(result
            .seam_lines
            .iter()
            .all(|seam| seam.particles.len() >= 2));
        let mut bad = result.clone();
        bad.seam_lines[0].particles.push(999_999);
        assert!(bad.validate().is_err());
        let mut bad_pin = result.clone();
        bad_pin.pinned_particles.push(999_999);
        assert!(bad_pin.validate().is_err());

        let layered =
            crate::templates::create_pattern(crate::templates::TemplateKind::Layered, None);
        let layered_config = SimConfig {
            steps: 2,
            spacing_mm: 80.0,
            substeps: 1,
            iterations: 2,
            ..SimConfig::default()
        };
        let layered_result = simulate(&layered, &layered_config).unwrap();
        assert!(!layered_result.tacks.is_empty());
        let mut bad_tack = layered_result.clone();
        bad_tack.tacks[0].a = 999_999;
        assert!(bad_tack.validate().is_err());
    }

    #[test]
    fn full_dart_closes_intake_in_rest_shape_and_drives_solver() {
        use crate::edit::add_dart;
        use crate::mesh::{build_topology, MeshConfig};
        let pattern = create_pattern(TemplateKind::Panel, None);
        let mut dart = pattern.clone();
        add_dart(
            &mut dart,
            "panel",
            "dart-1",
            "Waist dart",
            Vec2::new(0.0, 150.0),
            Vec2::new(-15.0, 300.0),
            Vec2::new(15.0, 300.0),
        )
        .unwrap();
        let mesh_config = MeshConfig {
            spacing_mm: 40.0,
            ..MeshConfig::default()
        };
        let topology = build_topology(&dart, &mesh_config).unwrap();
        assert!(!topology.crease_edges.is_empty());
        let moved = topology
            .pleat_offsets_mm
            .iter()
            .zip(&topology.pleat_lifts_mm)
            .filter(|(offset, lift)| offset.length() > 1e-6 || **lift > 0.0)
            .count();
        assert!(moved > 0, "full dart must move particles inside its wedge");

        let base = SimConfig {
            steps: 12,
            spacing_mm: 50.0,
            iterations: 5,
            ..SimConfig::default()
        };
        let plain = simulate(&pattern, &base).unwrap();
        let result = simulate(&dart, &base).unwrap();
        assert!(result.summary.fold_constraint_count > 0);
        let max_difference = plain
            .positions_m
            .iter()
            .zip(&result.positions_m)
            .map(|(a, b)| a.distance(*b))
            .fold(0.0f64, f64::max);
        assert!(
            max_difference > 1e-3,
            "full dart had no effect ({max_difference} m)"
        );
        let again = simulate(&dart, &base).unwrap();
        assert_eq!(result.positions_m, again.positions_m);
    }

    #[test]
    fn explicit_sewing_start_and_release_change_stitch_timing() {
        use crate::edit::set_sewing_timing;
        let pattern = create_pattern(TemplateKind::Drape, None);
        let config = SimConfig {
            steps: 20,
            spacing_mm: 80.0,
            iterations: 4,
            ..SimConfig::default()
        };
        let plain = simulate(&pattern, &config).unwrap();

        let mut early = pattern.clone();
        set_sewing_timing(&mut early, "centre-seam", Some(1), None).unwrap();
        let early_result = simulate(&early, &config).unwrap();

        let mut late = pattern.clone();
        set_sewing_timing(&mut late, "centre-seam", Some(12), None).unwrap();
        let late_result = simulate(&late, &config).unwrap();
        let late_diff = early_result
            .positions_m
            .iter()
            .zip(&late_result.positions_m)
            .map(|(a, b)| a.distance(*b))
            .fold(0.0f64, f64::max);
        assert!(
            late_diff > 1e-3,
            "delayed sewing start had no effect ({late_diff} m)"
        );

        let mut released = pattern.clone();
        set_sewing_timing(&mut released, "centre-seam", Some(1), Some(6)).unwrap();
        let released_result = simulate(&released, &config).unwrap();
        let release_diff = early_result
            .positions_m
            .iter()
            .zip(&released_result.positions_m)
            .map(|(a, b)| a.distance(*b))
            .fold(0.0f64, f64::max);
        assert!(
            release_diff > 1e-3,
            "released sewing stitches had no effect ({release_diff} m)"
        );
        assert!(released_result.summary.stitch_gap_max_mm > early_result.summary.stitch_gap_max_mm);
        assert!(late_result.positions_m.len() == plain.positions_m.len());
    }

    #[test]
    fn staged_sewing_delays_later_stages() {
        let base = SimConfig {
            steps: 24,
            spacing_mm: 80.0,
            iterations: 4,
            ..SimConfig::default()
        };
        let pattern = create_pattern(TemplateKind::Drape, None);
        let plain = simulate(&pattern, &base).unwrap();
        assert_eq!(plain.summary.sewing_max_stage, 0);
        assert_eq!(plain.summary.sewing_ramp_steps, 0);

        let mut staged_pattern = pattern.clone();
        crate::edit::set_sewing_stage(&mut staged_pattern, "centre-seam", 1).unwrap();
        let mut staged_config = base.clone();
        staged_config.sewing_ramp_steps = Some(8);
        let staged = simulate(&staged_pattern, &staged_config).unwrap();
        assert_eq!(staged.summary.sewing_max_stage, 1);
        assert_eq!(staged.summary.sewing_ramp_steps, 8);
        assert_eq!(staged.sewing[0].stage, 1);
        let max_diff = staged
            .positions_m
            .iter()
            .zip(&plain.positions_m)
            .map(|(a, b)| a.distance(*b))
            .fold(0.0f64, f64::max);
        assert!(
            max_diff > 1e-4,
            "staged sewing had no effect ({max_diff} m)"
        );

        let again = simulate(&staged_pattern, &staged_config).unwrap();
        assert_eq!(staged.positions_m, again.positions_m);

        let mut bad = staged_config.clone();
        bad.sewing_ramp_steps = Some(0);
        assert!(simulate(&staged_pattern, &bad).is_err());
        let mut too_long = staged_config;
        too_long.sewing_ramp_steps = Some(25);
        assert!(simulate(&staged_pattern, &too_long).is_err());
    }

    #[test]
    fn pin_release_frees_cloth_and_changes_final_positions() {
        let mut pattern = create_pattern(TemplateKind::Panel, None);
        let config = SimConfig {
            steps: 12,
            spacing_mm: 80.0,
            substeps: 1,
            iterations: 3,
            ..SimConfig::default()
        };
        let held = simulate(&pattern, &config).unwrap();
        assert!(held.summary.pinned_particle_count > 0);
        pattern.pins[0].release_step = Some(2);
        let released = simulate(&pattern, &config).unwrap();
        let mean_y = |result: &SimulationResult| -> f64 {
            result.positions_m.iter().map(|p| p.y).sum::<f64>() / result.positions_m.len() as f64
        };
        let drop = mean_y(&held) - mean_y(&released);
        assert!(
            drop > 0.002,
            "released pin should let the panel fall further (drop {drop:.5} m)"
        );

        let topology = crate::mesh::build_topology(
            &pattern,
            &crate::mesh::MeshConfig {
                spacing_mm: 80.0,
                ..crate::mesh::MeshConfig::default()
            },
        )
        .unwrap();
        assert_eq!(
            topology.pin_release_steps.len(),
            topology.pinned_particles.len()
        );
        assert!(topology.pin_release_steps.iter().all(|&step| step == 2));

        let mut layered = create_pattern(TemplateKind::Layered, None);
        layered.tacks[0].release_step = Some(5);
        let topology = crate::mesh::build_topology(
            &layered,
            &crate::mesh::MeshConfig {
                spacing_mm: 100.0,
                ..crate::mesh::MeshConfig::default()
            },
        )
        .unwrap();
        assert_eq!(topology.tack_release_steps.len(), topology.tack_pairs.len());
        assert_eq!(topology.tack_release_steps[0], 5);
        assert!(topology.tack_release_steps[1..]
            .iter()
            .all(|&step| step == usize::MAX));
    }
}

#[cfg(test)]
mod v14_tests {
    use super::*;
    use crate::body::import_avatar_obj_str;
    use crate::templates::{create_pattern, TemplateKind};

    fn box_obj(half_x: f64, half_z: f64, height: f64) -> String {
        let mut out = String::from("o body\n");
        let corners = [
            (-half_x, 0.0, -half_z),
            (half_x, 0.0, -half_z),
            (half_x, 0.0, half_z),
            (-half_x, 0.0, half_z),
            (-half_x, height, -half_z),
            (half_x, height, -half_z),
            (half_x, height, half_z),
            (-half_x, height, half_z),
        ];
        for (x, y, z) in corners {
            out.push_str(&format!("v {x} {y} {z}\n"));
        }
        for face in [
            [1, 2, 3, 4],
            [5, 8, 7, 6],
            [1, 5, 6, 2],
            [2, 6, 7, 3],
            [3, 7, 8, 4],
            [4, 8, 5, 1],
        ] {
            out.push_str(&format!(
                "f {} {} {} {}\n",
                face[0], face[1], face[2], face[3]
            ));
        }
        out
    }

    #[test]
    fn imported_obj_avatar_collides_with_cloth() {
        let avatar = import_avatar_obj_str(&box_obj(0.16, 0.11, 1.70), "torso-box", 1.78).unwrap();
        let pattern = create_pattern(TemplateKind::Tshirt, None);
        let config = SimConfig {
            avatar: true,
            imported_avatar: Some(avatar),
            steps: 50,
            iterations: 8,
            spacing_mm: 45.0,
            ..SimConfig::default()
        };
        let result = simulate(&pattern, &config).unwrap();
        let avatar_mesh = result.avatar_mesh.as_ref().expect("avatar mesh stored");
        assert!(!avatar_mesh.is_animated());
        let collider = avatar_mesh.collider().unwrap();
        // Cloth particles must stay outside the imported body with clearance.
        let mut penetrating = 0;
        for p in &result.positions_m {
            let mut q = *p;
            if collider.project_out(&mut q, 0.004) {
                penetrating += 1;
            }
        }
        assert_eq!(penetrating, 0, "cloth penetrated the imported avatar");
        // The cloth is actually wrapped around the imported body, not left flat.
        assert!(result.summary.bounds_max_m.y > 1.2);
        assert!(result.summary.bounds_min_m.x < -0.18);
        assert!(result.summary.bounds_max_m.x > 0.18);
        // Frames capture the static body pose when frames are requested.
        let framed = simulate_with_frames(&pattern, &config, 25, |_| {}).unwrap();
        assert!(framed
            .frames
            .iter()
            .all(|frame| frame.body_positions_m.as_ref().map(|b| b.len()) == Some(8)));
    }

    #[test]
    fn stacked_layers_collide_and_keep_order() {
        let pattern = create_pattern(TemplateKind::Stack, None);
        assert_eq!(pattern.pieces.len(), 3);
        let layers: Vec<i32> = pattern.pieces.iter().map(|p| p.layer).collect();
        assert_eq!(layers, vec![0, 1, 2]);
        let config = SimConfig {
            steps: 90,
            spacing_mm: 55.0,
            iterations: 10,
            layer_gap_mm: 2.0,
            ..SimConfig::default()
        };
        let result = simulate(&pattern, &config).unwrap();
        let without = simulate(
            &pattern,
            &SimConfig {
                self_collision: false,
                ..config
            },
        )
        .unwrap();
        let mean_y = |r: &SimulationResult, index: usize| -> f64 {
            let piece = &r.pieces[index];
            let range = piece.particle_range[0]..piece.particle_range[1];
            r.positions_m[range].iter().map(|p| p.y).sum::<f64>()
                / (piece.particle_range[1] - piece.particle_range[0]) as f64
        };
        let base = mean_y(&result, 0);
        let middle = mean_y(&result, 1);
        let top = mean_y(&result, 2);
        assert!(
            base < middle - 0.004,
            "base {base} middle {middle} top {top}"
        );
        assert!(
            middle < top - 0.004,
            "base {base} middle {middle} top {top}"
        );
        let flat_base = mean_y(&without, 0);
        let flat_top = mean_y(&without, 2);
        assert!(
            top - base > flat_top - flat_base - 0.002,
            "layer collision did not separate the stack"
        );
    }
}
