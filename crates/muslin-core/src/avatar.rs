//! Avatar mannequin geometry, body-size presets, custom measurements, pose blending, and
//! collision helpers.
//!
//! The mannequin is a small set of analytic primitives: ellipsoids and capsules in metres,
//! Y up, standing on the ground plane. The solver projects cloth particles out of these shapes
//! and the wgpu renderer meshes the same shapes, so the collision body and the visible avatar
//! always match. Sizes and poses are demo presets, not graded tailoring blocks.

use crate::error::{MuslinError, Result};
use crate::math::Vec3;
use serde::{Deserialize, Serialize};
use std::fmt;
use std::str::FromStr;

/// One solid primitive of the mannequin.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum BodyPrimitive {
    /// Ellipsoid with a centre and three radii.
    Ellipsoid { center: Vec3, radii: Vec3 },
    /// Capsule from `a` to `b` with a radius.
    Capsule { a: Vec3, b: Vec3, radius: f64 },
}

/// Body size preset.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BodySize {
    /// Small adult mannequin.
    Small,
    /// Medium adult mannequin (default).
    #[default]
    Medium,
    /// Large adult mannequin.
    Large,
}

impl BodySize {
    /// All size presets.
    pub const ALL: [BodySize; 3] = [BodySize::Small, BodySize::Medium, BodySize::Large];

    /// Identifier used in files, CLI, and MCP.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Small => "s",
            Self::Medium => "m",
            Self::Large => "l",
        }
    }

    /// Human-readable name.
    pub fn label(self) -> &'static str {
        match self {
            Self::Small => "S",
            Self::Medium => "M",
            Self::Large => "L",
        }
    }
}

impl fmt::Display for BodySize {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

impl FromStr for BodySize {
    type Err = MuslinError;

    fn from_str(value: &str) -> Result<Self> {
        match value.trim().to_ascii_lowercase().as_str() {
            "s" | "small" => Ok(Self::Small),
            "m" | "medium" => Ok(Self::Medium),
            "l" | "large" => Ok(Self::Large),
            other => Err(MuslinError::InvalidPattern(format!(
                "unknown body size '{other}' (expected s, m, or l)"
            ))),
        }
    }
}

/// Simple body pose preset.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BodyPose {
    /// Relaxed A-pose with arms slightly away from the torso (default).
    #[default]
    APose,
    /// Arms straight out to the sides.
    TPose,
    /// Arms resting close to the torso.
    ArmsDown,
    /// Seated pose with the torso lowered and knees bent forward.
    Sitting,
}

impl BodyPose {
    /// All pose presets.
    pub const ALL: [BodyPose; 4] = [
        BodyPose::APose,
        BodyPose::TPose,
        BodyPose::ArmsDown,
        BodyPose::Sitting,
    ];

    /// Identifier used in files, CLI, and MCP.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::APose => "a_pose",
            Self::TPose => "t_pose",
            Self::ArmsDown => "arms_down",
            Self::Sitting => "sitting",
        }
    }

    /// Human-readable name.
    pub fn label(self) -> &'static str {
        match self {
            Self::APose => "A-pose",
            Self::TPose => "T-pose",
            Self::ArmsDown => "Arms down",
            Self::Sitting => "Sitting",
        }
    }
}

impl fmt::Display for BodyPose {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

impl FromStr for BodyPose {
    type Err = MuslinError;

    fn from_str(value: &str) -> Result<Self> {
        let normalised = value.trim().to_ascii_lowercase().replace(['-', ' '], "_");
        match normalised.as_str() {
            "a_pose" | "apose" | "a" => Ok(Self::APose),
            "t_pose" | "tpose" | "t" => Ok(Self::TPose),
            "arms_down" | "armsdown" | "down" => Ok(Self::ArmsDown),
            "sitting" | "sit" | "seated" => Ok(Self::Sitting),
            other => Err(MuslinError::InvalidPattern(format!(
                "unknown body pose '{other}' (expected a_pose, t_pose, arms_down, or sitting)"
            ))),
        }
    }
}

/// Built-in procedural body motion driven by the solver during a cloth run.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BodyMotion {
    /// No body motion; the avatar holds its pose.
    #[default]
    None,
    /// Walk cycle: legs and arms swing around the hips and shoulders for one or more cycles.
    Walk,
    /// Turn cycle: the whole body yaws left and right around the vertical axis.
    Turn,
}

impl BodyMotion {
    /// Identifier used in files, CLI, and MCP.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::None => "none",
            Self::Walk => "walk",
            Self::Turn => "turn",
        }
    }

    /// Human-readable label.
    pub fn label(self) -> &'static str {
        match self {
            Self::None => "Still",
            Self::Walk => "Walk cycle",
            Self::Turn => "Turn cycle",
        }
    }
}

impl fmt::Display for BodyMotion {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

impl FromStr for BodyMotion {
    type Err = MuslinError;

    fn from_str(value: &str) -> Result<Self> {
        let normalised = value.trim().to_ascii_lowercase().replace(['-', ' '], "_");
        match normalised.as_str() {
            "none" | "still" | "static" => Ok(Self::None),
            "walk" | "walking" | "walk_cycle" => Ok(Self::Walk),
            "turn" | "turning" | "turn_cycle" => Ok(Self::Turn),
            other => Err(MuslinError::InvalidPattern(format!(
                "unknown body motion '{other}' (expected none, walk or turn)"
            ))),
        }
    }
}

/// Linear blend between two pose presets. `t = 0` is `from`, `t = 1` is `to`.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PoseBlend {
    /// Pose at `t = 0`.
    pub from: BodyPose,
    /// Pose at `t = 1`.
    pub to: BodyPose,
    /// Blend weight in `[0, 1]`.
    pub t: f64,
}

impl PoseBlend {
    /// Validate the blend weight.
    pub fn validate(&self) -> Result<()> {
        if !self.t.is_finite() || !(0.0..=1.0).contains(&self.t) {
            return Err(MuslinError::Simulation(
                "pose_blend.t must be finite and in [0, 1]".to_owned(),
            ));
        }
        Ok(())
    }
}

/// Height and body measurements shown in the editor readout. Also accepted as custom avatar
/// measurements in simulation settings.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AvatarMeasurements {
    /// Standing height in centimetres.
    pub height_cm: f64,
    /// Chest circumference in centimetres.
    pub chest_cm: f64,
    /// Waist circumference in centimetres.
    pub waist_cm: f64,
    /// Hip circumference in centimetres.
    pub hip_cm: f64,
}

impl AvatarMeasurements {
    /// Preset measurements for a body size, used as defaults for partial custom overrides.
    pub fn for_size(size: BodySize) -> Self {
        match size {
            BodySize::Small => Self {
                height_cm: 167.0,
                chest_cm: 88.0,
                waist_cm: 72.0,
                hip_cm: 94.0,
            },
            BodySize::Medium => Self {
                height_cm: 178.0,
                chest_cm: 98.0,
                waist_cm: 82.0,
                hip_cm: 100.0,
            },
            BodySize::Large => Self {
                height_cm: 189.0,
                chest_cm: 108.0,
                waist_cm: 92.0,
                hip_cm: 108.0,
            },
        }
    }

    /// Validate that all four measurements are finite and in a plausible adult range.
    pub fn validate(&self) -> Result<()> {
        let checks = [
            ("height_cm", self.height_cm, 120.0, 230.0),
            ("chest_cm", self.chest_cm, 60.0, 170.0),
            ("waist_cm", self.waist_cm, 45.0, 160.0),
            ("hip_cm", self.hip_cm, 65.0, 180.0),
        ];
        for (name, value, min, max) in checks {
            if !value.is_finite() || !(min..=max).contains(&value) {
                return Err(MuslinError::Simulation(format!(
                    "custom avatar measurement {name} must be finite and in [{min}, {max}]"
                )));
            }
        }
        Ok(())
    }
}

/// Resolved dimensions of one avatar preset, custom measurements, and pose blend. Lengths are
/// metres.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct AvatarSpec {
    /// Size preset.
    pub size: BodySize,
    /// Primary pose preset.
    pub pose: BodyPose,
    /// Explicit pose blend when one is active.
    pub pose_blend: Option<PoseBlend>,
    /// Uniform height scale relative to the default medium mannequin.
    pub scale: f64,
    /// Vertical offset applied to the torso and arms (negative for sitting).
    pub offset_y: f64,
    /// How far the legs are bent into the seated pose, in `[0, 1]`.
    pub sitting_amount: f64,
    /// Torso ellipse radius along X (chest).
    pub torso_rx: f64,
    /// Torso ellipse radius along Z (chest).
    pub torso_rz: f64,
    /// Waist ellipse radius along X.
    pub waist_rx: f64,
    /// Waist ellipse radius along Z.
    pub waist_rz: f64,
    /// Hip ellipse radius along X.
    pub hip_rx: f64,
    /// Hip ellipse radius along Z.
    pub hip_rz: f64,
    /// Height of the torso top used by the garment wrap.
    pub y_top: f64,
    /// Shoulder joint centre.
    pub shoulder: Vec3,
    /// Elbow joint centre.
    pub elbow: Vec3,
    /// Wrist joint centre.
    pub wrist: Vec3,
    /// Upper-arm capsule radius.
    pub upper_arm_radius: f64,
    /// Forearm capsule radius.
    pub forearm_radius: f64,
    /// Readout shown in the editor.
    pub measurements: AvatarMeasurements,
}

fn pose_arm(pose: BodyPose, scale: f64, offset_y: f64) -> (Vec3, Vec3, f64, f64) {
    let y = |base: f64| base * scale + offset_y;
    match pose {
        BodyPose::APose => (
            Vec3::new(0.27 * scale, y(1.11), 0.0),
            Vec3::new(0.285 * scale, y(0.86), 0.0),
            0.0,
            0.0,
        ),
        BodyPose::TPose => (
            Vec3::new(0.46 * scale, y(1.39), 0.0),
            Vec3::new(0.72 * scale, y(1.39), 0.0),
            0.0,
            0.0,
        ),
        BodyPose::ArmsDown => (
            Vec3::new(0.245 * scale, y(1.10), 0.0),
            Vec3::new(0.25 * scale, y(0.85), 0.0),
            0.0,
            0.0,
        ),
        BodyPose::Sitting => (
            Vec3::new(0.27 * scale, -0.30 + 1.11 * scale, 0.0),
            Vec3::new(0.285 * scale, -0.30 + 0.86 * scale, 0.0),
            -0.30,
            1.0,
        ),
    }
}

impl AvatarSpec {
    /// Resolve a body size and pose preset.
    pub fn resolve(size: BodySize, pose: BodyPose) -> Self {
        Self::resolve_with(size, pose, None, None).unwrap_or_else(|_| Self::base(size, pose))
    }

    /// Resolve presets with optional custom measurements and a pose blend.
    pub fn resolve_with(
        size: BodySize,
        pose: BodyPose,
        custom: Option<AvatarMeasurements>,
        blend: Option<PoseBlend>,
    ) -> Result<Self> {
        if let Some(measurements) = custom {
            measurements.validate()?;
        }
        if let Some(blend) = blend {
            blend.validate()?;
        }
        Ok(Self::build(size, pose, custom, blend))
    }

    fn base(size: BodySize, pose: BodyPose) -> Self {
        Self::build(size, pose, None, None)
    }

    fn build(
        size: BodySize,
        pose: BodyPose,
        custom: Option<AvatarMeasurements>,
        blend: Option<PoseBlend>,
    ) -> Self {
        let (preset_scale, preset_chest, preset_waist, preset_hip, preset_height) = match size {
            BodySize::Small => (0.94, 88.0, 72.0, 94.0, 167.0),
            BodySize::Medium => (1.00, 98.0, 82.0, 100.0, 178.0),
            BodySize::Large => (1.06, 108.0, 92.0, 108.0, 189.0),
        };
        let measurements = custom.unwrap_or(AvatarMeasurements {
            height_cm: preset_height,
            chest_cm: preset_chest,
            waist_cm: preset_waist,
            hip_cm: preset_hip,
        });
        let height_ref = if custom.is_some() {
            178.0
        } else {
            measurements.height_cm / preset_scale
        };
        let scale = (measurements.height_cm / height_ref).clamp(0.6, 1.6);
        let chest_scale = (measurements.chest_cm / 98.0).clamp(0.5, 1.8);
        let waist_scale = (measurements.waist_cm / 82.0).clamp(0.5, 1.8);
        let hip_scale = (measurements.hip_cm / 100.0).clamp(0.5, 1.8);

        let pose_from = blend.map(|b| b.from).unwrap_or(pose);
        let pose_to = blend.map(|b| b.to).unwrap_or(pose);
        let t = blend.map(|b| b.t.clamp(0.0, 1.0)).unwrap_or(0.0);
        let base_offset = if pose_from == BodyPose::Sitting {
            -0.30
        } else {
            0.0
        };
        let target_offset = if pose_to == BodyPose::Sitting {
            -0.30
        } else {
            0.0
        };
        let offset_y = base_offset + (target_offset - base_offset) * t;
        let a = pose_arm(pose_from, scale, base_offset);
        let b = pose_arm(pose_to, scale, target_offset);
        let blend_scalar = |x: f64, y: f64| x + (y - x) * t;
        let sitting_amount = blend_scalar(a.3, b.3).clamp(0.0, 1.0);
        let y = |base: f64| base * scale + offset_y;
        let shoulder = Vec3::new(0.205 * scale, y(1.39), 0.0);
        let elbow = Vec3::new(blend_scalar(a.0.x, b.0.x), blend_scalar(a.0.y, b.0.y), 0.0);
        let wrist = Vec3::new(blend_scalar(a.1.x, b.1.x), blend_scalar(a.1.y, b.1.y), 0.0);
        Self {
            size,
            pose,
            pose_blend: blend,
            scale,
            offset_y,
            sitting_amount,
            torso_rx: 0.19 * chest_scale,
            torso_rz: 0.13 * chest_scale,
            waist_rx: 0.165 * waist_scale,
            waist_rz: 0.105 * waist_scale,
            hip_rx: 0.175 * hip_scale,
            hip_rz: 0.11 * hip_scale,
            y_top: y(1.46),
            shoulder,
            elbow,
            wrist,
            upper_arm_radius: 0.045 * scale,
            forearm_radius: 0.038 * scale,
            measurements,
        }
    }

    /// Human-readable pose label, including the blend when one is active.
    pub fn pose_label(&self) -> String {
        match self.pose_blend {
            Some(blend) => format!(
                "{} -> {} ({:.0}%)",
                blend.from.label(),
                blend.to.label(),
                blend.t * 100.0
            ),
            None => self.pose.label().to_owned(),
        }
    }
}

/// The default mannequin (medium size, A-pose), used by collision and rendering.
///
/// Heights are in metres above the ground. The figure is about 1.78 m tall, stands in a relaxed
/// A-pose with arms slightly away from the torso, and faces +Z.
pub fn mannequin() -> Vec<BodyPrimitive> {
    mannequin_for(BodySize::Medium, BodyPose::APose)
}

/// The mannequin for one body size and pose.
pub fn mannequin_for(size: BodySize, pose: BodyPose) -> Vec<BodyPrimitive> {
    mannequin_from_spec(&AvatarSpec::resolve(size, pose))
}

/// The mannequin for one body size, pose, optional custom measurements, and optional pose blend.
pub fn mannequin_custom(
    size: BodySize,
    pose: BodyPose,
    custom: Option<AvatarMeasurements>,
    blend: Option<PoseBlend>,
) -> Vec<BodyPrimitive> {
    let spec = AvatarSpec::resolve_with(size, pose, custom, blend)
        .unwrap_or_else(|_| AvatarSpec::resolve(size, pose));
    mannequin_from_spec(&spec)
}

/// Mesh and collision primitives for a resolved avatar specification.
pub fn mannequin_from_spec(spec: &AvatarSpec) -> Vec<BodyPrimitive> {
    let s = spec.scale;
    let oy = spec.offset_y;
    let sit = spec.sitting_amount.clamp(0.0, 1.0);
    let y = |base: f64| base * s + oy;
    let capsule = |a: Vec3, b: Vec3, radius: f64| BodyPrimitive::Capsule { a, b, radius };
    let ellipsoid = |center: Vec3, radii: Vec3| BodyPrimitive::Ellipsoid { center, radii };

    let mut parts = vec![
        ellipsoid(
            Vec3::new(0.0, y(1.68), 0.0),
            Vec3::new(0.085 * s, 0.105 * s, 0.095 * s),
        ),
        capsule(
            Vec3::new(0.0, y(1.53), 0.0),
            Vec3::new(0.0, y(1.61), 0.0),
            0.045 * s,
        ),
        ellipsoid(
            Vec3::new(0.0, y(1.22), 0.0),
            // The collision ellipsoid sits inside the garment wrap radius so cloth starts
            // outside the body surface with a small comfort gap.
            Vec3::new(
                spec.torso_rx * (0.155 / 0.19),
                0.30 * s,
                spec.torso_rz * (0.095 / 0.13),
            ),
        ),
        capsule(
            Vec3::new(-0.12 * s, y(1.39), 0.0),
            Vec3::new(0.12 * s, y(1.39), 0.0),
            0.045 * s,
        ),
        ellipsoid(
            Vec3::new(0.0, y(1.08), 0.0),
            Vec3::new(
                spec.waist_rx * (0.145 / 0.165),
                0.12 * s,
                spec.waist_rz * (0.085 / 0.105),
            ),
        ),
        ellipsoid(
            Vec3::new(0.0, y(0.93), 0.0),
            Vec3::new(
                spec.hip_rx * (0.165 / 0.175),
                0.15 * s,
                spec.hip_rz * (0.105 / 0.11),
            ),
        ),
    ];

    for side in [-1.0_f64, 1.0_f64] {
        let shoulder = Vec3::new(side * spec.shoulder.x, spec.shoulder.y, 0.0);
        let elbow = Vec3::new(side * spec.elbow.x, spec.elbow.y, 0.0);
        let wrist = Vec3::new(side * spec.wrist.x, spec.wrist.y, 0.0);
        parts.push(capsule(shoulder, elbow, spec.upper_arm_radius));
        parts.push(capsule(elbow, wrist, spec.forearm_radius));
        let dir = (wrist - elbow).normalize_or_zero();
        let hand = wrist + dir * (0.055 * s);
        parts.push(ellipsoid(hand, Vec3::new(0.035 * s, 0.045 * s, 0.030 * s)));

        let lerp = |a: Vec3, b: Vec3| {
            Vec3::new(
                a.x + (b.x - a.x) * sit,
                a.y + (b.y - a.y) * sit,
                a.z + (b.z - a.z) * sit,
            )
        };
        let stand_hip = Vec3::new(side * 0.085 * s, y(0.88), 0.0);
        let stand_knee = Vec3::new(side * 0.095 * s, y(0.48), 0.0);
        let stand_ankle = Vec3::new(side * 0.09 * s, y(0.10), 0.0);
        let stand_foot = Vec3::new(side * 0.09 * s, y(0.045), 0.045 * s);
        let sit_hip = Vec3::new(side * 0.085 * s, y(0.88), 0.0);
        let sit_knee = Vec3::new(side * 0.095 * s, 0.58 * s + oy, 0.40 * s);
        let sit_ankle = Vec3::new(side * 0.095 * s, 0.10, 0.40 * s);
        let sit_foot = Vec3::new(side * 0.095 * s, 0.045, 0.45 * s);
        let hip = lerp(stand_hip, sit_hip);
        let knee = lerp(stand_knee, sit_knee);
        let ankle = lerp(stand_ankle, sit_ankle);
        let foot = lerp(stand_foot, sit_foot);
        parts.push(capsule(hip, knee, 0.072 * s));
        parts.push(capsule(knee, ankle, 0.05 * s));
        parts.push(ellipsoid(foot, Vec3::new(0.048 * s, 0.045 * s, 0.11 * s)));
    }
    parts
}

/// Inflate every primitive by `margin` metres.
pub fn inflate_primitives(primitives: Vec<BodyPrimitive>, margin: f64) -> Vec<BodyPrimitive> {
    let margin = margin.max(0.0);
    primitives
        .into_iter()
        .map(|part| match part {
            BodyPrimitive::Ellipsoid { center, radii } => BodyPrimitive::Ellipsoid {
                center,
                radii: Vec3::new(radii.x + margin, radii.y + margin, radii.z + margin),
            },
            BodyPrimitive::Capsule { a, b, radius } => BodyPrimitive::Capsule {
                a,
                b,
                radius: radius + margin,
            },
        })
        .collect()
}

/// The default mannequin inflated by `margin` metres on every primitive.
///
/// The solver collides cloth against this inflated body so the render mesh of the cloth sits a
/// few millimetres above the visible avatar. Without the margin, triangle chords between
/// particles on the exact surface cut inside curved body parts and the avatar pokes through.
pub fn inflated_mannequin(margin: f64) -> Vec<BodyPrimitive> {
    inflate_primitives(mannequin(), margin)
}

/// The mannequin for one size and pose, inflated by `margin` metres.
pub fn inflated_mannequin_for(size: BodySize, pose: BodyPose, margin: f64) -> Vec<BodyPrimitive> {
    inflate_primitives(mannequin_for(size, pose), margin)
}

/// The mannequin for custom measurements and pose blend, inflated by `margin` metres.
pub fn inflated_mannequin_custom(
    size: BodySize,
    pose: BodyPose,
    custom: Option<AvatarMeasurements>,
    blend: Option<PoseBlend>,
    margin: f64,
) -> Vec<BodyPrimitive> {
    inflate_primitives(mannequin_custom(size, pose, custom, blend), margin)
}

/// True when `point` is inside or on the surface of the primitive.
pub fn is_inside(primitive: &BodyPrimitive, point: Vec3) -> bool {
    match primitive {
        BodyPrimitive::Ellipsoid { center, radii } => {
            let q = normalized_ellipsoid(point, *center, *radii);
            q.length_sq() < 1.0
        }
        BodyPrimitive::Capsule { a, b, radius } => {
            closest_point_on_segment(point, *a, *b).distance(point) < *radius
        }
    }
}

/// Project `point` outside one primitive. Returns true when the point was moved.
pub fn project_out(primitive: &BodyPrimitive, point: &mut Vec3) -> bool {
    match primitive {
        BodyPrimitive::Ellipsoid { center, radii } => {
            // Test the ellipsoid-space squared length first: outside points reject without a
            // square root, which is the common case.
            let q = normalized_ellipsoid(*point, *center, *radii);
            let len_sq = q.length_sq();
            if len_sq >= 1.0 {
                return false;
            }
            let len = len_sq.sqrt();
            // Push radially outward in ellipsoid space, then scale back. This is an
            // approximation of the closest surface point, fast and stable for collision.
            let dir = if len > 1e-9 {
                q * (1.0 / len)
            } else {
                Vec3::new(0.0, 0.0, 1.0)
            };
            let nudge = 1.0 + 1e-6;
            *point = Vec3::new(
                center.x + dir.x * radii.x * nudge,
                center.y + dir.y * radii.y * nudge,
                center.z + dir.z * radii.z * nudge,
            );
            true
        }
        BodyPrimitive::Capsule { a, b, radius } => {
            let closest = closest_point_on_segment(*point, *a, *b);
            let delta = *point - closest;
            let dist_sq = delta.length_sq();
            if dist_sq >= *radius * *radius {
                return false;
            }
            let dist = dist_sq.sqrt();
            let dir = if dist > 1e-9 {
                delta * (1.0 / dist)
            } else {
                Vec3::new(0.0, 0.0, 1.0)
            };
            *point = closest + dir * (*radius * (1.0 + 1e-6));
            true
        }
    }
}

/// Project `point` outside every primitive in order. Returns true when any projection happened.
pub fn project_out_of_body(primitives: &[BodyPrimitive], point: &mut Vec3) -> bool {
    let mut moved = false;
    for primitive in primitives {
        if project_out(primitive, point) {
            moved = true;
        }
    }
    moved
}

fn normalized_ellipsoid(point: Vec3, center: Vec3, radii: Vec3) -> Vec3 {
    Vec3::new(
        (point.x - center.x) / radii.x,
        (point.y - center.y) / radii.y,
        (point.z - center.z) / radii.z,
    )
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

/// Triangle mesh of one visible avatar body, in metres with Y up.
///
/// The desktop renderer and the browser 3D view both draw this mesh, so the visible body
/// and the collision primitives have the same measurements and placement.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct AvatarMesh {
    /// Vertex positions in metres.
    pub positions_m: Vec<Vec3>,
    /// Per-vertex unit normals.
    pub normals_m: Vec<Vec3>,
    /// Triangle vertex indices.
    pub triangles: Vec<[u32; 3]>,
}

fn avatar_norm3(v: [f32; 3]) -> [f32; 3] {
    let len = (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt();
    if len > 1e-12 {
        [v[0] / len, v[1] / len, v[2] / len]
    } else {
        [0.0, 1.0, 0.0]
    }
}

fn avatar_cross3(a: [f32; 3], b: [f32; 3]) -> [f32; 3] {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}

fn push_avatar_vertex(
    positions: &mut Vec<Vec3>,
    normals: &mut Vec<Vec3>,
    position: [f32; 3],
    normal: [f32; 3],
) {
    positions.push(Vec3::new(
        position[0] as f64,
        position[1] as f64,
        position[2] as f64,
    ));
    normals.push(Vec3::new(
        normal[0] as f64,
        normal[1] as f64,
        normal[2] as f64,
    ));
}

fn avatar_ellipsoid_mesh(
    center: [f32; 3],
    radii: [f32; 3],
    positions: &mut Vec<Vec3>,
    normals: &mut Vec<Vec3>,
    triangles: &mut Vec<[u32; 3]>,
) {
    let rings = 18usize;
    let segments = 28usize;
    let offset = positions.len() as u32;
    for ring in 0..=rings {
        let theta = std::f32::consts::PI * ring as f32 / rings as f32;
        let sin_t = theta.sin();
        let cos_t = theta.cos();
        for segment in 0..=segments {
            let phi = std::f32::consts::TAU * segment as f32 / segments as f32;
            let unit = [sin_t * phi.cos(), cos_t, sin_t * phi.sin()];
            let position = [
                center[0] + unit[0] * radii[0],
                center[1] + unit[1] * radii[1],
                center[2] + unit[2] * radii[2],
            ];
            let normal = avatar_norm3([unit[0] / radii[0], unit[1] / radii[1], unit[2] / radii[2]]);
            push_avatar_vertex(positions, normals, position, normal);
        }
    }
    let stride = segments + 1;
    for ring in 0..rings {
        for segment in 0..segments {
            let a = offset + (ring * stride + segment) as u32;
            let b = offset + ((ring + 1) * stride + segment) as u32;
            let c = offset + ((ring + 1) * stride + segment + 1) as u32;
            let d = offset + (ring * stride + segment + 1) as u32;
            triangles.extend_from_slice(&[[a, b, d], [d, b, c]]);
        }
    }
}

fn avatar_capsule_mesh(
    a: [f32; 3],
    b: [f32; 3],
    radius: f32,
    positions: &mut Vec<Vec3>,
    normals: &mut Vec<Vec3>,
    triangles: &mut Vec<[u32; 3]>,
) {
    let d = avatar_norm3([b[0] - a[0], b[1] - a[1], b[2] - a[2]]);
    let helper = if d[1].abs() < 0.9 {
        [0.0, 1.0, 0.0]
    } else {
        [1.0, 0.0, 0.0]
    };
    let u = avatar_norm3(avatar_cross3(d, helper));
    let v = avatar_norm3(avatar_cross3(d, u));
    let mid = [
        (a[0] + b[0]) * 0.5,
        (a[1] + b[1]) * 0.5,
        (a[2] + b[2]) * 0.5,
    ];
    let half = ((b[0] - a[0]).powi(2) + (b[1] - a[1]).powi(2) + (b[2] - a[2]).powi(2)).sqrt() * 0.5;
    let cap_rings = 7usize;
    let segments = 22usize;
    let mut ring_defs: Vec<(f32, f32, f32)> = Vec::new();
    for ring in 0..=cap_rings {
        let angle = -std::f32::consts::FRAC_PI_2
            + std::f32::consts::FRAC_PI_2 * ring as f32 / cap_rings as f32;
        ring_defs.push((
            -half + radius * angle.sin(),
            radius * angle.cos(),
            angle.sin(),
        ));
    }
    for ring in 0..=cap_rings {
        let angle = std::f32::consts::FRAC_PI_2 * ring as f32 / cap_rings as f32;
        ring_defs.push((
            half + radius * angle.sin(),
            radius * angle.cos(),
            angle.sin(),
        ));
    }
    let offset = positions.len() as u32;
    for (axial, radial, normal_axial) in &ring_defs {
        for segment in 0..=segments {
            let phi = std::f32::consts::TAU * segment as f32 / segments as f32;
            let (sin_p, cos_p) = phi.sin_cos();
            let dir = [
                u[0] * cos_p + v[0] * sin_p,
                u[1] * cos_p + v[1] * sin_p,
                u[2] * cos_p + v[2] * sin_p,
            ];
            let normal_scale = (radial / radius.max(1e-6)).clamp(0.0, 1.0);
            let normal = [
                dir[0] * normal_scale + d[0] * normal_axial,
                dir[1] * normal_scale + d[1] * normal_axial,
                dir[2] * normal_scale + d[2] * normal_axial,
            ];
            let position = [
                mid[0] + d[0] * axial + dir[0] * radial,
                mid[1] + d[1] * axial + dir[1] * radial,
                mid[2] + d[2] * axial + dir[2] * radial,
            ];
            push_avatar_vertex(positions, normals, position, avatar_norm3(normal));
        }
    }
    let stride = segments + 1;
    for ring in 0..ring_defs.len() - 1 {
        for segment in 0..segments {
            let a = offset + (ring * stride + segment) as u32;
            let b = offset + ((ring + 1) * stride + segment) as u32;
            let c = offset + ((ring + 1) * stride + segment + 1) as u32;
            let e = offset + (ring * stride + segment + 1) as u32;
            triangles.extend_from_slice(&[[a, b, e], [e, b, c]]);
        }
    }
}

/// Triangle mesh for the parametric mannequin with the chosen size, pose, measurements and
/// pose blend. The desktop renderer uses this same function, so both clients draw the
/// mannequin with identical vertices, normals and triangles.
pub fn mannequin_mesh_custom(
    size: BodySize,
    pose: BodyPose,
    custom: Option<AvatarMeasurements>,
    blend: Option<PoseBlend>,
) -> AvatarMesh {
    avatar_mesh_from_primitives(&mannequin_custom(size, pose, custom, blend))
}

/// Phase in radians of the built-in body motion at solver `step` (1-based). The solver and the
/// browser timeline both call this so the visible body matches the collision body for a frame.
pub fn body_motion_phase(cycles: u32, steps: usize, step: usize) -> f64 {
    let progress = if steps > 1 {
        ((step.saturating_sub(1)) as f64 / (steps as f64 - 1.0)).clamp(0.0, 1.0)
    } else {
        0.0
    };
    std::f64::consts::TAU * cycles.max(1) as f64 * progress
}

/// Triangle mesh for the mannequin with built-in body motion applied at `phase` radians. The
/// solver animates its collision primitives with the same [`animate_body_primitives`] function.
pub fn mannequin_mesh_animated(
    size: BodySize,
    pose: BodyPose,
    custom: Option<AvatarMeasurements>,
    blend: Option<PoseBlend>,
    motion: BodyMotion,
    phase: f64,
) -> AvatarMesh {
    let base = mannequin_custom(size, pose, custom, blend);
    let parts = animate_body_primitives(&base, motion, phase);
    avatar_mesh_from_primitives(&parts)
}

fn avatar_mesh_from_primitives(parts: &[BodyPrimitive]) -> AvatarMesh {
    let mut mesh = AvatarMesh {
        positions_m: Vec::new(),
        normals_m: Vec::new(),
        triangles: Vec::new(),
    };
    for part in parts {
        let part = *part;
        match part {
            BodyPrimitive::Ellipsoid { center, radii } => avatar_ellipsoid_mesh(
                [center.x as f32, center.y as f32, center.z as f32],
                [radii.x as f32, radii.y as f32, radii.z as f32],
                &mut mesh.positions_m,
                &mut mesh.normals_m,
                &mut mesh.triangles,
            ),
            BodyPrimitive::Capsule { a, b, radius } => avatar_capsule_mesh(
                [a.x as f32, a.y as f32, a.z as f32],
                [b.x as f32, b.y as f32, b.z as f32],
                radius as f32,
                &mut mesh.positions_m,
                &mut mesh.normals_m,
                &mut mesh.triangles,
            ),
        }
    }
    mesh
}

/// Build an avatar mesh from explicit positions and triangles, with area-weighted vertex normals
/// (positive radial fallback where a vertex has no incident area).
pub fn avatar_mesh_from_positions(positions_m: &[Vec3], triangles: &[[u32; 3]]) -> AvatarMesh {
    let mut normals = vec![Vec3::zero(); positions_m.len()];
    for triangle in triangles {
        let [a, b, c] = *triangle;
        let (a, b, c) = (a as usize, b as usize, c as usize);
        if a >= positions_m.len() || b >= positions_m.len() || c >= positions_m.len() {
            continue;
        }
        let normal = (positions_m[b] - positions_m[a]).cross(positions_m[c] - positions_m[a]);
        normals[a] += normal;
        normals[b] += normal;
        normals[c] += normal;
    }
    for (position, normal) in positions_m.iter().zip(normals.iter_mut()) {
        if normal.length_sq() > 1e-18 {
            *normal = normal.normalize_or_zero();
        } else {
            let radial = Vec3::new(position.x, 0.0, position.z);
            *normal = if radial.length_sq() > 1e-18 {
                radial.normalize_or_zero()
            } else {
                Vec3::up()
            };
        }
    }
    AvatarMesh {
        positions_m: positions_m.to_vec(),
        normals_m: normals,
        triangles: triangles.to_vec(),
    }
}

/// Triangle mesh for the mannequin size and pose presets (A-pose, no custom measurements).
pub fn mannequin_mesh(size: BodySize, pose: BodyPose) -> AvatarMesh {
    mannequin_mesh_custom(size, pose, None, None)
}

/// Triangle mesh for an imported avatar at `time_s` seconds, with area-weighted normals.
pub fn imported_avatar_mesh(
    imported: &crate::body::ImportedAvatar,
    time_s: f64,
) -> Result<AvatarMesh> {
    let positions = imported.posed_vertices_at(time_s)?;
    Ok(avatar_mesh_from_positions(&positions, &imported.triangles))
}

/// Apply a procedural walk or turn pose to the inflated mannequin primitives. Limb parts are
/// classified by their anchor position, so no per-pose index table is needed.
pub fn animate_body_primitives(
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mannequin_has_expected_parts_and_collides_at_chest() {
        let parts = mannequin();
        assert!(parts.len() >= 15);
        let inside_chest = Vec3::new(0.0, 1.25, 0.04);
        assert!(is_inside(&parts[2], inside_chest));
        let mut p = inside_chest;
        assert!(project_out_of_body(&parts, &mut p));
        for _ in 0..4 {
            project_out_of_body(&parts, &mut p);
        }
        assert!(!parts.iter().any(|part| is_inside(part, p)));
        assert!(p.z > 0.09, "expected chest projection toward +Z, got {p:?}");
        let outside = Vec3::new(1.0, 1.0, 1.0);
        let mut q = outside;
        assert!(!project_out_of_body(&parts, &mut q));
        assert_eq!(q, outside);
    }

    #[test]
    fn capsule_surface_pushes_out() {
        let capsule = BodyPrimitive::Capsule {
            a: Vec3::new(0.0, 0.0, 0.0),
            b: Vec3::new(0.0, 1.0, 0.0),
            radius: 0.1,
        };
        let mut p = Vec3::new(0.05, 0.5, 0.02);
        assert!(project_out(&capsule, &mut p));
        let radial = ((p.x).powi(2) + (p.z).powi(2)).sqrt();
        assert!((radial - 0.1).abs() < 1e-4);
    }

    #[test]
    fn size_and_pose_presets_resolve() {
        for size in BodySize::ALL {
            for pose in BodyPose::ALL {
                let spec = AvatarSpec::resolve(size, pose);
                let parts = mannequin_for(size, pose);
                assert!(parts.len() >= 15, "{size} {pose}");
                assert!(spec.measurements.height_cm > 150.0);
                assert!(spec.measurements.chest_cm > spec.measurements.waist_cm);
                assert_eq!(size.as_str().parse::<BodySize>().unwrap(), size);
                assert_eq!(pose.as_str().parse::<BodyPose>().unwrap(), pose);
            }
        }
        let small = AvatarSpec::resolve(BodySize::Small, BodyPose::APose);
        let medium = AvatarSpec::resolve(BodySize::Medium, BodyPose::APose);
        let large = AvatarSpec::resolve(BodySize::Large, BodyPose::APose);
        assert!(small.torso_rx < medium.torso_rx && medium.torso_rx < large.torso_rx);
        assert!(small.measurements.height_cm < large.measurements.height_cm);
        assert_eq!(medium.torso_rx, 0.19);
        assert_eq!(medium.y_top, 1.46);
        // T-pose arms extend horizontally, sitting lowers the torso.
        let tpose = AvatarSpec::resolve(BodySize::Medium, BodyPose::TPose);
        assert!(tpose.wrist.x > 0.70);
        assert!((tpose.wrist.y - tpose.shoulder.y).abs() < 1e-9);
        let sitting = AvatarSpec::resolve(BodySize::Medium, BodyPose::Sitting);
        assert!(sitting.y_top < 1.2);
        assert!(sitting.shoulder.y < 1.2);
    }

    #[test]
    fn custom_measurements_and_pose_blend_change_geometry() {
        let base = AvatarSpec::resolve(BodySize::Medium, BodyPose::APose);
        let custom = AvatarMeasurements {
            height_cm: 190.0,
            chest_cm: 112.0,
            waist_cm: 96.0,
            hip_cm: 110.0,
        };
        let tall = AvatarSpec::resolve_with(BodySize::Medium, BodyPose::APose, Some(custom), None)
            .unwrap();
        assert!(tall.y_top > base.y_top);
        assert!(tall.torso_rx > base.torso_rx);
        assert!(tall.waist_rx > base.waist_rx);
        assert!(tall.hip_rx > base.hip_rx);
        assert_eq!(tall.measurements, custom);

        let blend = PoseBlend {
            from: BodyPose::APose,
            to: BodyPose::TPose,
            t: 0.5,
        };
        let mid =
            AvatarSpec::resolve_with(BodySize::Medium, BodyPose::APose, None, Some(blend)).unwrap();
        let tpose = AvatarSpec::resolve(BodySize::Medium, BodyPose::TPose);
        assert!(mid.wrist.x > base.wrist.x && mid.wrist.x < tpose.wrist.x);
        assert!((mid.wrist.y - base.wrist.y).abs() > 0.05);
        assert!(mid.pose_label().contains("50%"));

        let sit_blend = PoseBlend {
            from: BodyPose::APose,
            to: BodyPose::Sitting,
            t: 0.5,
        };
        let half_sit =
            AvatarSpec::resolve_with(BodySize::Medium, BodyPose::APose, None, Some(sit_blend))
                .unwrap();
        let standing = AvatarSpec::resolve(BodySize::Medium, BodyPose::APose);
        let sitting = AvatarSpec::resolve(BodySize::Medium, BodyPose::Sitting);
        assert!(half_sit.offset_y < standing.offset_y && half_sit.offset_y > sitting.offset_y);
        assert!(half_sit.sitting_amount > 0.0 && half_sit.sitting_amount < 1.0);

        let bad = PoseBlend {
            from: BodyPose::APose,
            to: BodyPose::TPose,
            t: 1.5,
        };
        assert!(bad.validate().is_err());
        let bad_measure = AvatarMeasurements {
            height_cm: 10.0,
            ..custom
        };
        assert!(bad_measure.validate().is_err());
    }
}

#[test]
fn mannequin_mesh_matches_primitives_and_pose_presets() {
    let mesh = mannequin_mesh(BodySize::Medium, BodyPose::APose);
    assert!(!mesh.positions_m.is_empty());
    assert_eq!(mesh.positions_m.len(), mesh.normals_m.len());
    assert!(!mesh.triangles.is_empty());
    assert!(mesh
        .triangles
        .iter()
        .all(|t| t.iter().all(|&i| (i as usize) < mesh.positions_m.len())));
    let primitives = mannequin_for(BodySize::Medium, BodyPose::APose);
    let mut min_p = [f64::INFINITY; 3];
    let mut max_p = [f64::NEG_INFINITY; 3];
    for part in &primitives {
        let (a, b) = match part {
            BodyPrimitive::Ellipsoid { center, radii } => (
                [center.x - radii.x, center.y - radii.y, center.z - radii.z],
                [center.x + radii.x, center.y + radii.y, center.z + radii.z],
            ),
            BodyPrimitive::Capsule { a, b, radius } => (
                [
                    a.x.min(b.x) - radius,
                    a.y.min(b.y) - radius,
                    a.z.min(b.z) - radius,
                ],
                [
                    a.x.max(b.x) + radius,
                    a.y.max(b.y) + radius,
                    a.z.max(b.z) + radius,
                ],
            ),
        };
        for axis in 0..3 {
            min_p[axis] = min_p[axis].min(a[axis]);
            max_p[axis] = max_p[axis].max(b[axis]);
        }
    }
    let mut min_m = [f64::INFINITY; 3];
    let mut max_m = [f64::NEG_INFINITY; 3];
    for p in &mesh.positions_m {
        let values = [p.x, p.y, p.z];
        for axis in 0..3 {
            min_m[axis] = min_m[axis].min(values[axis]);
            max_m[axis] = max_m[axis].max(values[axis]);
        }
    }
    assert!((min_m[0] - min_p[0]).abs() < 1e-4 && (max_m[1] - max_p[1]).abs() < 1e-4);
    // Every primitive is present in the mesh: a round vertex count for ellipsoids
    // (19 * 29 = 551) and capsules (2 * 8 * 23 = 368).
    assert!(mesh.positions_m.len() >= primitives.len() * 300);
    let small = mannequin_mesh(BodySize::Small, BodyPose::APose);
    let large = mannequin_mesh(BodySize::Large, BodyPose::APose);
    assert!(
        large.positions_m.iter().map(|p| p.y).fold(0.0, f64::max)
            > small.positions_m.iter().map(|p| p.y).fold(0.0, f64::max)
    );
    let tpose = mannequin_mesh(BodySize::Medium, BodyPose::TPose);
    let apose = mannequin_mesh(BodySize::Medium, BodyPose::APose);
    assert_ne!(tpose.positions_m, apose.positions_m);
}
