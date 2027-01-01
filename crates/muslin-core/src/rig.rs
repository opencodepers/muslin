//! Generated garment skeleton, skin weights, and baked walk/turn animation clips.
//!
//! The skeleton is a fixed humanoid rig fitted to the garment's bounding box. Every cloth
//! vertex gets two skin weights from the nearest joints. Walk and turn clips reuse the solver
//! frame times, so the cloth motion in the exported glTF comes from the captured simulation
//! frames and the joint motion is keyed on the same timeline.

use crate::error::{MuslinError, Result};
use crate::math::Vec3;
use crate::sim::SimulationResult;
use serde::{Deserialize, Serialize};

/// Schema version of the rig data stored in result JSON.
pub const RIG_SCHEMA_VERSION: u32 = 1;

/// Easing applied to the segment from one clip key to the next key.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ClipEasing {
    /// Straight linear blend between the two keys.
    #[default]
    Linear,
    /// Hold the first key until just before the next key time, then jump.
    Step,
    /// Quadratic ease-in (slow start, fast end).
    EaseIn,
    /// Quadratic ease-out (fast start, slow end).
    EaseOut,
    /// Quadratic ease-in-out (slow start and end).
    EaseInOut,
}

impl ClipEasing {
    /// Stable lowercase name used in rig JSON and the UI.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Linear => "linear",
            Self::Step => "step",
            Self::EaseIn => "ease_in",
            Self::EaseOut => "ease_out",
            Self::EaseInOut => "ease_in_out",
        }
    }

    /// Parse an easing name (accepts the JSON spelling and `ease-in` style dashes).
    pub fn from_name(name: &str) -> Option<Self> {
        match name.trim().to_ascii_lowercase().replace('-', "_").as_str() {
            "linear" => Some(Self::Linear),
            "step" => Some(Self::Step),
            "ease_in" => Some(Self::EaseIn),
            "ease_out" => Some(Self::EaseOut),
            "ease_in_out" => Some(Self::EaseInOut),
            _ => None,
        }
    }

    /// Map a normalized segment parameter `u` in 0..=1 to the eased parameter.
    pub fn apply(self, u: f64) -> f64 {
        let u = u.clamp(0.0, 1.0);
        match self {
            Self::Linear => u,
            Self::Step => {
                if u >= 1.0 {
                    1.0
                } else {
                    0.0
                }
            }
            Self::EaseIn => u * u,
            Self::EaseOut => 1.0 - (1.0 - u) * (1.0 - u),
            Self::EaseInOut => {
                if u < 0.5 {
                    2.0 * u * u
                } else {
                    1.0 - (-2.0 * u + 2.0) * (-2.0 * u + 2.0) / 2.0
                }
            }
        }
    }
}

/// One skeleton joint in world rest space.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RigJoint {
    /// Joint name, for example `root` or `left_upper_arm`.
    pub name: String,
    /// Parent joint index, or `None` for the root.
    pub parent: Option<usize>,
    /// Rest position in metres in world space.
    pub rest_position_m: [f64; 3],
    /// Local translation from the parent joint in metres.
    pub local_translation_m: [f64; 3],
}

/// One animated joint track baked on solver frame times.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RigTrack {
    /// Joint index in [`RigData::joints`].
    pub joint: usize,
    /// Rotation quaternions `[x, y, z, w]` per key, one per clip time.
    pub rotations: Vec<[f64; 4]>,
    /// Optional local translation keys per clip time.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub translations: Vec<[f64; 3]>,
}

/// One baked clip (`walk` or `turn`).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RigClip {
    /// Clip name.
    pub name: String,
    /// Key times in seconds, taken from the solver frames.
    pub times_s: Vec<f64>,
    /// Joint tracks keyed at `times_s`.
    pub tracks: Vec<RigTrack>,
    /// Easing for the segment that starts at each key time (one entry per key time,
    /// or empty for all-linear). The entry for the last key is unused.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub easings: Vec<ClipEasing>,
}

impl RigClip {
    /// Easing for the segment from key `segment` to key `segment + 1` (linear by default).
    pub fn easing_for_segment(&self, segment: usize) -> ClipEasing {
        self.easings
            .get(segment)
            .copied()
            .unwrap_or(ClipEasing::Linear)
    }
}

/// An IK handle attached to a limb joint. Solving moves the chain so the end joint reaches the
/// target position and writes the solved rotations into a clip.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RigIkHandle {
    /// Handle identifier, unique in the rig.
    pub id: String,
    /// End-effector joint index that reaches the target.
    pub joint: usize,
    /// First joint of the IK chain (an ancestor of `joint`).
    pub chain_root: usize,
    /// Target position in world metres.
    pub target_position_m: [f64; 3],
    /// CCD iterations used when solving.
    #[serde(default = "default_ik_iterations")]
    pub iterations: u32,
}

fn default_ik_iterations() -> u32 {
    16
}

/// Skeleton, skin weights, and clips attached to a simulation result.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RigData {
    /// Rig schema version.
    pub schema_version: u32,
    /// Skeleton joints in parent-before-child order.
    pub joints: Vec<RigJoint>,
    /// Joint indices used by the skin, in skin joint order.
    pub skin_joints: Vec<usize>,
    /// Four joint indices per cloth vertex (`[j0, j1, 0, 0]`).
    pub vertex_joints: Vec<[u16; 4]>,
    /// Four normalized skin weights per cloth vertex.
    pub vertex_weights: Vec<[f32; 4]>,
    /// Baked animation clips.
    pub clips: Vec<RigClip>,
    /// Number of solver frames the clips were baked from.
    pub source_frame_count: usize,
    /// IK handles on limbs. Empty for a freshly generated rig.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub ik_handles: Vec<RigIkHandle>,
    /// Optional second rig with shorter proportions that clips are retargeted onto.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub secondary_rig: Option<Box<RigData>>,
}

fn quat_axis_angle(axis: Vec3, angle: f64) -> [f64; 4] {
    let half = angle * 0.5;
    let s = half.sin();
    let axis = axis.normalize_or_zero();
    [axis.x * s, axis.y * s, axis.z * s, half.cos()]
}

fn quat_x(angle: f64) -> [f64; 4] {
    quat_axis_angle(Vec3::new(1.0, 0.0, 0.0), angle)
}

fn quat_y(angle: f64) -> [f64; 4] {
    quat_axis_angle(Vec3::new(0.0, 1.0, 0.0), angle)
}

const IDENTITY: [f64; 4] = [0.0, 0.0, 0.0, 1.0];

/// Build the generated skeleton, skin weights, and walk/turn clips for a simulation result.
pub fn generate_rig(result: &SimulationResult) -> RigData {
    let mut min = Vec3::new(f64::INFINITY, f64::INFINITY, f64::INFINITY);
    let mut max = Vec3::new(f64::NEG_INFINITY, f64::NEG_INFINITY, f64::NEG_INFINITY);
    for p in &result.positions_m {
        min.x = min.x.min(p.x);
        min.y = min.y.min(p.y);
        min.z = min.z.min(p.z);
        max.x = max.x.max(p.x);
        max.y = max.y.max(p.y);
        max.z = max.z.max(p.z);
    }
    if !min.is_finite() || !max.is_finite() {
        min = Vec3::zero();
        max = Vec3::new(0.0, 1.0, 0.0);
    }
    let cx = (min.x + max.x) * 0.5;
    let cz = (min.z + max.z) * 0.5;
    let y0 = min.y;
    let h = (max.y - min.y).max(0.3);
    let point = |x: f64, ny: f64| Vec3::new(cx + x * h, y0 + ny * h, cz);

    let spec: [(&str, Option<usize>, Vec3); 13] = [
        ("root", None, point(0.0, 0.52)),
        ("spine", Some(0), point(0.0, 0.62)),
        ("chest", Some(1), point(0.0, 0.78)),
        ("neck", Some(2), point(0.0, 0.86)),
        ("head", Some(3), point(0.0, 0.95)),
        ("left_upper_arm", Some(2), point(-0.18, 0.80)),
        ("left_forearm", Some(5), point(-0.34, 0.68)),
        ("right_upper_arm", Some(2), point(0.18, 0.80)),
        ("right_forearm", Some(7), point(0.34, 0.68)),
        ("left_thigh", Some(0), point(-0.10, 0.50)),
        ("left_shin", Some(9), point(-0.11, 0.26)),
        ("right_thigh", Some(0), point(0.10, 0.50)),
        ("right_shin", Some(11), point(0.11, 0.26)),
    ];
    let mut joints = Vec::with_capacity(spec.len());
    for (name, parent, world) in spec {
        let local = match parent {
            Some(index) => {
                let parent_pos = spec[index].2;
                world - parent_pos
            }
            None => world,
        };
        joints.push(RigJoint {
            name: name.to_owned(),
            parent,
            rest_position_m: [world.x, world.y, world.z],
            local_translation_m: [local.x, local.y, local.z],
        });
    }
    let skin_joints: Vec<usize> = (0..joints.len()).collect();

    // Two nearest joints per cloth vertex with inverse-square-distance weights.
    let (vertex_joints, vertex_weights) = auto_skin_weights(&joints, &result.positions_m);

    // Key times come from the solver frames so the clips follow the captured cloth motion.
    let times: Vec<f64> = if result.frames.len() >= 2 {
        result
            .frames
            .iter()
            .enumerate()
            .map(|(index, frame)| {
                if frame.simulated_time_s.is_finite() && frame.simulated_time_s > 0.0 {
                    frame.simulated_time_s
                } else {
                    index as f64 * 0.01
                }
            })
            .collect()
    } else {
        vec![0.0, 0.5]
    };
    let duration = times.last().copied().unwrap_or(0.5).max(1e-3);
    let phase = |t: f64| -> f64 {
        let u = (t / duration).clamp(0.0, 1.0);
        (u * std::f64::consts::TAU).sin()
    };
    let mut walk_tracks = Vec::new();
    for (joint, axis, amp) in [
        (5usize, 1.0, 0.55),  // left upper arm swings opposite left leg
        (7usize, -1.0, 0.55), // right upper arm
        (9usize, -1.0, 0.35), // left thigh
        (11usize, 1.0, 0.35), // right thigh
        (6usize, -1.0, 0.25), // left forearm
        (8usize, 1.0, 0.25),  // right forearm
    ] {
        let rotations = times
            .iter()
            .map(|t| quat_x(axis * amp * phase(*t)))
            .collect();
        walk_tracks.push(RigTrack {
            joint,
            rotations,
            translations: Vec::new(),
        });
    }
    let root_base = joints[0].local_translation_m;
    let walk_root: Vec<[f64; 3]> = times
        .iter()
        .map(|t| {
            [
                root_base[0],
                root_base[1] + 0.015 * (2.0 * phase(*t)).abs(),
                root_base[2],
            ]
        })
        .collect();
    walk_tracks.push(RigTrack {
        joint: 0,
        rotations: vec![IDENTITY; times.len()],
        translations: walk_root,
    });

    let turn_tracks = vec![RigTrack {
        joint: 0,
        rotations: times
            .iter()
            .map(|t| quat_y(std::f64::consts::FRAC_PI_2 * (t / duration).clamp(0.0, 1.0)))
            .collect(),
        translations: Vec::new(),
    }];

    RigData {
        schema_version: RIG_SCHEMA_VERSION,
        joints,
        skin_joints,
        vertex_joints,
        vertex_weights,
        clips: vec![
            RigClip {
                name: "walk".to_owned(),
                times_s: times.clone(),
                tracks: walk_tracks,
                easings: Vec::new(),
            },
            RigClip {
                name: "turn".to_owned(),
                times_s: times,
                tracks: turn_tracks,
                easings: Vec::new(),
            },
        ],
        source_frame_count: result.frames.len(),
        ik_handles: Vec::new(),
        secondary_rig: None,
    }
}

/// Accepted falloff names for [`paint_skin_weights`].
pub const SKIN_FALLOFFS: [&str; 3] = ["smooth", "linear", "constant"];

/// Two nearest joints per cloth vertex with inverse-square-distance weights.
/// This is the generated skin shared by [`generate_rig`] and [`reset_skin_weights`].
pub fn auto_skin_weights(
    joints: &[RigJoint],
    positions: &[Vec3],
) -> (Vec<[u16; 4]>, Vec<[f32; 4]>) {
    let mut vertex_joints = Vec::with_capacity(positions.len());
    let mut vertex_weights = Vec::with_capacity(positions.len());
    for p in positions {
        let mut ranked: Vec<(usize, f64)> = joints
            .iter()
            .enumerate()
            .map(|(index, joint)| {
                let r = &joint.rest_position_m;
                let dx = p.x - r[0];
                let dy = p.y - r[1];
                let dz = p.z - r[2];
                (index, 1.0 / (dx * dx + dy * dy + dz * dz + 1e-4))
            })
            .collect();
        ranked.sort_by(|a, b| b.1.total_cmp(&a.1));
        let j0 = ranked.first().copied().unwrap_or((0, 1.0));
        let j1 = ranked.get(1).copied().unwrap_or((0, 0.0));
        let total = (j0.1 + j1.1).max(1e-12);
        let w0 = (j0.1 / total) as f32;
        let w1 = (j1.1 / total) as f32;
        vertex_joints.push([j0.0 as u16, j1.0 as u16, 0, 0]);
        vertex_weights.push([w0, w1, 0.0, 0.0]);
    }
    (vertex_joints, vertex_weights)
}

/// Result of one skin weight paint, reset or measurement.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct PaintReport {
    /// Painted joint index.
    pub joint_index: usize,
    /// Painted joint name.
    pub joint_name: String,
    /// Falloff name used (`smooth`, `linear`, `constant`, or `reset`).
    pub falloff: String,
    /// Brush radius in metres.
    pub radius_m: f64,
    /// Brush strength in 0..=1.
    pub strength: f64,
    /// Vertices whose weights changed.
    pub affected_vertices: usize,
    /// Vertices with a non-zero weight for the painted joint after the edit.
    pub weighted_vertices: usize,
    /// Largest change of the painted joint weight on one vertex.
    pub max_weight_delta: f32,
    /// Mean change of the painted joint weight over changed vertices.
    pub mean_weight_delta: f64,
    /// Minimum weight sum over all vertices after the edit.
    pub weight_sum_min: f32,
    /// Maximum weight sum over all vertices after the edit.
    pub weight_sum_max: f32,
}

fn weight_sums(weights: &[[f32; 4]]) -> (f32, f32) {
    let mut min = f32::INFINITY;
    let mut max = f32::NEG_INFINITY;
    for w in weights {
        let s: f32 = w.iter().sum();
        min = min.min(s);
        max = max.max(s);
    }
    if !min.is_finite() {
        min = 0.0;
    }
    if !max.is_finite() {
        max = 0.0;
    }
    (min, max)
}

/// Paint one joint's skin weight with a sphere brush.
///
/// Every cloth vertex within `radius_m` of `center_m` blends toward `joint_name` by
/// `strength * falloff(1 - d / radius)`. The four weights stay non-negative and normalized to 1.
#[allow(clippy::too_many_arguments)]
pub fn paint_skin_weights(
    rig: &mut RigData,
    positions: &[Vec3],
    joint_name: &str,
    center_m: [f64; 3],
    radius_m: f64,
    strength: f64,
    falloff: &str,
) -> Result<PaintReport> {
    if positions.len() != rig.vertex_joints.len() || positions.len() != rig.vertex_weights.len() {
        return Err(MuslinError::Simulation(format!(
            "rig skin count does not match {} cloth vertices",
            positions.len()
        )));
    }
    let joint = joint_index(rig, joint_name)?;
    if center_m.iter().any(|v| !v.is_finite()) {
        return Err(MuslinError::Simulation(
            "rig skin brush centre must be finite".to_owned(),
        ));
    }
    if !radius_m.is_finite() || radius_m <= 0.0 || radius_m > 10.0 {
        return Err(MuslinError::Simulation(
            "rig skin brush radius must be finite and in (0, 10] metres".to_owned(),
        ));
    }
    if !strength.is_finite() || !(0.0..=1.0).contains(&strength) {
        return Err(MuslinError::Simulation(
            "rig skin brush strength must be finite and in 0..=1".to_owned(),
        ));
    }
    if !SKIN_FALLOFFS.contains(&falloff) {
        return Err(MuslinError::Simulation(format!(
            "unknown skin falloff '{falloff}' (use smooth, linear or constant)"
        )));
    }
    let center = Vec3::new(center_m[0], center_m[1], center_m[2]);
    let mut changed = 0usize;
    let mut max_delta = 0.0f32;
    let mut delta_sum = 0.0f64;
    for (index, p) in positions.iter().enumerate() {
        let d = p.distance(center);
        if d > radius_m {
            continue;
        }
        let t = (1.0 - d / radius_m).clamp(0.0, 1.0);
        let factor = match falloff {
            "linear" => t,
            "constant" => 1.0,
            _ => t * t * (3.0 - 2.0 * t),
        };
        let amount = strength * factor;
        if amount <= 1e-12 {
            continue;
        }
        let mut joints = rig.vertex_joints[index];
        let mut weights = rig.vertex_weights[index];
        let slot = match joints.iter().position(|&j| j as usize == joint) {
            Some(slot) => slot,
            None => {
                let mut best = 0usize;
                for s in 1..4 {
                    if weights[s] < weights[best] {
                        best = s;
                    }
                }
                joints[best] = joint as u16;
                weights[best] = 0.0;
                best
            }
        };
        let old = weights[slot];
        if old >= 1.0 - 1e-6 {
            continue;
        }
        let new_weight = old + (1.0 - old) * amount as f32;
        let delta = new_weight - old;
        if delta.abs() <= 1e-9 {
            continue;
        }
        let scale = if old > 1e-6 {
            (1.0 - new_weight) / (1.0 - old)
        } else {
            1.0 - new_weight
        };
        for (s, weight) in weights.iter_mut().enumerate() {
            if s != slot {
                *weight *= scale;
            }
        }
        weights[slot] = new_weight;
        let sum: f32 = weights.iter().sum();
        if sum > 0.0 {
            for w in &mut weights {
                *w /= sum;
            }
        }
        rig.vertex_joints[index] = joints;
        rig.vertex_weights[index] = weights;
        changed += 1;
        max_delta = max_delta.max(delta.abs());
        delta_sum += delta.abs() as f64;
    }
    rig.validate(positions.len())?;
    let weighted_vertices = rig
        .vertex_joints
        .iter()
        .zip(rig.vertex_weights.iter())
        .filter(|(joints, weights)| {
            joints
                .iter()
                .zip(weights.iter())
                .any(|(&j, &w)| j as usize == joint && w > 0.0)
        })
        .count();
    let (weight_sum_min, weight_sum_max) = weight_sums(&rig.vertex_weights);
    Ok(PaintReport {
        joint_index: joint,
        joint_name: joint_name.to_owned(),
        falloff: falloff.to_owned(),
        radius_m,
        strength,
        affected_vertices: changed,
        weighted_vertices,
        max_weight_delta: max_delta,
        mean_weight_delta: if changed > 0 {
            delta_sum / changed as f64
        } else {
            0.0
        },
        weight_sum_min,
        weight_sum_max,
    })
}

/// Reset the skin weights to the generated two-nearest-joint weights.
pub fn reset_skin_weights(rig: &mut RigData, positions: &[Vec3]) -> Result<PaintReport> {
    if positions.len() != rig.vertex_joints.len() || positions.len() != rig.vertex_weights.len() {
        return Err(MuslinError::Simulation(format!(
            "rig skin count does not match {} cloth vertices",
            positions.len()
        )));
    }
    let (new_joints, new_weights) = auto_skin_weights(&rig.joints, positions);
    let mut changed = 0usize;
    let mut max_delta = 0.0f32;
    let mut delta_sum = 0.0f64;
    for index in 0..positions.len() {
        let old = rig.vertex_weights[index];
        let fresh = new_weights[index];
        let mut vertex_delta = 0.0f32;
        for s in 0..4 {
            vertex_delta = vertex_delta.max((old[s] - fresh[s]).abs());
        }
        let joints_changed = rig.vertex_joints[index] != new_joints[index];
        if vertex_delta > 0.0 || joints_changed {
            changed += 1;
            max_delta = max_delta.max(vertex_delta);
            delta_sum += vertex_delta as f64;
        }
    }
    rig.vertex_joints = new_joints;
    rig.vertex_weights = new_weights;
    rig.validate(positions.len())?;
    let (weight_sum_min, weight_sum_max) = weight_sums(&rig.vertex_weights);
    Ok(PaintReport {
        joint_index: 0,
        joint_name: String::new(),
        falloff: "reset".to_owned(),
        radius_m: 0.0,
        strength: 0.0,
        affected_vertices: changed,
        weighted_vertices: positions.len(),
        max_weight_delta: max_delta,
        mean_weight_delta: if changed > 0 {
            delta_sum / changed as f64
        } else {
            0.0
        },
        weight_sum_min,
        weight_sum_max,
    })
}

/// Linear-blend skin the cloth with one joint rotated about `axis` by `angle_deg` from rest.
pub fn skin_pose_positions(
    rig: &RigData,
    positions: &[Vec3],
    joint_name: &str,
    axis: [f64; 3],
    angle_deg: f64,
) -> Result<Vec<Vec3>> {
    if positions.len() != rig.vertex_joints.len() || positions.len() != rig.vertex_weights.len() {
        return Err(MuslinError::Simulation(format!(
            "rig skin count does not match {} cloth vertices",
            positions.len()
        )));
    }
    let target = joint_index(rig, joint_name)?;
    if axis.iter().any(|v| !v.is_finite()) || !angle_deg.is_finite() {
        return Err(MuslinError::Simulation(
            "rig pose axis and angle must be finite".to_owned(),
        ));
    }
    let len = (axis[0] * axis[0] + axis[1] * axis[1] + axis[2] * axis[2]).sqrt();
    if len <= 1e-12 {
        return Err(MuslinError::Simulation(
            "rig pose axis must not be zero".to_owned(),
        ));
    }
    let mut local_rot = vec![IDENTITY; rig.joints.len()];
    local_rot[target] = quat_axis_angle(
        Vec3::new(axis[0] / len, axis[1] / len, axis[2] / len),
        angle_deg.to_radians(),
    );
    let mut world_rot = vec![IDENTITY; rig.joints.len()];
    let mut world_pos = vec![Vec3::zero(); rig.joints.len()];
    for (index, joint) in rig.joints.iter().enumerate() {
        let local_t = vec3_from_array(joint.local_translation_m);
        match joint.parent {
            Some(parent) if parent < index => {
                world_rot[index] = quat_normalize(quat_mul(world_rot[parent], local_rot[index]));
                world_pos[index] = world_pos[parent] + quat_rotate(world_rot[parent], local_t);
            }
            _ => {
                world_rot[index] = local_rot[index];
                world_pos[index] = local_t;
            }
        }
    }
    let mut out = Vec::with_capacity(positions.len());
    for (index, p) in positions.iter().enumerate() {
        let joints = rig.vertex_joints[index];
        let weights = rig.vertex_weights[index];
        let mut acc = Vec3::zero();
        for slot in 0..4 {
            let w = weights[slot] as f64;
            if w <= 0.0 {
                continue;
            }
            let j = joints[slot] as usize;
            if j >= rig.joints.len() {
                continue;
            }
            let rest = vec3_from_array(rig.joints[j].rest_position_m);
            let moved = world_pos[j] + quat_rotate(world_rot[j], *p - rest);
            acc += moved * w;
        }
        out.push(acc);
    }
    Ok(out)
}

/// Deformed cloth positions as flat `[x, y, z]` triples after posing one joint.
pub fn skin_deformed_positions(
    rig: &RigData,
    positions: &[Vec3],
    joint_name: &str,
    axis: [f64; 3],
    angle_deg: f64,
) -> Result<Vec<[f32; 3]>> {
    Ok(
        skin_pose_positions(rig, positions, joint_name, axis, angle_deg)?
            .into_iter()
            .map(|p| [p.x as f32, p.y as f32, p.z as f32])
            .collect(),
    )
}

/// Count moved vertices and the largest rest-to-posed displacement in metres.
pub fn skin_displacement(rest: &[Vec3], posed: &[Vec3]) -> (usize, f64) {
    let mut moved = 0usize;
    let mut max = 0.0f64;
    for (a, b) in rest.iter().zip(posed.iter()) {
        let d = a.distance(*b);
        if d > 1e-9 {
            moved += 1;
        }
        if d > max {
            max = d;
        }
    }
    (moved, max)
}

impl RigData {
    /// Validate counts against the cloth vertex count and clip key counts.
    pub fn validate(&self, vertex_count: usize) -> Result<()> {
        if self.schema_version != RIG_SCHEMA_VERSION {
            return Err(MuslinError::Simulation(format!(
                "unsupported rig schema version {}",
                self.schema_version
            )));
        }
        if self.joints.is_empty() {
            return Err(MuslinError::Simulation("rig has no joints".to_owned()));
        }
        for (index, joint) in self.joints.iter().enumerate() {
            if joint.name.trim().is_empty() {
                return Err(MuslinError::Simulation(format!(
                    "rig joint {index} has an empty name"
                )));
            }
            if let Some(parent) = joint.parent {
                if parent >= self.joints.len() || parent == index {
                    return Err(MuslinError::Simulation(format!(
                        "rig joint {index} has an invalid parent"
                    )));
                }
            }
            if joint.rest_position_m.iter().any(|v| !v.is_finite())
                || joint.local_translation_m.iter().any(|v| !v.is_finite())
            {
                return Err(MuslinError::Simulation(format!(
                    "rig joint {index} has a non-finite position"
                )));
            }
        }
        for (index, joint) in self.joints.iter().enumerate() {
            let mut cursor = joint.parent;
            let mut steps = 0usize;
            while let Some(parent) = cursor {
                if parent >= self.joints.len() || parent == index || steps > self.joints.len() {
                    return Err(MuslinError::Simulation(format!(
                        "rig joint {index} has a parent cycle"
                    )));
                }
                cursor = self.joints[parent].parent;
                steps += 1;
            }
        }
        if self.skin_joints.len() != self.joints.len()
            || self
                .skin_joints
                .iter()
                .enumerate()
                .any(|(slot, &joint)| joint != slot)
        {
            return Err(MuslinError::Simulation(
                "rig skin_joints must list every joint in order".to_owned(),
            ));
        }
        for handle in &self.ik_handles {
            if handle.joint >= self.joints.len()
                || handle.chain_root >= self.joints.len()
                || handle.id.trim().is_empty()
                || handle.target_position_m.iter().any(|v| !v.is_finite())
            {
                return Err(MuslinError::Simulation(
                    "rig has an invalid IK handle".to_owned(),
                ));
            }
        }
        if self.vertex_joints.len() != vertex_count || self.vertex_weights.len() != vertex_count {
            return Err(MuslinError::Simulation(format!(
                "rig skin count does not match {vertex_count} cloth vertices"
            )));
        }
        for (index, joints) in self.vertex_joints.iter().enumerate() {
            for &joint in joints {
                if joint as usize >= self.joints.len() {
                    return Err(MuslinError::Simulation(format!(
                        "rig vertex {index} references out-of-range joint {joint}"
                    )));
                }
            }
            let weights = self.vertex_weights[index];
            let sum: f32 = weights.iter().sum();
            if !weights.iter().all(|w| w.is_finite() && *w >= 0.0) || (sum - 1.0).abs() > 0.01 {
                return Err(MuslinError::Simulation(format!(
                    "rig vertex {index} weights are not normalized"
                )));
            }
        }
        for clip in &self.clips {
            if clip.times_s.len() < 2 {
                return Err(MuslinError::Simulation(format!(
                    "rig clip '{}' has fewer than two keys",
                    clip.name
                )));
            }
            if !clip.easings.is_empty() && clip.easings.len() != clip.times_s.len() {
                return Err(MuslinError::Simulation(format!(
                    "rig clip '{}' has {} easing entries for {} keys",
                    clip.name,
                    clip.easings.len(),
                    clip.times_s.len()
                )));
            }
            for track in &clip.tracks {
                if track.joint >= self.joints.len() || track.rotations.len() != clip.times_s.len() {
                    return Err(MuslinError::Simulation(format!(
                        "rig clip '{}' has an invalid track",
                        clip.name
                    )));
                }
                if !track.translations.is_empty() && track.translations.len() != clip.times_s.len()
                {
                    return Err(MuslinError::Simulation(format!(
                        "rig clip '{}' has invalid translation keys",
                        clip.name
                    )));
                }
            }
        }
        if let Some(secondary) = &self.secondary_rig {
            if secondary.secondary_rig.is_some() {
                return Err(MuslinError::Simulation(
                    "rig secondary form cannot have its own secondary rig".to_owned(),
                ));
            }
            secondary.validate(vertex_count)?;
        }
        Ok(())
    }
}

/// World-space pose of a rig clip sampled at one time, with the skinned cloth vertices.
#[derive(Clone, Debug, PartialEq)]
pub struct RigClipPose {
    /// Clip name.
    pub clip: String,
    /// Requested sample time in seconds before clamping to the clip range.
    pub time_s: f64,
    /// Sample time actually used (clamped to the clip's first and last key times).
    pub sampled_time_s: f64,
    /// Clip duration in seconds (last key time minus first key time).
    pub duration_s: f64,
    /// World position of each joint at `sampled_time_s`, in metres.
    pub joint_world_positions_m: Vec<[f64; 3]>,
    /// World rotation of each joint at `sampled_time_s`, as `[x, y, z, w]` quaternions.
    pub joint_world_rotations: Vec<[f64; 4]>,
    /// Skinned cloth vertex positions in metres, same order as the source particles.
    pub vertices_m: Vec<Vec3>,
    /// Largest distance between a source vertex and its skinned position, in metres.
    pub max_displacement_m: f64,
    /// Number of vertices that moved more than 1e-6 m from the source positions.
    pub moved_vertices: usize,
}

fn quat_slerp(a: [f64; 4], b: [f64; 4], t: f64) -> [f64; 4] {
    let a = quat_normalize(a);
    let mut b = quat_normalize(b);
    let mut dot = a[0] * b[0] + a[1] * b[1] + a[2] * b[2] + a[3] * b[3];
    if dot < 0.0 {
        b = [-b[0], -b[1], -b[2], -b[3]];
        dot = -dot;
    }
    if dot > 0.9995 {
        return quat_normalize([
            a[0] + (b[0] - a[0]) * t,
            a[1] + (b[1] - a[1]) * t,
            a[2] + (b[2] - a[2]) * t,
            a[3] + (b[3] - a[3]) * t,
        ]);
    }
    let theta = dot.clamp(-1.0, 1.0).acos();
    let sin = theta.sin();
    let wa = ((1.0 - t) * theta).sin() / sin;
    let wb = (t * theta).sin() / sin;
    quat_normalize([
        a[0] * wa + b[0] * wb,
        a[1] * wa + b[1] * wb,
        a[2] * wa + b[2] * wb,
        a[3] * wa + b[3] * wb,
    ])
}

/// Sample one track at `time_s` (already clamped to the clip range). Returns the local
/// rotation and the optional local translation key; `None` means use the joint's rest local
/// translation.
fn sample_track(track: &RigTrack, clip: &RigClip, time_s: f64) -> ([f64; 4], Option<[f64; 3]>) {
    let times_s = &clip.times_s;
    let n = times_s.len().min(track.rotations.len());
    if n == 0 {
        return (IDENTITY, None);
    }
    let translation_at = |index: usize| -> [f64; 3] {
        track
            .translations
            .get(index)
            .copied()
            .unwrap_or([0.0, 0.0, 0.0])
    };
    if time_s <= times_s[0] || n == 1 {
        return (
            quat_normalize(track.rotations[0]),
            if track.translations.is_empty() {
                None
            } else {
                Some(translation_at(0))
            },
        );
    }
    if time_s >= times_s[n - 1] {
        return (
            quat_normalize(track.rotations[n - 1]),
            if track.translations.is_empty() {
                None
            } else {
                Some(translation_at(n - 1))
            },
        );
    }
    let mut segment = 0usize;
    for index in 0..n - 1 {
        if time_s >= times_s[index] && time_s <= times_s[index + 1] {
            segment = index;
            break;
        }
    }
    let span = times_s[segment + 1] - times_s[segment];
    let t = if span > 1e-12 {
        ((time_s - times_s[segment]) / span).clamp(0.0, 1.0)
    } else {
        0.0
    };
    let t = clip.easing_for_segment(segment).apply(t);
    let rotation = quat_slerp(track.rotations[segment], track.rotations[segment + 1], t);
    let translation = if track.translations.is_empty() {
        None
    } else {
        let a = translation_at(segment);
        let b = translation_at(segment + 1);
        Some([
            a[0] + (b[0] - a[0]) * t,
            a[1] + (b[1] - a[1]) * t,
            a[2] + (b[2] - a[2]) * t,
        ])
    };
    (rotation, translation)
}

/// Pose a rig clip at `time_s` on the shared skeleton and skin the given cloth positions with
/// linear blend skinning. Walks the parent hierarchy, slerps rotation keys, lerps translation
/// keys and clamps `time_s` to the clip range. This is the same evaluation path the desktop
/// rig panel and the browser live preview use before export; the baked walk/turn export path
/// is separate and unchanged.
pub fn pose_rig_clip(
    rig: &RigData,
    base_positions: &[Vec3],
    clip_name: &str,
    time_s: f64,
) -> Result<RigClipPose> {
    if !time_s.is_finite() {
        return Err(MuslinError::Simulation(
            "rig clip preview time must be finite".to_owned(),
        ));
    }
    let clip = rig
        .clips
        .iter()
        .find(|clip| clip.name == clip_name)
        .ok_or_else(|| MuslinError::Simulation(format!("rig clip '{clip_name}' not found")))?;
    if clip.times_s.is_empty() {
        return Err(MuslinError::Simulation(format!(
            "rig clip '{clip_name}' has no key times"
        )));
    }
    if base_positions.len() != rig.vertex_joints.len()
        || base_positions.len() != rig.vertex_weights.len()
    {
        return Err(MuslinError::Simulation(format!(
            "rig has {} skin entries but {} cloth vertices were given",
            rig.vertex_joints.len(),
            base_positions.len()
        )));
    }
    let first = clip.times_s[0];
    let last = *clip.times_s.last().unwrap_or(&first);
    let sampled_time_s = time_s.clamp(first.min(last), first.max(last));
    let duration_s = (last - first).abs();
    let joint_count = rig.joints.len();
    let mut local_rotations = vec![IDENTITY; joint_count];
    let mut local_translations: Vec<[f64; 3]> = rig
        .joints
        .iter()
        .map(|joint| joint.local_translation_m)
        .collect();
    for track in &clip.tracks {
        if track.joint >= joint_count || track.rotations.is_empty() {
            continue;
        }
        let (rotation, translation) = sample_track(track, clip, sampled_time_s);
        local_rotations[track.joint] = rotation;
        if let Some(translation) = translation {
            local_translations[track.joint] = translation;
        }
    }
    let mut world_positions = vec![[0.0_f64; 3]; joint_count];
    let mut world_rotations = vec![IDENTITY; joint_count];
    let mut done = vec![false; joint_count];
    for _ in 0..joint_count {
        let mut progressed = false;
        for index in 0..joint_count {
            if done[index] {
                continue;
            }
            let parent = rig.joints[index].parent;
            let (parent_pos, parent_rot) = match parent {
                None => (Vec3::zero(), IDENTITY),
                Some(parent) if parent < joint_count => {
                    if !done[parent] {
                        continue;
                    }
                    (
                        vec3_from_array(world_positions[parent]),
                        world_rotations[parent],
                    )
                }
                Some(parent) => {
                    return Err(MuslinError::Simulation(format!(
                        "rig joint {index} parent {parent} is out of range"
                    )));
                }
            };
            let local = vec3_from_array(local_translations[index]);
            let world = parent_pos + quat_rotate(parent_rot, local);
            world_positions[index] = array_from_vec3(world);
            world_rotations[index] = quat_normalize(quat_mul(parent_rot, local_rotations[index]));
            done[index] = true;
            progressed = true;
        }
        if done.iter().all(|value| *value) {
            break;
        }
        if !progressed {
            return Err(MuslinError::Simulation(
                "rig joint hierarchy has a cycle".to_owned(),
            ));
        }
    }
    let mut vertices_m = Vec::with_capacity(base_positions.len());
    let mut max_displacement_m = 0.0_f64;
    let mut moved_vertices = 0usize;
    for (vertex_index, base) in base_positions.iter().enumerate() {
        let mut sum = Vec3::zero();
        let mut weight_sum = 0.0_f64;
        for slot in 0..4 {
            let weight = rig.vertex_weights[vertex_index][slot] as f64;
            if weight <= 0.0 {
                continue;
            }
            let joint = rig.vertex_joints[vertex_index][slot] as usize;
            if joint >= joint_count {
                continue;
            }
            let rest = rig.joints[joint].rest_position_m;
            let rest_vec = vec3_from_array(rest);
            let posed = vec3_from_array(world_positions[joint])
                + quat_rotate(world_rotations[joint], *base - rest_vec);
            sum += posed * weight;
            weight_sum += weight;
        }
        let posed = if weight_sum > 1e-12 {
            sum * (1.0 / weight_sum)
        } else {
            *base
        };
        let displacement = (posed - *base).length();
        if displacement > max_displacement_m {
            max_displacement_m = displacement;
        }
        if displacement > 1e-6 {
            moved_vertices += 1;
        }
        vertices_m.push(posed);
    }
    Ok(RigClipPose {
        clip: clip_name.to_owned(),
        time_s,
        sampled_time_s,
        duration_s,
        joint_world_positions_m: world_positions,
        joint_world_rotations: world_rotations,
        vertices_m,
        max_displacement_m,
        moved_vertices,
    })
}

/// Joint rest world position as a [`Vec3`].
pub fn joint_world(joint: &RigJoint) -> Vec3 {
    Vec3::new(
        joint.rest_position_m[0],
        joint.rest_position_m[1],
        joint.rest_position_m[2],
    )
}

fn vec3_from_array(value: [f64; 3]) -> Vec3 {
    Vec3::new(value[0], value[1], value[2])
}

fn array_from_vec3(value: Vec3) -> [f64; 3] {
    [value.x, value.y, value.z]
}

fn recompute_local_translations(rig: &mut RigData) {
    for index in 0..rig.joints.len() {
        let parent = rig.joints[index].parent;
        let world = vec3_from_array(rig.joints[index].rest_position_m);
        let local = match parent {
            Some(parent) => world - vec3_from_array(rig.joints[parent].rest_position_m),
            None => world,
        };
        rig.joints[index].local_translation_m = array_from_vec3(local);
    }
}

fn joint_index(rig: &RigData, name_or_index: &str) -> Result<usize> {
    if let Ok(index) = name_or_index.parse::<usize>() {
        if index < rig.joints.len() {
            return Ok(index);
        }
    }
    rig.joints
        .iter()
        .position(|joint| joint.name == name_or_index)
        .ok_or_else(|| MuslinError::Simulation(format!("rig joint '{name_or_index}' not found")))
}

/// Add a joint under an optional parent and return its index. The new joint joins the skin's
/// joint list, so exports stay valid; existing vertex weights are unchanged.
pub fn add_joint(
    rig: &mut RigData,
    name: &str,
    parent: Option<usize>,
    position_m: [f64; 3],
) -> Result<usize> {
    if name.trim().is_empty() {
        return Err(MuslinError::Simulation(
            "rig joint name must not be empty".to_owned(),
        ));
    }
    if rig.joints.iter().any(|joint| joint.name == name) {
        return Err(MuslinError::Simulation(format!(
            "rig joint '{name}' already exists"
        )));
    }
    if let Some(parent) = parent {
        if parent >= rig.joints.len() {
            return Err(MuslinError::Simulation(format!(
                "rig parent joint {parent} is out of range"
            )));
        }
    }
    if position_m.iter().any(|value| !value.is_finite()) {
        return Err(MuslinError::Simulation(
            "rig joint position must be finite".to_owned(),
        ));
    }
    let world = vec3_from_array(position_m);
    let local = match parent {
        Some(parent) => world - vec3_from_array(rig.joints[parent].rest_position_m),
        None => world,
    };
    let index = rig.joints.len();
    rig.joints.push(RigJoint {
        name: name.to_owned(),
        parent,
        rest_position_m: position_m,
        local_translation_m: array_from_vec3(local),
    });
    rig.skin_joints.push(index);
    Ok(index)
}

/// Remove a joint and reparent its children to its parent. Skin weights, clip tracks, and
/// vertex joint indices are remapped to the remaining joints.
pub fn remove_joint(rig: &mut RigData, index: usize) -> Result<()> {
    if index >= rig.joints.len() {
        return Err(MuslinError::Simulation(format!(
            "rig joint {index} is out of range"
        )));
    }
    if rig.joints.len() <= 1 {
        return Err(MuslinError::Simulation(
            "cannot remove the last rig joint".to_owned(),
        ));
    }
    let removed_parent = rig.joints[index].parent;
    for (joint_index, joint) in rig.joints.iter_mut().enumerate() {
        if joint_index != index && joint.parent == Some(index) {
            joint.parent = removed_parent;
        }
    }
    rig.joints.remove(index);
    let remap = |old: usize| -> usize {
        if old == index {
            removed_parent
                .map(|parent| if parent > index { parent - 1 } else { parent })
                .unwrap_or(0)
        } else if old > index {
            old - 1
        } else {
            old
        }
    };
    for joint in &mut rig.joints {
        joint.parent = joint.parent.map(remap);
    }
    let fallback = remap(index).min(rig.joints.len().saturating_sub(1));
    for joints in &mut rig.vertex_joints {
        for slot in joints.iter_mut() {
            let old = *slot as usize;
            let new = if old == index { fallback } else { remap(old) };
            *slot = new.min(rig.joints.len().saturating_sub(1)) as u16;
        }
    }
    for clip in &mut rig.clips {
        for track in &mut clip.tracks {
            track.joint = if track.joint == index {
                fallback
            } else {
                remap(track.joint)
            };
        }
        clip.tracks.retain(|track| track.joint < rig.joints.len());
    }
    for handle in &mut rig.ik_handles {
        handle.joint = if handle.joint == index {
            fallback
        } else {
            remap(handle.joint)
        };
        handle.chain_root = if handle.chain_root == index {
            fallback
        } else {
            remap(handle.chain_root)
        };
    }
    rig.skin_joints = (0..rig.joints.len()).collect();
    recompute_local_translations(rig);
    Ok(())
}

/// Move a joint to a new world rest position. Child local translations are recomputed.
pub fn move_joint(rig: &mut RigData, joint: &str, position_m: [f64; 3]) -> Result<()> {
    if position_m.iter().any(|value| !value.is_finite()) {
        return Err(MuslinError::Simulation(
            "rig joint position must be finite".to_owned(),
        ));
    }
    let index = joint_index(rig, joint)?;
    rig.joints[index].rest_position_m = position_m;
    recompute_local_translations(rig);
    Ok(())
}

/// Rename a joint. Names must be non-empty and unique in the rig.
pub fn rename_joint(rig: &mut RigData, joint: &str, new_name: &str) -> Result<()> {
    if new_name.trim().is_empty() {
        return Err(MuslinError::Simulation(
            "rig joint name must not be empty".to_owned(),
        ));
    }
    let index = joint_index(rig, joint)?;
    if rig
        .joints
        .iter()
        .enumerate()
        .any(|(other, candidate)| other != index && candidate.name == new_name)
    {
        return Err(MuslinError::Simulation(format!(
            "rig joint '{new_name}' already exists"
        )));
    }
    rig.joints[index].name = new_name.to_owned();
    Ok(())
}

/// Set the parent of a joint. Passing `None` makes it a root joint. Cycles are rejected.
pub fn set_joint_parent(rig: &mut RigData, joint: &str, parent: Option<usize>) -> Result<()> {
    let index = joint_index(rig, joint)?;
    if let Some(parent) = parent {
        if parent >= rig.joints.len() {
            return Err(MuslinError::Simulation(format!(
                "rig parent joint {parent} is out of range"
            )));
        }
        if parent == index {
            return Err(MuslinError::Simulation(
                "a rig joint cannot be its own parent".to_owned(),
            ));
        }
        let mut cursor = Some(parent);
        let mut steps = 0usize;
        while let Some(candidate) = cursor {
            if candidate == index {
                return Err(MuslinError::Simulation(
                    "rig parent change would create a cycle".to_owned(),
                ));
            }
            cursor = rig.joints[candidate].parent;
            steps += 1;
            if steps > rig.joints.len() {
                return Err(MuslinError::Simulation(
                    "rig parent chain has a cycle".to_owned(),
                ));
            }
        }
    }
    rig.joints[index].parent = parent;
    recompute_local_translations(rig);
    Ok(())
}

/// List the joint indices from `chain_root` down to `joint`, in parent-to-child order.
pub fn ik_chain(rig: &RigData, chain_root: usize, joint: usize) -> Result<Vec<usize>> {
    if chain_root >= rig.joints.len() || joint >= rig.joints.len() {
        return Err(MuslinError::Simulation(
            "rig IK joint is out of range".to_owned(),
        ));
    }
    let mut chain = vec![joint];
    let mut cursor = joint;
    while cursor != chain_root {
        cursor = rig.joints[cursor].parent.ok_or_else(|| {
            MuslinError::Simulation(
                "rig IK chain_root is not an ancestor of the end joint".to_owned(),
            )
        })?;
        chain.push(cursor);
        if chain.len() > rig.joints.len() {
            return Err(MuslinError::Simulation(
                "rig IK chain has a cycle".to_owned(),
            ));
        }
    }
    chain.reverse();
    Ok(chain)
}

fn quat_normalize(q: [f64; 4]) -> [f64; 4] {
    let len = (q[0] * q[0] + q[1] * q[1] + q[2] * q[2] + q[3] * q[3]).sqrt();
    if len <= 1e-12 {
        IDENTITY
    } else {
        [q[0] / len, q[1] / len, q[2] / len, q[3] / len]
    }
}

fn quat_mul(a: [f64; 4], b: [f64; 4]) -> [f64; 4] {
    [
        a[3] * b[0] + a[0] * b[3] + a[1] * b[2] - a[2] * b[1],
        a[3] * b[1] - a[0] * b[2] + a[1] * b[3] + a[2] * b[0],
        a[3] * b[2] + a[0] * b[1] - a[1] * b[0] + a[2] * b[3],
        a[3] * b[3] - a[0] * b[0] - a[1] * b[1] - a[2] * b[2],
    ]
}

fn quat_inverse(q: [f64; 4]) -> [f64; 4] {
    [-q[0], -q[1], -q[2], q[3]]
}

fn quat_rotate(q: [f64; 4], v: Vec3) -> Vec3 {
    let u = Vec3::new(q[0], q[1], q[2]);
    let s = q[3];
    u * (2.0 * u.dot(v)) + v * (s * s - u.dot(u)) + u.cross(v) * (2.0 * s)
}

/// Add an IK handle on a limb. `chain_root` defaults to the joint's grandparent when present,
/// otherwise its parent or the joint itself.
pub fn add_ik_handle(
    rig: &mut RigData,
    id: &str,
    joint: &str,
    target_position_m: [f64; 3],
    chain_root: Option<usize>,
) -> Result<RigIkHandle> {
    if id.trim().is_empty() {
        return Err(MuslinError::Simulation(
            "rig IK handle id must not be empty".to_owned(),
        ));
    }
    if rig.ik_handles.iter().any(|handle| handle.id == id) {
        return Err(MuslinError::Simulation(format!(
            "rig IK handle '{id}' already exists"
        )));
    }
    if target_position_m.iter().any(|value| !value.is_finite()) {
        return Err(MuslinError::Simulation(
            "rig IK target must be finite".to_owned(),
        ));
    }
    let end = joint_index(rig, joint)?;
    let root = match chain_root {
        Some(root) => root,
        None => {
            let parent = rig.joints[end].parent;
            parent
                .and_then(|parent| rig.joints[parent].parent)
                .or(parent)
                .unwrap_or(end)
        }
    };
    let _ = ik_chain(rig, root, end)?;
    let handle = RigIkHandle {
        id: id.to_owned(),
        joint: end,
        chain_root: root,
        target_position_m,
        iterations: default_ik_iterations(),
    };
    rig.ik_handles.push(handle.clone());
    Ok(handle)
}

/// Update an existing IK handle target and/or iteration count. The handle id and chain are
/// kept; returns the updated handle.
pub fn update_ik_handle(
    rig: &mut RigData,
    id: &str,
    target_position_m: Option<[f64; 3]>,
    iterations: Option<u32>,
) -> Result<RigIkHandle> {
    if let Some(target) = target_position_m {
        if target.iter().any(|value| !value.is_finite()) {
            return Err(MuslinError::Simulation(
                "rig IK target must be finite".to_owned(),
            ));
        }
    }
    if let Some(count) = iterations {
        if count == 0 || count > 256 {
            return Err(MuslinError::Simulation(
                "rig IK iterations must be in 1..=256".to_owned(),
            ));
        }
    }
    let handle = rig
        .ik_handles
        .iter_mut()
        .find(|handle| handle.id == id)
        .ok_or_else(|| MuslinError::Simulation(format!("rig IK handle '{id}' not found")))?;
    if let Some(target) = target_position_m {
        handle.target_position_m = target;
    }
    if let Some(count) = iterations {
        handle.iterations = count;
    }
    Ok(handle.clone())
}

/// Remove an IK handle by id. Returns the removed handle.
pub fn remove_ik_handle(rig: &mut RigData, id: &str) -> Result<RigIkHandle> {
    let index = rig
        .ik_handles
        .iter()
        .position(|handle| handle.id == id)
        .ok_or_else(|| MuslinError::Simulation(format!("rig IK handle '{id}' not found")))?;
    Ok(rig.ik_handles.remove(index))
}

/// Measured result of solving one IK handle: end-effector distance to the target before and
/// after the cyclic coordinate descent solve.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct IkSolveReport {
    /// Handle id.
    pub handle_id: String,
    /// End-effector joint name.
    pub joint: String,
    /// First joint of the solved chain.
    pub chain_root: String,
    /// Number of joints in the solved chain.
    pub chain_joints: usize,
    /// Distance from the rest end joint to the target before solving, in metres.
    pub before_error_m: f64,
    /// Distance from the solved end joint to the target after solving, in metres.
    pub after_error_m: f64,
    /// CCD iterations used.
    pub iterations: u32,
}

type SolvedRotations = Vec<(usize, [f64; 4])>;

fn solve_ik_handle_world(
    rig: &RigData,
    handle: &RigIkHandle,
) -> Result<(SolvedRotations, Vec<Vec3>)> {
    let chain = ik_chain(rig, handle.chain_root, handle.joint)?;
    let end = handle.joint;
    let target = vec3_from_array(handle.target_position_m);
    let mut world_positions: Vec<Vec3> = rig
        .joints
        .iter()
        .map(|joint| vec3_from_array(joint.rest_position_m))
        .collect();
    let mut world_quats = vec![IDENTITY; rig.joints.len()];
    let mut rotating_chain = vec![false; chain.len()];
    for &joint in &chain {
        if let Some(slot) = chain.iter().position(|&candidate| candidate == joint) {
            rotating_chain[slot] = true;
        }
    }
    let subtree = |rig: &RigData, root: usize| -> Vec<usize> {
        let mut result = Vec::new();
        for index in 0..rig.joints.len() {
            let mut cursor = Some(index);
            while let Some(candidate) = cursor {
                if candidate == root {
                    result.push(index);
                    break;
                }
                cursor = rig.joints[candidate].parent;
            }
        }
        result
    };
    let subtrees: Vec<Vec<usize>> = chain.iter().map(|&joint| subtree(rig, joint)).collect();
    for _ in 0..handle.iterations.max(1) {
        for slot in (0..chain.len().saturating_sub(0)).rev() {
            let joint = chain[slot];
            let pivot = world_positions[joint];
            let end_position = world_positions[end];
            let to_end = end_position - pivot;
            let to_target = target - pivot;
            if to_end.length_sq() <= 1e-12 || to_target.length_sq() <= 1e-12 {
                continue;
            }
            let axis = to_end.cross(to_target);
            let axis_len = axis.length();
            if axis_len <= 1e-12 {
                continue;
            }
            let angle = (to_end.dot(to_target) / (to_end.length() * to_target.length()))
                .clamp(-1.0, 1.0)
                .acos();
            let delta = quat_axis_angle(axis, angle);
            for &descendant in &subtrees[slot] {
                world_positions[descendant] =
                    pivot + quat_rotate(delta, world_positions[descendant] - pivot);
                world_quats[descendant] = quat_normalize(quat_mul(delta, world_quats[descendant]));
            }
        }
        let _ = &rotating_chain;
    }
    let mut out = Vec::with_capacity(chain.len());
    for &joint in &chain {
        let parent_world = rig.joints[joint]
            .parent
            .map(|parent| world_quats[parent])
            .unwrap_or(IDENTITY);
        let local = quat_normalize(quat_mul(quat_inverse(parent_world), world_quats[joint]));
        out.push((joint, local));
    }
    Ok((out, world_positions))
}

/// Solve one IK handle with cyclic coordinate descent on the rest pose. Returns the local
/// rotation quaternion for each joint in the chain, in parent-to-child order.
pub fn solve_ik_handle(rig: &RigData, handle: &RigIkHandle) -> Result<SolvedRotations> {
    Ok(solve_ik_handle_world(rig, handle)?.0)
}

/// Solve one IK handle and measure the end-effector error before and after the solve.
pub fn solve_ik_handle_report(
    rig: &RigData,
    handle_id: &str,
) -> Result<(SolvedRotations, IkSolveReport)> {
    let handle = rig
        .ik_handles
        .iter()
        .find(|handle| handle.id == handle_id)
        .cloned()
        .ok_or_else(|| MuslinError::Simulation(format!("rig IK handle '{handle_id}' not found")))?;
    let chain = ik_chain(rig, handle.chain_root, handle.joint)?;
    let target = vec3_from_array(handle.target_position_m);
    let rest_end = vec3_from_array(rig.joints[handle.joint].rest_position_m);
    let before_error_m = (rest_end - target).length();
    let (solved, world_positions) = solve_ik_handle_world(rig, &handle)?;
    let after_error_m = (world_positions[handle.joint] - target).length();
    let report = IkSolveReport {
        handle_id: handle.id.clone(),
        joint: rig.joints[handle.joint].name.clone(),
        chain_root: rig.joints[handle.chain_root].name.clone(),
        chain_joints: chain.len(),
        before_error_m,
        after_error_m,
        iterations: handle.iterations.max(1),
    };
    Ok((solved, report))
}

/// Solve an IK handle and write the solved rotations into a clip (or a new `ik` clip).
pub fn apply_ik_handle(
    rig: &mut RigData,
    handle_id: &str,
    clip_name: Option<&str>,
) -> Result<String> {
    Ok(apply_ik_handle_report(rig, handle_id, clip_name)?.0)
}

/// Solve an IK handle, write the solved rotations into a clip, and return the clip name with
/// the measured before/after end-effector error.
pub fn apply_ik_handle_report(
    rig: &mut RigData,
    handle_id: &str,
    clip_name: Option<&str>,
) -> Result<(String, IkSolveReport)> {
    let (solved, report) = solve_ik_handle_report(rig, handle_id)?;
    let name = clip_name
        .map(str::to_owned)
        .or_else(|| rig.clips.first().map(|clip| clip.name.clone()))
        .unwrap_or_else(|| "ik".to_owned());
    let clip_index = if let Some(index) = rig.clips.iter().position(|clip| clip.name == name) {
        index
    } else {
        rig.clips.push(RigClip {
            name: name.clone(),
            times_s: vec![0.0, 0.5],
            tracks: Vec::new(),
            easings: Vec::new(),
        });
        rig.clips.len() - 1
    };
    let key_count = rig.clips[clip_index].times_s.len();
    for (joint, rotation) in solved {
        let track = if let Some(track) = rig.clips[clip_index]
            .tracks
            .iter_mut()
            .find(|track| track.joint == joint)
        {
            track
        } else {
            rig.clips[clip_index].tracks.push(RigTrack {
                joint,
                rotations: vec![IDENTITY; key_count],
                translations: Vec::new(),
            });
            rig.clips[clip_index].tracks.last_mut().unwrap()
        };
        track.rotations = vec![rotation; key_count];
    }
    Ok((name, report))
}

/// Lower X limit of an IK handle target drag, in metres (same as the browser IK pad clamp).
pub const IK_TARGET_X_MIN_M: f64 = -0.6;
/// Upper X limit of an IK handle target drag, in metres (same as the browser IK pad clamp).
pub const IK_TARGET_X_MAX_M: f64 = 0.6;
/// Lower Y limit of an IK handle target drag, in metres (same as the browser IK pad clamp).
pub const IK_TARGET_Y_MIN_M: f64 = 0.0;
/// Upper Y limit of an IK handle target drag, in metres (same as the browser IK pad clamp).
///
/// The browser pad and the desktop 3D drag both move 0.001 m per screen pixel: right is +X,
/// up is +Y, Z stays unchanged, the target is clamped to X in [-0.6, 0.6] m and Y in
/// [0, 1.8] m, and the dragged X and Y are rounded to 4 decimals.
pub const IK_TARGET_Y_MAX_M: f64 = 1.8;
/// Metres of target movement per screen pixel of a pointer drag (same as the browser IK pad).
pub const IK_TARGET_DRAG_M_PER_PX: f64 = 0.001;
/// Default CCD iteration count for an IK handle (same as [`default_ik_iterations`]).
pub const IK_DEFAULT_ITERATIONS: u32 = 16;

fn round_4(value: f64) -> f64 {
    (value * 10_000.0).round() / 10_000.0
}

/// Map a pointer drag (pixels, screen axes: +x right, +y down) onto an IK handle target.
///
/// This is the exact mapping the browser IK pad uses (web/src/app.js `clampTarget` and the
/// `endPad` rounding): X moves right, Y moves up, Z is kept, X is clamped to
/// [IK_TARGET_X_MIN_M, IK_TARGET_X_MAX_M], Y to [IK_TARGET_Y_MIN_M, IK_TARGET_Y_MAX_M], and
/// the dragged X and Y are rounded to 4 decimals. The desktop 3D IK target drag calls this
/// same function, so the same pointer delta gives the same target on both clients.
pub fn drag_ik_target(start_target_m: [f64; 3], dx_px: f64, dy_px: f64) -> [f64; 3] {
    let x = (start_target_m[0] + dx_px * IK_TARGET_DRAG_M_PER_PX)
        .clamp(IK_TARGET_X_MIN_M, IK_TARGET_X_MAX_M);
    let y = (start_target_m[1] - dy_px * IK_TARGET_DRAG_M_PER_PX)
        .clamp(IK_TARGET_Y_MIN_M, IK_TARGET_Y_MAX_M);
    [round_4(x), round_4(y), start_target_m[2]]
}

/// One live IK target drag frame: move the handle target from its pointer-down target by the
/// screen delta through [`drag_ik_target`], store the new target on the handle, solve the
/// handle with its own iteration count (16 for a new handle) and return the measured report
/// and the stored target. The chain root and joint are unchanged, so the desktop drag and the
/// browser IK pad produce the same handle target and the same solve for the same delta.
pub fn drag_ik_target_step(
    rig: &mut RigData,
    handle_id: &str,
    start_target_m: [f64; 3],
    dx_px: f64,
    dy_px: f64,
) -> Result<(IkSolveReport, [f64; 3])> {
    let target = drag_ik_target(start_target_m, dx_px, dy_px);
    update_ik_handle(rig, handle_id, Some(target), None)?;
    let (_solved, report) = solve_ik_handle_report(rig, handle_id)?;
    Ok((report, target))
}

/// Retarget a clip from one rig to another by matching joint names. Rotations are copied and
/// root translations are scaled by the height ratio of the two rigs. Returns the new clip.
pub fn retarget_clip(
    source: &RigData,
    clip_name: &str,
    target: &mut RigData,
    new_name: Option<&str>,
) -> Result<RigClip> {
    let clip = source
        .clips
        .iter()
        .find(|clip| clip.name == clip_name)
        .ok_or_else(|| MuslinError::Simulation(format!("rig clip '{clip_name}' not found")))?;
    let height = |rig: &RigData| -> f64 {
        let min = rig
            .joints
            .iter()
            .map(|joint| joint.rest_position_m[1])
            .fold(f64::INFINITY, f64::min);
        let max = rig
            .joints
            .iter()
            .map(|joint| joint.rest_position_m[1])
            .fold(f64::NEG_INFINITY, f64::max);
        (max - min).max(0.05)
    };
    let scale = height(target) / height(source);
    let mut tracks = Vec::new();
    for source_track in &clip.tracks {
        let Some(source_joint) = source.joints.get(source_track.joint) else {
            continue;
        };
        let Some(target_joint) = target
            .joints
            .iter()
            .position(|joint| joint.name == source_joint.name)
        else {
            continue;
        };
        let mut track = RigTrack {
            joint: target_joint,
            rotations: source_track.rotations.clone(),
            translations: Vec::new(),
        };
        if !source_track.translations.is_empty() {
            let target_base = target.joints[target_joint].local_translation_m;
            let source_base = source.joints[source_track.joint].local_translation_m;
            track.translations = source_track
                .translations
                .iter()
                .map(|t| {
                    [
                        target_base[0] + (t[0] - source_base[0]) * scale,
                        target_base[1] + (t[1] - source_base[1]) * scale,
                        target_base[2] + (t[2] - source_base[2]) * scale,
                    ]
                })
                .collect();
        }
        tracks.push(track);
    }
    if tracks.is_empty() {
        return Err(MuslinError::Simulation(format!(
            "retargeting clip '{clip_name}' found no matching joints"
        )));
    }
    let name = new_name.unwrap_or(clip_name).to_owned();
    let retargeted = RigClip {
        name: name.clone(),
        times_s: clip.times_s.clone(),
        tracks,
        easings: clip.easings.clone(),
    };
    if let Some(existing) = target.clips.iter_mut().find(|clip| clip.name == name) {
        *existing = retargeted.clone();
    } else {
        target.clips.push(retargeted.clone());
    }
    Ok(retargeted)
}

/// Set the bind pose (rest world position) of a joint. Child local translations are
/// recomputed. This is the same edit as [`move_joint`], named for bind-pose authoring.
pub fn set_bind_pose_joint(rig: &mut RigData, joint: &str, position_m: [f64; 3]) -> Result<()> {
    move_joint(rig, joint, position_m)
}

/// Create a new authored clip with the given key times, or replace an existing clip with the
/// same name. Times must be finite, non-negative and not empty; each track starts with identity
/// rotations and no translations.
pub fn create_clip(rig: &mut RigData, name: &str, times_s: &[f64]) -> Result<usize> {
    let name = name.trim();
    if name.is_empty() {
        return Err(MuslinError::Simulation(
            "rig clip name must not be empty".to_owned(),
        ));
    }
    if times_s.is_empty() {
        return Err(MuslinError::Simulation(
            "rig clip needs at least one key time".to_owned(),
        ));
    }
    if times_s
        .iter()
        .any(|t| !t.is_finite() || *t < 0.0 || *t > 600.0)
    {
        return Err(MuslinError::Simulation(
            "rig clip key times must be finite and in 0..=600 seconds".to_owned(),
        ));
    }
    let clip = RigClip {
        name: name.to_owned(),
        times_s: times_s.to_vec(),
        tracks: Vec::new(),
        easings: Vec::new(),
    };
    if let Some(existing) = rig.clips.iter_mut().find(|clip| clip.name == name) {
        *existing = clip;
    } else {
        rig.clips.push(clip);
    }
    Ok(rig.clips.iter().position(|clip| clip.name == name).unwrap())
}

/// Author one joint key in a clip. Missing clips and tracks are created. The rotation is a
/// `[x, y, z, w]` quaternion and must be finite with a non-zero length; it is normalized.
/// An optional local translation places the joint at that key (for root motion or limb keys).
/// Key times are kept sorted, and every track keeps one rotation (and optional translation)
/// per clip time.
pub fn set_clip_key(
    rig: &mut RigData,
    clip_name: &str,
    joint: &str,
    time_s: f64,
    rotation: [f64; 4],
    translation: Option<[f64; 3]>,
) -> Result<String> {
    let clip_name = clip_name.trim();
    if clip_name.is_empty() {
        return Err(MuslinError::Simulation(
            "rig clip name must not be empty".to_owned(),
        ));
    }
    if !time_s.is_finite() || time_s < 0.0 || time_s > 600.0 {
        return Err(MuslinError::Simulation(
            "rig clip key time must be finite and in 0..=600 seconds".to_owned(),
        ));
    }
    if rotation.iter().any(|v| !v.is_finite()) {
        return Err(MuslinError::Simulation(
            "rig key rotation must be finite".to_owned(),
        ));
    }
    let norm = rotation.iter().map(|v| v * v).sum::<f64>().sqrt();
    if norm <= 1e-12 {
        return Err(MuslinError::Simulation(
            "rig key rotation quaternion must not be zero".to_owned(),
        ));
    }
    let rotation = [
        rotation[0] / norm,
        rotation[1] / norm,
        rotation[2] / norm,
        rotation[3] / norm,
    ];
    if let Some(t) = translation {
        if t.iter().any(|v| !v.is_finite()) {
            return Err(MuslinError::Simulation(
                "rig key translation must be finite".to_owned(),
            ));
        }
    }
    let joint_index = joint_index(rig, joint)?;
    if !rig.clips.iter().any(|clip| clip.name == clip_name) {
        create_clip(rig, clip_name, &[time_s])?;
    }
    let clip = rig
        .clips
        .iter_mut()
        .find(|clip| clip.name == clip_name)
        .expect("clip just created");
    let time_index = if let Some(index) = clip
        .times_s
        .iter()
        .position(|existing| (*existing - time_s).abs() <= 1e-9)
    {
        index
    } else {
        clip.times_s.push(time_s);
        let mut order: Vec<usize> = (0..clip.times_s.len()).collect();
        order.sort_by(|&a, &b| clip.times_s[a].partial_cmp(&clip.times_s[b]).unwrap());
        let old_times = clip.times_s.clone();
        for (new_index, &old_index) in order.iter().enumerate() {
            clip.times_s[new_index] = old_times[old_index];
        }
        let mut new_tracks = Vec::with_capacity(clip.tracks.len());
        for mut track in clip.tracks.drain(..) {
            let old_rotations = std::mem::take(&mut track.rotations);
            let old_translations = std::mem::take(&mut track.translations);
            let mut rotations = vec![IDENTITY; order.len()];
            let mut translations = if old_translations.is_empty() {
                Vec::new()
            } else {
                vec![rig.joints[track.joint].local_translation_m; order.len()]
            };
            for (new_index, &old_index) in order.iter().enumerate() {
                if old_index < old_rotations.len() {
                    rotations[new_index] = old_rotations[old_index];
                }
                if !translations.is_empty() && old_index < old_translations.len() {
                    translations[new_index] = old_translations[old_index];
                }
            }
            track.rotations = rotations;
            track.translations = translations;
            new_tracks.push(track);
        }
        clip.tracks = new_tracks;
        order
            .iter()
            .position(|&old_index| old_index == old_times.len() - 1)
            .unwrap_or(0)
    };
    let key_count = clip.times_s.len();
    let local = rig.joints[joint_index].local_translation_m;
    let track_index = if let Some(index) = clip
        .tracks
        .iter()
        .position(|track| track.joint == joint_index)
    {
        index
    } else {
        clip.tracks.push(RigTrack {
            joint: joint_index,
            rotations: vec![IDENTITY; key_count],
            translations: Vec::new(),
        });
        clip.tracks.len() - 1
    };
    let track = &mut clip.tracks[track_index];
    if track.rotations.len() != key_count {
        track.rotations.resize(key_count, IDENTITY);
    }
    track.rotations[time_index] = rotation;
    if let Some(t) = translation {
        if track.translations.len() != key_count {
            track.translations.resize(key_count, local);
        }
        track.translations[time_index] = t;
    } else if !track.translations.is_empty() && track.translations.len() != key_count {
        track.translations.resize(key_count, local);
    }
    Ok(clip_name.to_owned())
}

/// Delete a clip by name. The last clip can be deleted; a rig may have no clips.
pub fn delete_clip(rig: &mut RigData, name: &str) -> Result<()> {
    let before = rig.clips.len();
    rig.clips.retain(|clip| clip.name != name);
    if rig.clips.len() == before {
        return Err(MuslinError::Simulation(format!(
            "rig clip '{name}' not found"
        )));
    }
    Ok(())
}

/// Delete one key time from a clip. The time is removed from `times_s`, every track's
/// rotations and translations, and the easing list; at least two keys must remain.
/// Returns the removed key index.
pub fn delete_clip_key(rig: &mut RigData, clip_name: &str, time_s: f64) -> Result<usize> {
    let clip = rig
        .clips
        .iter_mut()
        .find(|clip| clip.name == clip_name)
        .ok_or_else(|| MuslinError::Simulation(format!("rig clip '{clip_name}' not found")))?;
    if clip.times_s.len() <= 2 {
        return Err(MuslinError::Simulation(format!(
            "rig clip '{clip_name}' needs at least two keys; cannot delete the last remaining key"
        )));
    }
    let index = clip
        .times_s
        .iter()
        .position(|existing| (*existing - time_s).abs() <= 1e-9)
        .ok_or_else(|| {
            MuslinError::Simulation(format!(
                "rig clip '{clip_name}' has no key at {time_s:.3} s"
            ))
        })?;
    clip.times_s.remove(index);
    for track in &mut clip.tracks {
        if index < track.rotations.len() {
            track.rotations.remove(index);
        }
        if !track.translations.is_empty() && index < track.translations.len() {
            track.translations.remove(index);
        }
    }
    if !clip.easings.is_empty() && index < clip.easings.len() {
        clip.easings.remove(index);
    }
    Ok(index)
}

/// Set the easing of the segment that starts at key time `time_s` in a clip. Missing easing
/// entries default to linear; the list is kept at one entry per key time. Returns the key
/// index.
pub fn set_clip_easing(
    rig: &mut RigData,
    clip_name: &str,
    time_s: f64,
    easing: ClipEasing,
) -> Result<usize> {
    let clip = rig
        .clips
        .iter_mut()
        .find(|clip| clip.name == clip_name)
        .ok_or_else(|| MuslinError::Simulation(format!("rig clip '{clip_name}' not found")))?;
    let index = clip
        .times_s
        .iter()
        .position(|existing| (*existing - time_s).abs() <= 1e-9)
        .ok_or_else(|| {
            MuslinError::Simulation(format!(
                "rig clip '{clip_name}' has no key at {time_s:.3} s"
            ))
        })?;
    if clip.easings.len() != clip.times_s.len() {
        clip.easings.resize(clip.times_s.len(), ClipEasing::Linear);
    }
    clip.easings[index] = easing;
    Ok(index)
}

/// Expand eased clip segments into dense key samples for export. Linear clips are returned
/// unchanged; step segments keep the first value until just before the next key; eased
/// segments get eight samples with quaternion slerp and translation lerp. The result has
/// linear interpolation semantics and no easing list, so glTF linear samplers reproduce it.
pub fn bake_clip_for_export(clip: &RigClip) -> RigClip {
    let segment_count = clip.times_s.len().saturating_sub(1);
    let needs_bake = (0..segment_count).any(|i| clip.easing_for_segment(i) != ClipEasing::Linear);
    if !needs_bake || clip.times_s.len() < 2 {
        return clip.clone();
    }
    let mut samples: Vec<(f64, usize, f64)> = vec![(clip.times_s[0], 0, 0.0)];
    for i in 0..segment_count {
        let t0 = clip.times_s[i];
        let t1 = clip.times_s[i + 1];
        let duration = t1 - t0;
        if duration.is_nan() || duration <= 0.0 {
            continue;
        }
        let easing = clip.easing_for_segment(i);
        match easing {
            ClipEasing::Linear => samples.push((t1, i, 1.0)),
            ClipEasing::Step => {
                let hold = t1 - (duration * 1e-4).max(1e-6);
                if hold > t0 {
                    samples.push((hold, i, 0.0));
                }
                samples.push((t1, i, 1.0));
            }
            _ => {
                let steps = 8usize;
                for k in 1..steps {
                    let u = k as f64 / steps as f64;
                    samples.push((t0 + duration * u, i, easing.apply(u)));
                }
                samples.push((t1, i, 1.0));
            }
        }
    }
    let mut times: Vec<f64> = Vec::with_capacity(samples.len());
    let mut kept: Vec<(usize, f64)> = Vec::with_capacity(samples.len());
    for (time, segment, alpha) in samples {
        if let Some(&last) = times.last() {
            if time <= last + 1e-9 {
                continue;
            }
        }
        times.push(time);
        kept.push((segment, alpha));
    }
    let mut tracks = Vec::with_capacity(clip.tracks.len());
    for track in &clip.tracks {
        let mut rotations = Vec::with_capacity(times.len());
        let has_translations = !track.translations.is_empty();
        let mut translations = if has_translations {
            Vec::with_capacity(times.len())
        } else {
            Vec::new()
        };
        for &(segment, alpha) in &kept {
            let i = segment.min(clip.times_s.len().saturating_sub(2));
            let j = (i + 1).min(track.rotations.len().saturating_sub(1));
            let a = *track.rotations.get(i).unwrap_or(&IDENTITY);
            let b = *track.rotations.get(j).unwrap_or(&IDENTITY);
            let q = if (alpha - 1.0).abs() < 1e-12 {
                b
            } else if alpha.abs() < 1e-12 {
                a
            } else {
                quat_slerp(a, b, alpha)
            };
            rotations.push(q);
            if has_translations {
                let ta = *track.translations.get(i).unwrap_or(&[0.0, 0.0, 0.0]);
                let tb = *track.translations.get(j).unwrap_or(&ta);
                translations.push([
                    ta[0] + (tb[0] - ta[0]) * alpha,
                    ta[1] + (tb[1] - ta[1]) * alpha,
                    ta[2] + (tb[2] - ta[2]) * alpha,
                ]);
            }
        }
        tracks.push(RigTrack {
            joint: track.joint,
            rotations,
            translations,
        });
    }
    RigClip {
        name: clip.name.clone(),
        times_s: times,
        tracks,
        easings: Vec::new(),
    }
}

/// Build a second rig with the same joint names as `rig` but shorter proportions (92% height,
/// 94% width/depth) around the lowest joint. Used by desktop and browser clip retargeting.
pub fn second_rig(rig: &RigData) -> RigData {
    let mut source = rig.clone();
    source.ik_handles.clear();
    source.secondary_rig = None;
    let pivot_y = rig
        .joints
        .iter()
        .map(|joint| joint.rest_position_m[1])
        .fold(f64::INFINITY, f64::min);
    for joint in &mut source.joints {
        joint.rest_position_m[1] = pivot_y + (joint.rest_position_m[1] - pivot_y) * 0.92;
        joint.rest_position_m[0] *= 0.94;
        joint.rest_position_m[2] *= 0.94;
    }
    for index in 0..source.joints.len() {
        let world = source.joints[index].rest_position_m;
        let local = match source.joints[index].parent {
            Some(parent) => {
                let p = source.joints[parent].rest_position_m;
                [world[0] - p[0], world[1] - p[1], world[2] - p[2]]
            }
            None => world,
        };
        source.joints[index].local_translation_m = local;
    }
    source
}

/// Rename a clip. Names must be non-empty and unique in the rig.
pub fn rename_clip(rig: &mut RigData, old_name: &str, new_name: &str) -> Result<()> {
    let new_name = new_name.trim();
    if new_name.is_empty() {
        return Err(MuslinError::Simulation(
            "rig clip name must not be empty".to_owned(),
        ));
    }
    if rig
        .clips
        .iter()
        .any(|clip| clip.name == new_name && clip.name != old_name)
    {
        return Err(MuslinError::Simulation(format!(
            "rig clip '{new_name}' already exists"
        )));
    }
    let clip = rig
        .clips
        .iter_mut()
        .find(|clip| clip.name == old_name)
        .ok_or_else(|| MuslinError::Simulation(format!("rig clip '{old_name}' not found")))?;
    clip.name = new_name.to_owned();
    Ok(())
}
