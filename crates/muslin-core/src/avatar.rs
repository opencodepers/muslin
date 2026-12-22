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
