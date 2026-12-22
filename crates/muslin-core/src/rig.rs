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
    let mut vertex_joints = Vec::with_capacity(result.positions_m.len());
    let mut vertex_weights = Vec::with_capacity(result.positions_m.len());
    for p in &result.positions_m {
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
            },
            RigClip {
                name: "turn".to_owned(),
                times_s: times,
                tracks: turn_tracks,
            },
        ],
        source_frame_count: result.frames.len(),
    }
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
        Ok(())
    }
}

/// Joint rest world position as a [`Vec3`].
pub fn joint_world(joint: &RigJoint) -> Vec3 {
    Vec3::new(
        joint.rest_position_m[0],
        joint.rest_position_m[1],
        joint.rest_position_m[2],
    )
}
