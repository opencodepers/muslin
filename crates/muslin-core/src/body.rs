//! Avatar import and collision for OBJ and glTF/GLB body meshes.
//!
//! Imported avatars are normalized to a target standing height, centred on X/Z, and placed with
//! the feet on the ground plane. Triangle collision uses a bounding-volume hierarchy with
//! angle-weighted pseudo-normals for inside/outside tests, so cloth particles are pushed to the
//! body surface plus a small margin.
//!
//! glTF import reads triangle meshes (`POSITION`, indices, optional `JOINTS_0`/`WEIGHTS_0`),
//! node hierarchies, skin data (`inverseBindMatrices`), and one animation clip with node
//! translation/rotation/scale channels (`STEP`, `LINEAR`, and `CUBICSPLINE`). Skinning is linear
//! blend skinning on the CPU. Morph targets and texture/material import are not implemented.

use crate::error::{MuslinError, Result};
use crate::math::Vec3;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::fs;
use std::path::Path;

/// Normalized height used when no explicit target height is given.
pub const DEFAULT_AVATAR_HEIGHT_M: f64 = 1.78;

/// A triangle-mesh avatar imported from OBJ, glTF, or GLB.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ImportedAvatar {
    /// Display name (usually the file stem).
    pub name: String,
    /// Source format: `obj`, `gltf`, or `glb`.
    pub source_format: String,
    /// Rest/static mesh vertices in metres, normalized to the target height.
    pub vertices_m: Vec<Vec3>,
    /// Triangle vertex indices.
    pub triangles: Vec<[u32; 3]>,
    /// Optional animation clip and rig that poses the mesh over time.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub animation: Option<AvatarAnimation>,
}

/// Rig, skin, and one node-animation clip for a glTF avatar.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AvatarAnimation {
    /// Clip name.
    pub name: String,
    /// Clip duration in seconds.
    pub duration_s: f64,
    /// Node hierarchy and rest transforms.
    pub nodes: Vec<AvatarNode>,
    /// Root node indices.
    pub roots: Vec<usize>,
    /// Skin data when the mesh is skinned.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub skin: Option<AvatarSkin>,
    /// Node index of the mesh node when the mesh is not skinned.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mesh_node: Option<usize>,
    /// Animated node channels.
    pub channels: Vec<AvatarChannel>,
    /// Raw bind-pose vertices used for skinning or node transforms before normalization.
    #[serde(default)]
    pub rest_vertices_m: Vec<Vec3>,
    /// Uniform scale applied after posing.
    pub normalization_scale: f64,
    /// Translation applied after posing.
    pub normalization_offset: Vec3,
}

/// One node in the imported glTF hierarchy.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AvatarNode {
    /// Node name.
    pub name: String,
    /// Local translation.
    pub translation: [f64; 3],
    /// Local rotation quaternion `[x, y, z, w]`.
    pub rotation: [f64; 4],
    /// Local scale.
    pub scale: [f64; 3],
    /// Child node indices.
    pub children: Vec<usize>,
    /// Optional local matrix in row-major order; used instead of TRS when present.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub matrix: Option<[f64; 16]>,
}

/// Skin binding data.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AvatarSkin {
    /// Joint node indices, in skin-joint order.
    pub joints: Vec<usize>,
    /// Inverse bind matrices in row-major order, one per joint.
    pub inverse_bind: Vec<[f64; 16]>,
    /// Up to four joint indices per vertex.
    pub joint_indices: Vec<[u16; 4]>,
    /// Up to four weights per vertex.
    pub weights: Vec<[f32; 4]>,
}

/// Animated property channel.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AvatarChannel {
    /// Target node index.
    pub node: usize,
    /// Animated path.
    pub path: AvatarPath,
    /// Key times in seconds.
    pub times_s: Vec<f64>,
    /// Key values (`[x, y, z, 0]` for translation and scale, `[x, y, z, w]` for rotation).
    /// Cubic spline channels store `[in_tangent, value, out_tangent]` per key.
    pub values: Vec<[f64; 4]>,
    /// Interpolation mode.
    pub interpolation: AvatarInterpolation,
}

/// Animatable node paths.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AvatarPath {
    /// Translation.
    Translation,
    /// Rotation quaternion.
    Rotation,
    /// Scale.
    Scale,
}

/// Keyframe interpolation.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AvatarInterpolation {
    /// Hold the previous key.
    Step,
    /// Linear or spherical linear interpolation.
    Linear,
    /// Cubic Hermite spline.
    CubicSpline,
}

impl ImportedAvatar {
    /// Validate counts, indices, and finite coordinates.
    pub fn validate(&self) -> Result<()> {
        if self.vertices_m.is_empty() || self.triangles.is_empty() {
            return Err(MuslinError::Simulation(
                "imported avatar has no geometry".to_owned(),
            ));
        }
        if self.vertices_m.iter().any(|p| !p.is_finite()) {
            return Err(MuslinError::Simulation(
                "imported avatar contains a non-finite vertex".to_owned(),
            ));
        }
        let count = self.vertices_m.len();
        for triangle in &self.triangles {
            if triangle.iter().any(|&i| i as usize >= count) {
                return Err(MuslinError::Simulation(
                    "imported avatar triangle references an out-of-range vertex".to_owned(),
                ));
            }
        }
        if let Some(animation) = &self.animation {
            animation.validate(count)?;
        }
        Ok(())
    }

    /// True when the avatar carries an animation clip.
    pub fn is_animated(&self) -> bool {
        self.animation.is_some()
    }

    /// Animation clip name, when present.
    pub fn animation_name(&self) -> Option<&str> {
        self.animation
            .as_ref()
            .map(|animation| animation.name.as_str())
    }

    /// Clip duration in seconds, or zero for a static mesh.
    pub fn duration_s(&self) -> f64 {
        self.animation
            .as_ref()
            .map(|animation| animation.duration_s)
            .unwrap_or(0.0)
    }

    /// Vertex positions at `time_s` seconds, with skinning and clip evaluation applied.
    pub fn posed_vertices_at(&self, time_s: f64) -> Result<Vec<Vec3>> {
        let Some(animation) = &self.animation else {
            return Ok(self.vertices_m.clone());
        };
        animation.posed_vertices(time_s, self.vertices_m.len())
    }

    /// A static copy of this avatar posed at `time_s` seconds (animation removed).
    pub fn posed_at(&self, time_s: f64) -> ImportedAvatar {
        let mut posed = self.clone();
        if let Ok(vertices) = self.posed_vertices_at(time_s) {
            posed.vertices_m = vertices;
        }
        posed.animation = None;
        posed
    }

    /// Build a triangle collider for the given (already posed) vertex positions.
    pub fn collider(&self) -> Result<AvatarCollider> {
        AvatarCollider::build(&self.vertices_m, &self.triangles)
    }

    /// Build a triangle collider from explicit posed vertex positions.
    pub fn collider_at(&self, vertices: &[Vec3]) -> Result<AvatarCollider> {
        if vertices.len() != self.vertices_m.len() {
            return Err(MuslinError::Simulation(
                "posed avatar vertex count does not match the mesh".to_owned(),
            ));
        }
        AvatarCollider::build(vertices, &self.triangles)
    }
}

impl AvatarAnimation {
    fn validate(&self, vertex_count: usize) -> Result<()> {
        if self.nodes.is_empty() {
            return Err(MuslinError::Simulation(
                "avatar animation has no nodes".to_owned(),
            ));
        }
        let node_count = self.nodes.len();
        for node in &self.nodes {
            if node.children.iter().any(|&child| child >= node_count) {
                return Err(MuslinError::Simulation(
                    "avatar node references an out-of-range child".to_owned(),
                ));
            }
        }
        if self.roots.iter().any(|&root| root >= node_count) {
            return Err(MuslinError::Simulation(
                "avatar animation references an out-of-range root node".to_owned(),
            ));
        }
        if let Some(skin) = &self.skin {
            if skin.joints.len() != skin.inverse_bind.len() {
                return Err(MuslinError::Simulation(
                    "avatar skin joints and inverse bind matrices differ in length".to_owned(),
                ));
            }
            if skin.joints.iter().any(|&joint| joint >= node_count) {
                return Err(MuslinError::Simulation(
                    "avatar skin references an out-of-range joint node".to_owned(),
                ));
            }
            if skin.joint_indices.len() != vertex_count || skin.weights.len() != vertex_count {
                return Err(MuslinError::Simulation(
                    "avatar skin vertex attributes do not match the mesh".to_owned(),
                ));
            }
            if skin
                .joint_indices
                .iter()
                .any(|row| row.iter().any(|&j| j as usize >= skin.joints.len()))
            {
                return Err(MuslinError::Simulation(
                    "avatar skin vertex references a joint outside the skin".to_owned(),
                ));
            }
        }
        for channel in &self.channels {
            if channel.node >= node_count {
                return Err(MuslinError::Simulation(
                    "avatar channel targets an out-of-range node".to_owned(),
                ));
            }
            let expected = match channel.interpolation {
                AvatarInterpolation::CubicSpline => channel.times_s.len() * 3,
                _ => channel.times_s.len(),
            };
            if channel.times_s.is_empty() || channel.values.len() != expected {
                return Err(MuslinError::Simulation(
                    "avatar channel key times and values differ in length".to_owned(),
                ));
            }
            if channel
                .times_s
                .windows(2)
                .any(|pair| pair[0] > pair[1] || !pair[0].is_finite() || !pair[1].is_finite())
            {
                return Err(MuslinError::Simulation(
                    "avatar channel key times must be finite and sorted".to_owned(),
                ));
            }
            if channel
                .values
                .iter()
                .any(|value| value.iter().any(|v| !v.is_finite()))
            {
                return Err(MuslinError::Simulation(
                    "avatar channel contains a non-finite value".to_owned(),
                ));
            }
        }
        if !self.normalization_scale.is_finite() || self.normalization_scale <= 0.0 {
            return Err(MuslinError::Simulation(
                "avatar normalization scale must be positive".to_owned(),
            ));
        }
        Ok(())
    }

    fn posed_vertices(&self, time_s: f64, vertex_count: usize) -> Result<Vec<Vec3>> {
        let node_count = self.nodes.len();
        let mut trs: Vec<([f64; 3], [f64; 4], [f64; 3])> = self
            .nodes
            .iter()
            .map(|node| (node.translation, normalize_quat(node.rotation), node.scale))
            .collect();
        let mut animated = vec![false; node_count];
        for channel in &self.channels {
            if channel.node >= node_count {
                continue;
            }
            let value = channel.sample(time_s);
            let slot = &mut trs[channel.node];
            match channel.path {
                AvatarPath::Translation => slot.0 = [value[0], value[1], value[2]],
                AvatarPath::Rotation => {
                    slot.1 = normalize_quat([value[0], value[1], value[2], value[3]])
                }
                AvatarPath::Scale => slot.2 = [value[0], value[1], value[2]],
            }
            animated[channel.node] = true;
        }
        let mut locals = Vec::with_capacity(node_count);
        for (index, node) in self.nodes.iter().enumerate() {
            locals.push(if animated[index] || node.matrix.is_none() {
                let (t, q, s) = trs[index];
                trs_matrix(t, q, s)
            } else {
                mat_from_array(node.matrix.unwrap_or(IDENTITY_FLAT))
            });
        }
        let worlds = self.world_matrices(&locals);
        let raw = &self.rest_vertices_m;
        if raw.len() != vertex_count {
            return Err(MuslinError::Simulation(
                "avatar rest vertices do not match the mesh".to_owned(),
            ));
        }
        let mut out = Vec::with_capacity(vertex_count);
        if let Some(skin) = &self.skin {
            let joint_matrices: Vec<Mat4> = skin
                .joints
                .iter()
                .enumerate()
                .map(|(slot, &joint)| {
                    let inverse = mat_from_array(
                        skin.inverse_bind
                            .get(slot)
                            .copied()
                            .unwrap_or(IDENTITY_FLAT),
                    );
                    multiply(worlds[joint], inverse)
                })
                .collect();
            if skin.joint_indices.len() != vertex_count || skin.weights.len() != vertex_count {
                return Err(MuslinError::Simulation(
                    "posed avatar skin attributes do not match the mesh".to_owned(),
                ));
            }
            for index in 0..vertex_count {
                let p = raw[index];
                let mut sum = Vec3::zero();
                let mut weight_total = 0.0;
                for corner in 0..4 {
                    let weight = skin.weights[index][corner] as f64;
                    if weight <= 0.0 {
                        continue;
                    }
                    let joint_slot = skin.joint_indices[index][corner] as usize;
                    if let Some(matrix) = joint_matrices.get(joint_slot) {
                        sum += transform_point(*matrix, p) * weight;
                        weight_total += weight;
                    }
                }
                let posed = if weight_total > 1e-9 {
                    sum * (1.0 / weight_total)
                } else {
                    p
                };
                out.push(posed * self.normalization_scale + self.normalization_offset);
            }
        } else {
            let matrix = self
                .mesh_node
                .and_then(|node| worlds.get(node).copied())
                .unwrap_or(IDENTITY);
            for p in raw.iter().take(vertex_count) {
                let posed = transform_point(matrix, *p);
                out.push(posed * self.normalization_scale + self.normalization_offset);
            }
        }
        Ok(out)
    }

    fn world_matrices(&self, locals: &[Mat4]) -> Vec<Mat4> {
        let mut worlds = vec![IDENTITY; locals.len()];
        let mut stack: Vec<(usize, Mat4)> =
            self.roots.iter().map(|&root| (root, IDENTITY)).collect();
        let mut visited = vec![false; locals.len()];
        while let Some((node, parent)) = stack.pop() {
            if node >= locals.len() || visited[node] {
                continue;
            }
            visited[node] = true;
            let world = multiply(parent, locals[node]);
            worlds[node] = world;
            for &child in self.nodes[node].children.iter().rev() {
                stack.push((child, world));
            }
        }
        worlds
    }
}

impl AvatarChannel {
    fn value_at(&self, key: usize) -> [f64; 4] {
        match self.interpolation {
            AvatarInterpolation::CubicSpline => self.values[key * 3 + 1],
            _ => self.values[key],
        }
    }

    fn sample(&self, time_s: f64) -> [f64; 4] {
        let count = self.times_s.len();
        if count == 0 {
            return [
                0.0,
                0.0,
                0.0,
                if self.path == AvatarPath::Rotation {
                    1.0
                } else {
                    0.0
                },
            ];
        }
        if count == 1 || time_s <= self.times_s[0] {
            return self.value_at(0);
        }
        if time_s >= self.times_s[count - 1] {
            return self.value_at(count - 1);
        }
        let mut index = 0usize;
        while index + 1 < count && self.times_s[index + 1] <= time_s {
            index += 1;
        }
        let next = (index + 1).min(count - 1);
        let t0 = self.times_s[index];
        let t1 = self.times_s[next];
        let dt = (t1 - t0).max(1e-12);
        let u = ((time_s - t0) / dt).clamp(0.0, 1.0);
        match self.interpolation {
            AvatarInterpolation::Step => self.value_at(index),
            AvatarInterpolation::Linear => {
                interpolate(self.path, self.value_at(index), self.value_at(next), u)
            }
            AvatarInterpolation::CubicSpline => {
                let p0 = self.values[index * 3 + 1];
                let m0 = self.values[index * 3 + 2];
                let p1 = self.values[next * 3 + 1];
                let m1 = self.values[next * 3];
                let u2 = u * u;
                let u3 = u2 * u;
                let h00 = 2.0 * u3 - 3.0 * u2 + 1.0;
                let h10 = u3 - 2.0 * u2 + u;
                let h01 = -2.0 * u3 + 3.0 * u2;
                let h11 = u3 - u2;
                let mut out = [0.0; 4];
                for (axis, cell) in out.iter_mut().enumerate() {
                    *cell =
                        h00 * p0[axis] + h10 * dt * m0[axis] + h01 * p1[axis] + h11 * dt * m1[axis];
                }
                if self.path == AvatarPath::Rotation {
                    normalize_quat(out)
                } else {
                    out
                }
            }
        }
    }
}

fn interpolate(path: AvatarPath, a: [f64; 4], b: [f64; 4], t: f64) -> [f64; 4] {
    if path == AvatarPath::Rotation {
        slerp(a, b, t)
    } else {
        [
            a[0] + (b[0] - a[0]) * t,
            a[1] + (b[1] - a[1]) * t,
            a[2] + (b[2] - a[2]) * t,
            a[3] + (b[3] - a[3]) * t,
        ]
    }
}

fn slerp(a: [f64; 4], b: [f64; 4], t: f64) -> [f64; 4] {
    let a = normalize_quat(a);
    let mut b = normalize_quat(b);
    let mut dot = a[0] * b[0] + a[1] * b[1] + a[2] * b[2] + a[3] * b[3];
    if dot < 0.0 {
        dot = -dot;
        b = [-b[0], -b[1], -b[2], -b[3]];
    }
    if dot > 0.9995 {
        return normalize_quat([
            a[0] + (b[0] - a[0]) * t,
            a[1] + (b[1] - a[1]) * t,
            a[2] + (b[2] - a[2]) * t,
            a[3] + (b[3] - a[3]) * t,
        ]);
    }
    let theta0 = dot.clamp(-1.0, 1.0).acos();
    let theta = theta0 * t;
    let sin0 = theta0.sin();
    let s0 = (theta0 - theta).cos() - dot * (theta.sin() / sin0);
    let s1 = theta.sin() / sin0;
    normalize_quat([
        a[0] * s0 + b[0] * s1,
        a[1] * s0 + b[1] * s1,
        a[2] * s0 + b[2] * s1,
        a[3] * s0 + b[3] * s1,
    ])
}

fn normalize_quat(q: [f64; 4]) -> [f64; 4] {
    let len = (q[0] * q[0] + q[1] * q[1] + q[2] * q[2] + q[3] * q[3]).sqrt();
    if len <= 1e-12 {
        [0.0, 0.0, 0.0, 1.0]
    } else {
        [q[0] / len, q[1] / len, q[2] / len, q[3] / len]
    }
}

/// Row-major 4x4 matrix helper.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Mat4([[f64; 4]; 4]);

const IDENTITY: Mat4 = Mat4([
    [1.0, 0.0, 0.0, 0.0],
    [0.0, 1.0, 0.0, 0.0],
    [0.0, 0.0, 1.0, 0.0],
    [0.0, 0.0, 0.0, 1.0],
]);

const IDENTITY_FLAT: [f64; 16] = [
    1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0,
];

fn mat_from_array(values: [f64; 16]) -> Mat4 {
    Mat4([
        [values[0], values[1], values[2], values[3]],
        [values[4], values[5], values[6], values[7]],
        [values[8], values[9], values[10], values[11]],
        [values[12], values[13], values[14], values[15]],
    ])
}

fn multiply(a: Mat4, b: Mat4) -> Mat4 {
    let mut out = [[0.0; 4]; 4];
    for (row, out_row) in out.iter_mut().enumerate() {
        for (col, cell) in out_row.iter_mut().enumerate() {
            *cell = (0..4).map(|k| a.0[row][k] * b.0[k][col]).sum();
        }
    }
    Mat4(out)
}

fn transform_point(m: Mat4, p: Vec3) -> Vec3 {
    Vec3::new(
        m.0[0][0] * p.x + m.0[0][1] * p.y + m.0[0][2] * p.z + m.0[0][3],
        m.0[1][0] * p.x + m.0[1][1] * p.y + m.0[1][2] * p.z + m.0[1][3],
        m.0[2][0] * p.x + m.0[2][1] * p.y + m.0[2][2] * p.z + m.0[2][3],
    )
}

fn translation_matrix(t: [f64; 3]) -> Mat4 {
    Mat4([
        [1.0, 0.0, 0.0, t[0]],
        [0.0, 1.0, 0.0, t[1]],
        [0.0, 0.0, 1.0, t[2]],
        [0.0, 0.0, 0.0, 1.0],
    ])
}

fn quaternion_scale_matrix(q: [f64; 4], s: [f64; 3]) -> Mat4 {
    let [x, y, z, w] = normalize_quat(q);
    let xx = x * x;
    let yy = y * y;
    let zz = z * z;
    let xy = x * y;
    let xz = x * z;
    let yz = y * z;
    let wx = w * x;
    let wy = w * y;
    let wz = w * z;
    Mat4([
        [
            (1.0 - 2.0 * (yy + zz)) * s[0],
            2.0 * (xy - wz) * s[1],
            2.0 * (xz + wy) * s[2],
            0.0,
        ],
        [
            2.0 * (xy + wz) * s[0],
            (1.0 - 2.0 * (xx + zz)) * s[1],
            2.0 * (yz - wx) * s[2],
            0.0,
        ],
        [
            2.0 * (xz - wy) * s[0],
            2.0 * (yz + wx) * s[1],
            (1.0 - 2.0 * (xx + yy)) * s[2],
            0.0,
        ],
        [0.0, 0.0, 0.0, 1.0],
    ])
}

fn trs_matrix(t: [f64; 3], q: [f64; 4], s: [f64; 3]) -> Mat4 {
    multiply(translation_matrix(t), quaternion_scale_matrix(q, s))
}

fn node_local_matrix(node: &AvatarNode) -> Mat4 {
    match node.matrix {
        Some(values) => mat_from_array(values),
        None => trs_matrix(node.translation, node.rotation, node.scale),
    }
}

/// Triangle-mesh collider for cloth-body collision. Build once per avatar pose.
#[derive(Clone, Debug)]
pub struct AvatarCollider {
    vertices: Vec<Vec3>,
    triangles: Vec<[u32; 3]>,
    face_normals: Vec<Vec3>,
    vertex_normals: Vec<Vec3>,
    indices: Vec<u32>,
    nodes: Vec<BvhNode>,
}

#[derive(Clone, Copy, Debug)]
struct BvhNode {
    min: Vec3,
    max: Vec3,
    left: i32,
    right: i32,
    start: u32,
    count: u32,
}

impl AvatarCollider {
    /// Build a BVH collider from triangle geometry.
    pub fn build(vertices: &[Vec3], triangles: &[[u32; 3]]) -> Result<Self> {
        if vertices.is_empty() || triangles.is_empty() {
            return Err(MuslinError::Simulation(
                "avatar collider needs at least one triangle".to_owned(),
            ));
        }
        let mut face_normals = vec![Vec3::zero(); triangles.len()];
        let mut vertex_normals = vec![Vec3::zero(); vertices.len()];
        for (index, tri) in triangles.iter().enumerate() {
            let [a, b, c] = [tri[0] as usize, tri[1] as usize, tri[2] as usize];
            if a >= vertices.len() || b >= vertices.len() || c >= vertices.len() {
                return Err(MuslinError::Simulation(
                    "avatar collider triangle is out of range".to_owned(),
                ));
            }
            let normal = (vertices[b] - vertices[a]).cross(vertices[c] - vertices[a]);
            face_normals[index] = normal;
            vertex_normals[a] += normal;
            vertex_normals[b] += normal;
            vertex_normals[c] += normal;
        }
        for index in 0..triangles.len() {
            let [a, b, c] = [
                triangles[index][0] as usize,
                triangles[index][1] as usize,
                triangles[index][2] as usize,
            ];
            let fallback = face_normals[index].normalize_or_zero();
            for v in [a, b, c] {
                if vertex_normals[v].length_sq() <= 1e-24 {
                    vertex_normals[v] = fallback;
                } else {
                    vertex_normals[v] = vertex_normals[v].normalize_or_zero();
                }
            }
            face_normals[index] = fallback;
        }
        let indices: Vec<u32> = (0..triangles.len() as u32).collect();
        let mut collider = Self {
            vertices: vertices.to_vec(),
            triangles: triangles.to_vec(),
            face_normals,
            vertex_normals,
            indices,
            nodes: Vec::new(),
        };
        let count = collider.indices.len();
        collider.build_node(0, count);
        Ok(collider)
    }

    fn triangle_bounds(&self, tri_index: u32) -> (Vec3, Vec3) {
        let tri = self.triangles[tri_index as usize];
        let a = self.vertices[tri[0] as usize];
        let b = self.vertices[tri[1] as usize];
        let c = self.vertices[tri[2] as usize];
        (
            Vec3::new(
                a.x.min(b.x).min(c.x),
                a.y.min(b.y).min(c.y),
                a.z.min(b.z).min(c.z),
            ),
            Vec3::new(
                a.x.max(b.x).max(c.x),
                a.y.max(b.y).max(c.y),
                a.z.max(b.z).max(c.z),
            ),
        )
    }

    fn build_node(&mut self, start: usize, count: usize) -> i32 {
        let mut min = Vec3::new(f64::INFINITY, f64::INFINITY, f64::INFINITY);
        let mut max = Vec3::new(f64::NEG_INFINITY, f64::NEG_INFINITY, f64::NEG_INFINITY);
        for &index in &self.indices[start..start + count] {
            let (lo, hi) = self.triangle_bounds(index);
            min = Vec3::new(min.x.min(lo.x), min.y.min(lo.y), min.z.min(lo.z));
            max = Vec3::new(max.x.max(hi.x), max.y.max(hi.y), max.z.max(hi.z));
        }
        let node_index = self.nodes.len() as i32;
        self.nodes.push(BvhNode {
            min,
            max,
            left: -1,
            right: -1,
            start: start as u32,
            count: count as u32,
        });
        if count <= 4 {
            return node_index;
        }
        let extent = Vec3::new(max.x - min.x, max.y - min.y, max.z - min.z);
        let axis = if extent.x >= extent.y && extent.x >= extent.z {
            0
        } else if extent.y >= extent.z {
            1
        } else {
            2
        };
        let centroid = |index: u32| -> f64 {
            let tri = self.triangles[index as usize];
            let a = self.vertices[tri[0] as usize];
            let b = self.vertices[tri[1] as usize];
            let c = self.vertices[tri[2] as usize];
            match axis {
                0 => (a.x + b.x + c.x) / 3.0,
                1 => (a.y + b.y + c.y) / 3.0,
                _ => (a.z + b.z + c.z) / 3.0,
            }
        };
        self.indices[start..start + count].sort_by(|&a, &b| {
            centroid(a)
                .partial_cmp(&centroid(b))
                .unwrap_or(std::cmp::Ordering::Equal)
                .then(a.cmp(&b))
        });
        let mid = start + count / 2;
        let left = self.build_node(start, mid - start);
        let right = self.build_node(mid, start + count - mid);
        self.nodes[node_index as usize].left = left;
        self.nodes[node_index as usize].right = right;
        self.nodes[node_index as usize].count = 0;
        node_index
    }

    /// Project `point` outside the body with at least `margin` metres clearance. Returns true
    /// when the point was moved.
    pub fn project_out(&self, point: &mut Vec3, margin: f64) -> bool {
        let margin = margin.max(0.0);
        if self.nodes.is_empty() {
            return false;
        }
        let mut best: Option<ClosestHit> = None;
        self.query(0, *point, &mut best);
        let Some(hit) = best else {
            return false;
        };
        let delta = *point - hit.closest;
        let signed = delta.dot(hit.pseudo_normal);
        if signed >= margin {
            return false;
        }
        *point = hit.closest + hit.pseudo_normal * margin;
        true
    }

    fn query(&self, node_index: i32, point: Vec3, best: &mut Option<ClosestHit>) {
        if node_index < 0 {
            return;
        }
        let best_dist = best
            .as_ref()
            .map(|hit| hit.dist_sq)
            .unwrap_or(f64::INFINITY);
        let node = self.nodes[node_index as usize];
        let dist_sq = aabb_distance_sq(point, node.min, node.max);
        if dist_sq >= best_dist {
            return;
        }
        if node.count > 0 {
            let end = (node.start + node.count) as usize;
            for &tri_index in &self.indices[node.start as usize..end] {
                let hit = self.closest_on_triangle(tri_index, point);
                let current = best.as_ref().map(|h| h.dist_sq).unwrap_or(f64::INFINITY);
                if hit.dist_sq < current {
                    *best = Some(hit);
                }
            }
            return;
        }
        let left = node.left;
        let right = node.right;
        let left_dist = if left >= 0 {
            let child = self.nodes[left as usize];
            aabb_distance_sq(point, child.min, child.max)
        } else {
            f64::INFINITY
        };
        let right_dist = if right >= 0 {
            let child = self.nodes[right as usize];
            aabb_distance_sq(point, child.min, child.max)
        } else {
            f64::INFINITY
        };
        let best_dist = best
            .as_ref()
            .map(|hit| hit.dist_sq)
            .unwrap_or(f64::INFINITY);
        if left_dist <= right_dist {
            if left_dist < best_dist {
                self.query(left, point, best);
            }
            let best_dist = best
                .as_ref()
                .map(|hit| hit.dist_sq)
                .unwrap_or(f64::INFINITY);
            if right_dist < best_dist {
                self.query(right, point, best);
            }
        } else {
            if right_dist < best_dist {
                self.query(right, point, best);
            }
            let best_dist = best
                .as_ref()
                .map(|hit| hit.dist_sq)
                .unwrap_or(f64::INFINITY);
            if left_dist < best_dist {
                self.query(left, point, best);
            }
        }
    }

    fn closest_on_triangle(&self, tri_index: u32, p: Vec3) -> ClosestHit {
        let tri = self.triangles[tri_index as usize];
        let ia = tri[0] as usize;
        let ib = tri[1] as usize;
        let ic = tri[2] as usize;
        let a = self.vertices[ia];
        let b = self.vertices[ib];
        let c = self.vertices[ic];
        let ab = b - a;
        let ac = c - a;
        let ap = p - a;
        let d1 = ab.dot(ap);
        let d2 = ac.dot(ap);
        let face = self.face_normals[tri_index as usize];
        let fallback = if face.length_sq() > 1e-24 {
            face
        } else {
            Vec3::up()
        };
        let na = self.vertex_normals[ia];
        let nb = self.vertex_normals[ib];
        let nc = self.vertex_normals[ic];
        let edge_normal = |u: Vec3, v: Vec3| -> Vec3 {
            let sum = u + v;
            if sum.length_sq() > 1e-24 {
                sum.normalize_or_zero()
            } else {
                fallback
            }
        };
        let make = |closest: Vec3, pseudo: Vec3| -> ClosestHit {
            let pseudo = if pseudo.length_sq() > 1e-24 {
                pseudo.normalize_or_zero()
            } else {
                fallback
            };
            ClosestHit {
                closest,
                pseudo_normal: pseudo,
                dist_sq: (p - closest).length_sq(),
            }
        };
        if d1 <= 0.0 && d2 <= 0.0 {
            make(a, na)
        } else {
            let bp = p - b;
            let d3 = ab.dot(bp);
            let d4 = ac.dot(bp);
            if d3 >= 0.0 && d4 <= d3 {
                make(b, nb)
            } else {
                let vc = d1 * d4 - d3 * d2;
                if vc <= 0.0 && d1 >= 0.0 && d3 <= 0.0 {
                    let v = d1 / (d1 - d3);
                    make(a + ab * v, edge_normal(na, nb))
                } else {
                    let cp = p - c;
                    let d5 = ab.dot(cp);
                    let d6 = ac.dot(cp);
                    if d6 >= 0.0 && d5 <= d6 {
                        make(c, nc)
                    } else {
                        let vb = d5 * d2 - d1 * d6;
                        if vb <= 0.0 && d2 >= 0.0 && d6 <= 0.0 {
                            let w = d2 / (d2 - d6);
                            make(a + ac * w, edge_normal(na, nc))
                        } else {
                            let va = d3 * d6 - d5 * d4;
                            if va <= 0.0 && (d4 - d3) >= 0.0 && (d5 - d6) >= 0.0 {
                                let w = (d4 - d3) / ((d4 - d3) + (d5 - d6));
                                make(b + (c - b) * w, edge_normal(nb, nc))
                            } else {
                                let denom = 1.0 / (va + vb + vc);
                                let v = vb * denom;
                                let w = vc * denom;
                                make(a + ab * v + ac * w, fallback)
                            }
                        }
                    }
                }
            }
        }
    }
}

struct ClosestHit {
    closest: Vec3,
    pseudo_normal: Vec3,
    dist_sq: f64,
}

fn aabb_distance_sq(p: Vec3, min: Vec3, max: Vec3) -> f64 {
    let dx = if p.x < min.x {
        min.x - p.x
    } else if p.x > max.x {
        p.x - max.x
    } else {
        0.0
    };
    let dy = if p.y < min.y {
        min.y - p.y
    } else if p.y > max.y {
        p.y - max.y
    } else {
        0.0
    };
    let dz = if p.z < min.z {
        min.z - p.z
    } else if p.z > max.z {
        p.z - max.z
    } else {
        0.0
    };
    dx * dx + dy * dy + dz * dz
}

/// Load an avatar from an OBJ, glTF, or GLB file. The mesh is normalized to `target_height_m`.
pub fn load_avatar_file(path: &Path, target_height_m: f64) -> Result<ImportedAvatar> {
    load_avatar_file_with_clip(path, target_height_m, None)
}

/// Load an avatar from an OBJ, glTF, or GLB file with an optional animation clip name.
pub fn load_avatar_file_with_clip(
    path: &Path,
    target_height_m: f64,
    clip: Option<&str>,
) -> Result<ImportedAvatar> {
    let name = path
        .file_stem()
        .and_then(|stem| stem.to_str())
        .unwrap_or("avatar")
        .to_owned();
    let extension = path
        .extension()
        .and_then(|ext| ext.to_str())
        .unwrap_or("")
        .to_ascii_lowercase();
    match extension.as_str() {
        "obj" => {
            let text = fs::read_to_string(path)?;
            import_avatar_obj_str(&text, &name, target_height_m)
        }
        "gltf" | "glb" => {
            let bytes = fs::read(path)?;
            import_avatar_gltf_bytes(&bytes, &name, target_height_m, clip, path.parent())
        }
        other => Err(MuslinError::Simulation(format!(
            "unsupported avatar file extension '{other}' (expected .obj, .gltf, or .glb)"
        ))),
    }
}

/// Import an OBJ body mesh from text.
pub fn import_avatar_obj_str(
    text: &str,
    name: &str,
    target_height_m: f64,
) -> Result<ImportedAvatar> {
    let mut vertices = Vec::new();
    let mut triangles = Vec::new();
    for (line_number, raw_line) in text.lines().enumerate() {
        let line = raw_line.split('#').next().unwrap_or("").trim();
        if line.is_empty() {
            continue;
        }
        let mut parts = line.split_whitespace();
        match parts.next() {
            Some("v") => {
                let parse = |part: Option<&str>, axis: &str| -> Result<f64> {
                    let value = part.ok_or_else(|| {
                        MuslinError::Simulation(format!(
                            "OBJ line {}: missing {axis} coordinate",
                            line_number + 1
                        ))
                    })?;
                    value.parse::<f64>().map_err(|_| {
                        MuslinError::Simulation(format!(
                            "OBJ line {}: invalid {axis} coordinate '{value}'",
                            line_number + 1
                        ))
                    })
                };
                let x = parse(parts.next(), "x")?;
                let y = parse(parts.next(), "y")?;
                let z = parse(parts.next(), "z")?;
                if !x.is_finite() || !y.is_finite() || !z.is_finite() {
                    return Err(MuslinError::Simulation(format!(
                        "OBJ line {}: non-finite vertex",
                        line_number + 1
                    )));
                }
                vertices.push(Vec3::new(x, y, z));
            }
            Some("f") => {
                let mut face = Vec::new();
                for token in parts {
                    let index_text = token.split('/').next().unwrap_or("");
                    let index = index_text.parse::<i64>().map_err(|_| {
                        MuslinError::Simulation(format!(
                            "OBJ line {}: invalid face index '{token}'",
                            line_number + 1
                        ))
                    })?;
                    if index == 0 {
                        return Err(MuslinError::Simulation(format!(
                            "OBJ line {}: face index 0 is not valid",
                            line_number + 1
                        )));
                    }
                    let resolved = if index > 0 {
                        (index - 1) as usize
                    } else {
                        let from_end = vertices.len() as i64 + index;
                        if from_end < 0 {
                            return Err(MuslinError::Simulation(format!(
                                "OBJ line {}: face index {index} is out of range",
                                line_number + 1
                            )));
                        }
                        from_end as usize
                    };
                    if resolved >= vertices.len() {
                        return Err(MuslinError::Simulation(format!(
                            "OBJ line {}: face index {index} is out of range",
                            line_number + 1
                        )));
                    }
                    face.push(resolved as u32);
                }
                if face.len() < 3 {
                    continue;
                }
                for i in 1..face.len() - 1 {
                    triangles.push([face[0], face[i], face[i + 1]]);
                }
            }
            _ => {}
        }
    }
    if vertices.is_empty() || triangles.is_empty() {
        return Err(MuslinError::Simulation(format!(
            "OBJ '{name}' has no triangle mesh"
        )));
    }
    orient_outward(&vertices, &mut triangles);
    let (scale, offset) = normalization(&vertices, target_height_m)?;
    let normalized: Vec<Vec3> = vertices.iter().map(|p| *p * scale + offset).collect();
    let avatar = ImportedAvatar {
        name: name.to_owned(),
        source_format: "obj".to_owned(),
        vertices_m: normalized,
        triangles,
        animation: None,
    };
    avatar.validate()?;
    Ok(avatar)
}

fn orientation_volume(vertices: &[Vec3], triangles: &[[u32; 3]]) -> f64 {
    let mut volume = 0.0;
    for tri in triangles {
        let a = vertices[tri[0] as usize];
        let b = vertices[tri[1] as usize];
        let c = vertices[tri[2] as usize];
        volume += a.dot(b.cross(c));
    }
    volume / 6.0
}

fn orient_outward(vertices: &[Vec3], triangles: &mut [[u32; 3]]) {
    if orientation_volume(vertices, triangles) < 0.0 {
        for tri in triangles.iter_mut() {
            tri.swap(1, 2);
        }
    }
}

fn normalization(vertices: &[Vec3], target_height_m: f64) -> Result<(f64, Vec3)> {
    if !target_height_m.is_finite() || target_height_m <= 0.05 {
        return Err(MuslinError::Simulation(
            "target avatar height must be finite and above 0.05 m".to_owned(),
        ));
    }
    let mut min = Vec3::new(f64::INFINITY, f64::INFINITY, f64::INFINITY);
    let mut max = Vec3::new(f64::NEG_INFINITY, f64::NEG_INFINITY, f64::NEG_INFINITY);
    for p in vertices {
        min = Vec3::new(min.x.min(p.x), min.y.min(p.y), min.z.min(p.z));
        max = Vec3::new(max.x.max(p.x), max.y.max(p.y), max.z.max(p.z));
    }
    let height = max.y - min.y;
    if !height.is_finite() || height <= 1e-9 {
        return Err(MuslinError::Simulation(
            "avatar mesh has zero height and cannot be normalized".to_owned(),
        ));
    }
    let scale = target_height_m / height;
    let cx = (min.x + max.x) * 0.5;
    let cz = (min.z + max.z) * 0.5;
    let offset = Vec3::new(-cx * scale, -min.y * scale, -cz * scale);
    Ok((scale, offset))
}

fn base64_decode(input: &str) -> Result<Vec<u8>> {
    let filtered: Vec<u8> = input.bytes().filter(|b| !b.is_ascii_whitespace()).collect();
    let mut out = Vec::with_capacity(filtered.len() * 3 / 4);
    let value = |b: u8| -> Option<u32> {
        match b {
            b'A'..=b'Z' => Some((b - b'A') as u32),
            b'a'..=b'z' => Some((b - b'a' + 26) as u32),
            b'0'..=b'9' => Some((b - b'0' + 52) as u32),
            b'+' | b'-' => Some(62),
            b'/' | b'_' => Some(63),
            _ => None,
        }
    };
    let mut i = 0;
    while i + 1 < filtered.len() {
        let a = value(filtered[i]).ok_or_else(|| {
            MuslinError::Simulation("glTF buffer contains invalid base64 data".to_owned())
        })?;
        let b = value(filtered[i + 1]).ok_or_else(|| {
            MuslinError::Simulation("glTF buffer contains invalid base64 data".to_owned())
        })?;
        let c = if i + 2 < filtered.len() && filtered[i + 2] != b'=' {
            value(filtered[i + 2])
        } else {
            None
        };
        let d = if i + 3 < filtered.len() && filtered[i + 3] != b'=' {
            value(filtered[i + 3])
        } else {
            None
        };
        out.push(((a << 2) | (b >> 4)) as u8);
        if let Some(c) = c {
            out.push((((b & 0xf) << 4) | (c >> 2)) as u8);
            if let Some(d) = d {
                out.push((((c & 0x3) << 6) | d) as u8);
            }
        }
        i += 4;
    }
    Ok(out)
}

fn json_vec3(value: Option<&Value>, default: [f64; 3]) -> [f64; 3] {
    let Some(array) = value.and_then(Value::as_array) else {
        return default;
    };
    if array.len() != 3 {
        return default;
    }
    [
        array[0].as_f64().unwrap_or(default[0]),
        array[1].as_f64().unwrap_or(default[1]),
        array[2].as_f64().unwrap_or(default[2]),
    ]
}

fn json_vec4(value: Option<&Value>, default: [f64; 4]) -> [f64; 4] {
    let Some(array) = value.and_then(Value::as_array) else {
        return default;
    };
    if array.len() != 4 {
        return default;
    }
    [
        array[0].as_f64().unwrap_or(default[0]),
        array[1].as_f64().unwrap_or(default[1]),
        array[2].as_f64().unwrap_or(default[2]),
        array[3].as_f64().unwrap_or(default[3]),
    ]
}

/// List the animation clip names in a glTF 2.0 or GLB document, in file order.
pub fn gltf_animation_names(bytes: &[u8]) -> Result<Vec<String>> {
    let document: Value = if bytes.len() >= 12 && &bytes[0..4] == b"glTF" {
        let version = u32::from_le_bytes(bytes[4..8].try_into().unwrap_or([0; 4]));
        if version != 2 {
            return Err(MuslinError::Simulation(format!(
                "unsupported GLB version {version} (expected 2)"
            )));
        }
        let json_len = u32::from_le_bytes(bytes[12..16].try_into().unwrap_or([0; 4])) as usize;
        if 20 + json_len > bytes.len() {
            return Err(MuslinError::Simulation(
                "GLB JSON chunk is truncated".to_owned(),
            ));
        }
        serde_json::from_slice(&bytes[20..20 + json_len])
            .map_err(|err| MuslinError::Simulation(format!("invalid GLB JSON: {err}")))?
    } else {
        serde_json::from_slice(bytes)
            .map_err(|err| MuslinError::Simulation(format!("invalid glTF JSON: {err}")))?
    };
    Ok(document
        .get("animations")
        .and_then(Value::as_array)
        .map(|animations| {
            animations
                .iter()
                .filter_map(|animation| {
                    animation
                        .get("name")
                        .and_then(Value::as_str)
                        .map(str::to_owned)
                })
                .collect()
        })
        .unwrap_or_default())
}

/// Import a glTF 2.0 or GLB avatar. `clip` selects an animation by name (default: the first).
pub fn import_avatar_gltf_bytes(
    bytes: &[u8],
    name: &str,
    target_height_m: f64,
    clip: Option<&str>,
    source_dir: Option<&Path>,
) -> Result<ImportedAvatar> {
    let (document, glb_bin, source_format): (Value, Option<Vec<u8>>, &str) = if bytes.len() >= 12
        && &bytes[0..4] == b"glTF"
    {
        let version = u32::from_le_bytes(bytes[4..8].try_into().unwrap_or([0; 4]));
        if version != 2 {
            return Err(MuslinError::Simulation(format!(
                "unsupported GLB version {version} (expected 2)"
            )));
        }
        let json_len = u32::from_le_bytes(bytes[12..16].try_into().unwrap_or([0; 4])) as usize;
        if 20 + json_len > bytes.len() {
            return Err(MuslinError::Simulation(
                "GLB JSON chunk is truncated".to_owned(),
            ));
        }
        let document: Value = serde_json::from_slice(&bytes[20..20 + json_len])
            .map_err(|err| MuslinError::Simulation(format!("invalid GLB JSON: {err}")))?;
        let bin_start = 20 + json_len;
        let bin =
            if bin_start + 8 <= bytes.len() && &bytes[bin_start + 4..bin_start + 8] == b"BIN\0" {
                let len = u32::from_le_bytes(
                    bytes[bin_start..bin_start + 4].try_into().unwrap_or([0; 4]),
                ) as usize;
                let start = bin_start + 8;
                if start + len > bytes.len() {
                    return Err(MuslinError::Simulation(
                        "GLB binary chunk is truncated".to_owned(),
                    ));
                }
                Some(bytes[start..start + len].to_vec())
            } else {
                None
            };
        (document, bin, "glb")
    } else {
        let document: Value = serde_json::from_slice(bytes)
            .map_err(|err| MuslinError::Simulation(format!("invalid glTF JSON: {err}")))?;
        (document, None, "gltf")
    };
    let buffers = load_gltf_buffers(&document, glb_bin, source_dir)?;
    let accessors = document
        .get("accessors")
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default();
    let views = document
        .get("bufferViews")
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default();

    // Nodes.
    let mut nodes: Vec<AvatarNode> = Vec::new();
    let node_values = document
        .get("nodes")
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default();
    for value in &node_values {
        let matrix = value.get("matrix").and_then(Value::as_array).map(|array| {
            let mut out = [0.0; 16];
            for (index, cell) in array.iter().take(16).enumerate() {
                out[index] = cell
                    .as_f64()
                    .unwrap_or(if index % 5 == 0 { 1.0 } else { 0.0 });
            }
            // glTF stores matrices column-major; convert to row-major.
            let mut row_major = [0.0; 16];
            for row in 0..4 {
                for col in 0..4 {
                    row_major[row * 4 + col] = out[col * 4 + row];
                }
            }
            row_major
        });
        nodes.push(AvatarNode {
            name: value
                .get("name")
                .and_then(Value::as_str)
                .unwrap_or("node")
                .to_owned(),
            translation: json_vec3(value.get("translation"), [0.0, 0.0, 0.0]),
            rotation: json_vec4(value.get("rotation"), [0.0, 0.0, 0.0, 1.0]),
            scale: json_vec3(value.get("scale"), [1.0, 1.0, 1.0]),
            children: value
                .get("children")
                .and_then(Value::as_array)
                .map(|array| {
                    array
                        .iter()
                        .filter_map(|v| v.as_u64().map(|n| n as usize))
                        .filter(|&n| n < node_values.len())
                        .collect()
                })
                .unwrap_or_default(),
            matrix,
        });
    }
    let mut has_parent = vec![false; nodes.len()];
    for node in &nodes {
        for &child in &node.children {
            if child < has_parent.len() {
                has_parent[child] = true;
            }
        }
    }
    let mut roots: Vec<usize> = document
        .get("scenes")
        .and_then(Value::as_array)
        .and_then(|scenes| {
            let scene_index = document.get("scene").and_then(Value::as_u64).unwrap_or(0) as usize;
            scenes.get(scene_index)
        })
        .and_then(|scene| scene.get("nodes"))
        .and_then(Value::as_array)
        .map(|array| {
            array
                .iter()
                .filter_map(|v| v.as_u64().map(|n| n as usize))
                .filter(|&n| n < nodes.len())
                .collect()
        })
        .unwrap_or_default();
    if roots.is_empty() {
        roots = (0..nodes.len()).filter(|&n| !has_parent[n]).collect();
    }
    let rest_locals: Vec<Mat4> = nodes.iter().map(node_local_matrix).collect();
    let rest_worlds = world_matrices_for(&nodes, &roots, &rest_locals);

    // Mesh primitives.
    let meshes = document
        .get("meshes")
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default();
    if meshes.is_empty() {
        return Err(MuslinError::Simulation(
            "glTF avatar has no meshes".to_owned(),
        ));
    }
    let mesh_node = node_values
        .iter()
        .position(|value| value.get("mesh").is_some())
        .unwrap_or(0);
    let mesh_index = node_values
        .get(mesh_node)
        .and_then(|value| value.get("mesh"))
        .and_then(Value::as_u64)
        .unwrap_or(0) as usize;
    let mesh_value = meshes.get(mesh_index).ok_or_else(|| {
        MuslinError::Simulation("glTF mesh node references an unknown mesh".to_owned())
    })?;
    let primitives = mesh_value
        .get("primitives")
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default();
    if primitives.is_empty() {
        return Err(MuslinError::Simulation(
            "glTF mesh has no primitives".to_owned(),
        ));
    }
    let skin_index = node_values
        .get(mesh_node)
        .and_then(|value| value.get("skin"))
        .and_then(Value::as_u64)
        .map(|value| value as usize);
    let mut raw_vertices: Vec<Vec3> = Vec::new();
    let mut triangles: Vec<[u32; 3]> = Vec::new();
    let mut joint_indices: Vec<[u16; 4]> = Vec::new();
    let mut weights: Vec<[f32; 4]> = Vec::new();
    let mut has_skin_attributes = true;
    for primitive in &primitives {
        let mode = primitive.get("mode").and_then(Value::as_u64).unwrap_or(4);
        if mode != 4 {
            return Err(MuslinError::Simulation(format!(
                "glTF primitive mode {mode} is not triangles (only mode 4 is supported)"
            )));
        }
        let attributes = primitive
            .get("attributes")
            .and_then(Value::as_object)
            .ok_or_else(|| {
                MuslinError::Simulation("glTF primitive has no attributes".to_owned())
            })?;
        let position_accessor = attributes
            .get("POSITION")
            .and_then(Value::as_u64)
            .ok_or_else(|| {
                MuslinError::Simulation("glTF primitive has no POSITION attribute".to_owned())
            })? as usize;
        let positions = read_accessor_f64(&accessors, &views, &buffers, position_accessor)?;
        let vertex_count = positions.len() / 3;
        let base = raw_vertices.len() as u32;
        for i in 0..vertex_count {
            raw_vertices.push(Vec3::new(
                positions[i * 3],
                positions[i * 3 + 1],
                positions[i * 3 + 2],
            ));
        }
        if skin_index.is_some() {
            let Some(joints_accessor) = attributes
                .get("JOINTS_0")
                .and_then(Value::as_u64)
                .map(|value| value as usize)
            else {
                has_skin_attributes = false;
                joint_indices.resize(raw_vertices.len(), [0; 4]);
                weights.resize(raw_vertices.len(), [1.0, 0.0, 0.0, 0.0]);
                continue;
            };
            let Some(weights_accessor) = attributes
                .get("WEIGHTS_0")
                .and_then(Value::as_u64)
                .map(|value| value as usize)
            else {
                has_skin_attributes = false;
                joint_indices.resize(raw_vertices.len(), [0; 4]);
                weights.resize(raw_vertices.len(), [1.0, 0.0, 0.0, 0.0]);
                continue;
            };
            let joint_data = read_accessor_integer(&accessors, &views, &buffers, joints_accessor)?;
            let weight_data = read_accessor_f32(&accessors, &views, &buffers, weights_accessor)?;
            if joint_data.len() < vertex_count * 4 || weight_data.len() < vertex_count * 4 {
                return Err(MuslinError::Simulation(
                    "glTF JOINTS_0/WEIGHTS_0 accessor is shorter than POSITION".to_owned(),
                ));
            }
            for i in 0..vertex_count {
                joint_indices.push([
                    joint_data[i * 4].min(u16::MAX as u64) as u16,
                    joint_data[i * 4 + 1].min(u16::MAX as u64) as u16,
                    joint_data[i * 4 + 2].min(u16::MAX as u64) as u16,
                    joint_data[i * 4 + 3].min(u16::MAX as u64) as u16,
                ]);
                weights.push([
                    weight_data[i * 4],
                    weight_data[i * 4 + 1],
                    weight_data[i * 4 + 2],
                    weight_data[i * 4 + 3],
                ]);
            }
        }
        if let Some(index_accessor) = primitive.get("indices").and_then(Value::as_u64) {
            let indices =
                read_accessor_integer(&accessors, &views, &buffers, index_accessor as usize)?;
            if indices.len() % 3 != 0 {
                return Err(MuslinError::Simulation(
                    "glTF triangle index count is not a multiple of three".to_owned(),
                ));
            }
            for chunk in indices.chunks(3) {
                triangles.push([
                    base + chunk[0] as u32,
                    base + chunk[1] as u32,
                    base + chunk[2] as u32,
                ]);
            }
        } else {
            for i in (0..vertex_count.saturating_sub(2)).step_by(3) {
                triangles.push([
                    base + i as u32,
                    base + (i + 1) as u32,
                    base + (i + 2) as u32,
                ]);
            }
        }
    }
    if raw_vertices.is_empty() || triangles.is_empty() {
        return Err(MuslinError::Simulation(
            "glTF avatar has no triangle geometry".to_owned(),
        ));
    }

    // Skin.
    let skin = if let Some(index) = skin_index {
        let value = document
            .get("skins")
            .and_then(Value::as_array)
            .and_then(|skins| skins.get(index))
            .ok_or_else(|| {
                MuslinError::Simulation("glTF mesh references an unknown skin".to_owned())
            })?;
        let joints: Vec<usize> = value
            .get("joints")
            .and_then(Value::as_array)
            .map(|array| {
                array
                    .iter()
                    .filter_map(|v| v.as_u64().map(|n| n as usize))
                    .filter(|&n| n < nodes.len())
                    .collect()
            })
            .unwrap_or_default();
        if joints.is_empty() {
            return Err(MuslinError::Simulation(
                "glTF skin has no joints".to_owned(),
            ));
        }
        let inverse_bind =
            if let Some(accessor) = value.get("inverseBindMatrices").and_then(Value::as_u64) {
                let data = read_accessor_f64(&accessors, &views, &buffers, accessor as usize)?;
                if data.len() < joints.len() * 16 {
                    return Err(MuslinError::Simulation(
                        "glTF inverseBindMatrices accessor is too short".to_owned(),
                    ));
                }
                (0..joints.len())
                    .map(|slot| {
                        let m = &data[slot * 16..slot * 16 + 16];
                        let mut row_major = [0.0; 16];
                        for row in 0..4 {
                            for col in 0..4 {
                                // Accessor data is column-major; convert to row-major.
                                row_major[row * 4 + col] = m[col * 4 + row];
                            }
                        }
                        row_major
                    })
                    .collect()
            } else {
                vec![IDENTITY_FLAT; joints.len()]
            };
        if !has_skin_attributes {
            joint_indices.resize(raw_vertices.len(), [0; 4]);
            weights.resize(raw_vertices.len(), [1.0, 0.0, 0.0, 0.0]);
        }
        Some(AvatarSkin {
            joints,
            inverse_bind,
            joint_indices,
            weights,
        })
    } else {
        None
    };

    // Animation.
    let animations = document
        .get("animations")
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default();
    let selected_animation = if animations.is_empty() {
        None
    } else if let Some(clip_name) = clip {
        animations
            .iter()
            .find(|animation| animation.get("name").and_then(Value::as_str) == Some(clip_name))
            .cloned()
            .ok_or_else(|| {
                let names: Vec<String> = animations
                    .iter()
                    .filter_map(|animation| {
                        animation
                            .get("name")
                            .and_then(Value::as_str)
                            .map(str::to_owned)
                    })
                    .collect();
                MuslinError::Simulation(format!(
                    "glTF animation clip '{clip_name}' was not found (available: {})",
                    names.join(", ")
                ))
            })?
            .into()
    } else {
        animations.first().cloned()
    };

    let raw_bounds_source = if selected_animation.is_some() {
        // Pose at t=0 with the selected clip to establish the normalized world placement.
        let tentative = build_animation_for_bounds(
            &nodes,
            &roots,
            &selected_animation,
            &accessors,
            &views,
            &buffers,
            skin.as_ref(),
            mesh_node,
            &raw_vertices,
            1.0,
            Vec3::zero(),
        )?;
        let Some(animation) = tentative else {
            unreachable!();
        };
        animation.posed_vertices(0.0, raw_vertices.len())?
    } else if skin.is_some() {
        // Static skinned mesh in its bind pose.
        let worlds = rest_worlds;
        let skin_ref = skin.as_ref().unwrap();
        let joint_matrices: Vec<Mat4> = skin_ref
            .joints
            .iter()
            .enumerate()
            .map(|(slot, &joint)| {
                multiply(worlds[joint], mat_from_array(skin_ref.inverse_bind[slot]))
            })
            .collect();
        let mut out = Vec::with_capacity(raw_vertices.len());
        for (index, p) in raw_vertices.iter().enumerate() {
            let mut sum = Vec3::zero();
            let mut total = 0.0;
            for corner in 0..4 {
                let weight = skin_ref.weights[index][corner] as f64;
                if weight <= 0.0 {
                    continue;
                }
                let slot = skin_ref.joint_indices[index][corner] as usize;
                if let Some(matrix) = joint_matrices.get(slot) {
                    sum += transform_point(*matrix, *p) * weight;
                    total += weight;
                }
            }
            out.push(if total > 1e-9 {
                sum * (1.0 / total)
            } else {
                *p
            });
        }
        out
    } else {
        let matrix = rest_worlds.get(mesh_node).copied().unwrap_or(IDENTITY);
        raw_vertices
            .iter()
            .map(|p| transform_point(matrix, *p))
            .collect()
    };
    let (scale, offset) = normalization(&raw_bounds_source, target_height_m)?;
    let vertices_m: Vec<Vec3> = raw_bounds_source
        .iter()
        .map(|p| *p * scale + offset)
        .collect();
    let animation = if let Some(selected) = selected_animation {
        let mut animation = build_animation_for_bounds(
            &nodes,
            &roots,
            &Some(selected),
            &accessors,
            &views,
            &buffers,
            skin.as_ref(),
            mesh_node,
            &raw_vertices,
            scale,
            offset,
        )?
        .ok_or_else(|| MuslinError::Simulation("glTF animation import failed".to_owned()))?;
        animation.normalization_scale = scale;
        animation.normalization_offset = offset;
        Some(animation)
    } else {
        None
    };
    let mut avatar = ImportedAvatar {
        name: name.to_owned(),
        source_format: source_format.to_owned(),
        vertices_m,
        triangles,
        animation,
    };
    if avatar.animation.is_some() {
        // Recompute rest vertices at t=0 with the final normalization so pose_at(0) matches.
        if let Ok(posed) = avatar.posed_vertices_at(0.0) {
            avatar.vertices_m = posed;
        }
    }
    avatar.validate()?;
    Ok(avatar)
}

fn load_gltf_buffers(
    document: &Value,
    glb_bin: Option<Vec<u8>>,
    source_dir: Option<&Path>,
) -> Result<Vec<Vec<u8>>> {
    let mut buffers = Vec::new();
    let values = document
        .get("buffers")
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default();
    for (index, value) in values.iter().enumerate() {
        let uri = value.get("uri").and_then(Value::as_str);
        let data = match uri {
            Some(uri) if uri.starts_with("data:") => {
                let payload = uri.split_once(',').map(|(_, rest)| rest).ok_or_else(|| {
                    MuslinError::Simulation("glTF data URI is malformed".to_owned())
                })?;
                base64_decode(payload)?
            }
            Some(uri) => {
                let decoded = if uri.contains('%') {
                    percent_decode(uri)
                } else {
                    uri.to_owned()
                };
                let path = source_dir.unwrap_or_else(|| Path::new(".")).join(decoded);
                fs::read(&path).map_err(|err| {
                    MuslinError::Simulation(format!(
                        "cannot read glTF buffer {}: {err}",
                        path.display()
                    ))
                })?
            }
            None => {
                if index == 0 {
                    glb_bin.clone().ok_or_else(|| {
                        MuslinError::Simulation(
                            "glTF buffer 0 has no URI and no GLB binary chunk".to_owned(),
                        )
                    })?
                } else {
                    return Err(MuslinError::Simulation("glTF buffer has no URI".to_owned()));
                }
            }
        };
        buffers.push(data);
    }
    Ok(buffers)
}

fn percent_decode(input: &str) -> String {
    let bytes = input.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' && i + 2 < bytes.len() {
            if let Ok(hex) = std::str::from_utf8(&bytes[i + 1..i + 3]) {
                if let Ok(value) = u8::from_str_radix(hex, 16) {
                    out.push(value);
                    i += 3;
                    continue;
                }
            }
        }
        out.push(bytes[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

fn accessor_layout(
    accessors: &[Value],
    views: &[Value],
    buffers: &[Vec<u8>],
    accessor_index: usize,
) -> Result<(usize, usize, usize, usize, usize, usize)> {
    let accessor = accessors.get(accessor_index).ok_or_else(|| {
        MuslinError::Simulation(format!("glTF accessor {accessor_index} does not exist"))
    })?;
    let component_type = accessor
        .get("componentType")
        .and_then(Value::as_u64)
        .unwrap_or(5126) as usize;
    let kind = accessor
        .get("type")
        .and_then(Value::as_str)
        .unwrap_or("SCALAR");
    let components = match kind {
        "SCALAR" => 1,
        "VEC2" => 2,
        "VEC3" => 3,
        "VEC4" => 4,
        "MAT4" => 16,
        other => {
            return Err(MuslinError::Simulation(format!(
                "glTF accessor type '{other}' is not supported"
            )))
        }
    };
    let (component_size, _) = match component_type {
        5120 | 5121 => (1, true),
        5122 | 5123 => (2, false),
        5125 | 5126 => (4, false),
        other => {
            return Err(MuslinError::Simulation(format!(
                "glTF component type {other} is not supported"
            )))
        }
    };
    let count = accessor.get("count").and_then(Value::as_u64).unwrap_or(0) as usize;
    let view_index = accessor
        .get("bufferView")
        .and_then(Value::as_u64)
        .ok_or_else(|| {
            MuslinError::Simulation("glTF sparse accessors are not supported".to_owned())
        })? as usize;
    let view = views.get(view_index).ok_or_else(|| {
        MuslinError::Simulation("glTF accessor references an unknown bufferView".to_owned())
    })?;
    let buffer_index = view.get("buffer").and_then(Value::as_u64).unwrap_or(0) as usize;
    let buffer = buffers.get(buffer_index).ok_or_else(|| {
        MuslinError::Simulation("glTF bufferView references an unknown buffer".to_owned())
    })?;
    let view_offset = view.get("byteOffset").and_then(Value::as_u64).unwrap_or(0) as usize;
    let accessor_offset = accessor
        .get("byteOffset")
        .and_then(Value::as_u64)
        .unwrap_or(0) as usize;
    let stride = view
        .get("byteStride")
        .and_then(Value::as_u64)
        .map(|value| value as usize)
        .unwrap_or(components * component_size);
    let start = view_offset + accessor_offset;
    let needed = if count == 0 {
        0
    } else {
        start + stride * (count - 1) + components * component_size
    };
    if needed > buffer.len() {
        return Err(MuslinError::Simulation(
            "glTF accessor reads past the end of its buffer".to_owned(),
        ));
    }
    Ok((
        buffer_index,
        start,
        stride,
        components,
        component_type,
        count,
    ))
}

fn read_accessor_f64(
    accessors: &[Value],
    views: &[Value],
    buffers: &[Vec<u8>],
    accessor_index: usize,
) -> Result<Vec<f64>> {
    let (buffer_index, start, stride, components, component_type, count) =
        accessor_layout(accessors, views, buffers, accessor_index)?;
    let buffer = &buffers[buffer_index];
    let mut out = Vec::with_capacity(count * components);
    let size = match component_type {
        5120 | 5121 => 1,
        5122 | 5123 => 2,
        5125 | 5126 => 4,
        _ => 4,
    };
    let accessor = &accessors[accessor_index];
    let normalized = accessor
        .get("normalized")
        .and_then(Value::as_bool)
        .unwrap_or(false);
    for i in 0..count {
        let base = start + i * stride;
        for c in 0..components {
            let offset = base + c * size;
            let value = match component_type {
                5126 => f32::from_le_bytes(buffer[offset..offset + 4].try_into().unwrap()) as f64,
                5125 => u32::from_le_bytes(buffer[offset..offset + 4].try_into().unwrap()) as f64,
                5123 => {
                    let raw = u16::from_le_bytes(buffer[offset..offset + 2].try_into().unwrap());
                    if normalized {
                        raw as f64 / 65535.0
                    } else {
                        raw as f64
                    }
                }
                5122 => i16::from_le_bytes(buffer[offset..offset + 2].try_into().unwrap()) as f64,
                5121 => {
                    let raw = buffer[offset];
                    if normalized {
                        raw as f64 / 255.0
                    } else {
                        raw as f64
                    }
                }
                5120 => buffer[offset] as i8 as f64,
                _ => 0.0,
            };
            out.push(value);
        }
    }
    Ok(out)
}

fn read_accessor_f32(
    accessors: &[Value],
    views: &[Value],
    buffers: &[Vec<u8>],
    accessor_index: usize,
) -> Result<Vec<f32>> {
    let values = read_accessor_f64(accessors, views, buffers, accessor_index)?;
    Ok(values.into_iter().map(|v| v as f32).collect())
}

fn read_accessor_integer(
    accessors: &[Value],
    views: &[Value],
    buffers: &[Vec<u8>],
    accessor_index: usize,
) -> Result<Vec<u64>> {
    let values = read_accessor_f64(accessors, views, buffers, accessor_index)?;
    Ok(values
        .into_iter()
        .map(|v| v.max(0.0).round() as u64)
        .collect())
}

fn world_matrices_for(nodes: &[AvatarNode], roots: &[usize], locals: &[Mat4]) -> Vec<Mat4> {
    let mut worlds = vec![IDENTITY; nodes.len()];
    let mut stack: Vec<(usize, Mat4)> = roots.iter().map(|&root| (root, IDENTITY)).collect();
    let mut visited = vec![false; nodes.len()];
    while let Some((node, parent)) = stack.pop() {
        if node >= nodes.len() || visited[node] {
            continue;
        }
        visited[node] = true;
        let world = multiply(parent, locals[node]);
        worlds[node] = world;
        for &child in nodes[node].children.iter().rev() {
            stack.push((child, world));
        }
    }
    worlds
}

#[allow(clippy::too_many_arguments)]
fn build_animation_for_bounds(
    nodes: &[AvatarNode],
    roots: &[usize],
    selected: &Option<Value>,
    accessors: &[Value],
    views: &[Value],
    buffers: &[Vec<u8>],
    skin: Option<&AvatarSkin>,
    mesh_node: usize,
    raw_vertices: &[Vec3],
    scale: f64,
    offset: Vec3,
) -> Result<Option<AvatarAnimation>> {
    let Some(value) = selected else {
        return Ok(None);
    };
    let name = value
        .get("name")
        .and_then(Value::as_str)
        .unwrap_or("clip")
        .to_owned();
    let samplers = value
        .get("samplers")
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default();
    let channels_value = value
        .get("channels")
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default();
    let mut channels = Vec::new();
    let mut duration: f64 = 0.0;
    for channel in &channels_value {
        let target = channel.get("target").cloned().unwrap_or(Value::Null);
        let path = match target.get("path").and_then(Value::as_str).unwrap_or("") {
            "translation" => AvatarPath::Translation,
            "rotation" => AvatarPath::Rotation,
            "scale" => AvatarPath::Scale,
            _ => continue,
        };
        let Some(node) = target
            .get("node")
            .and_then(Value::as_u64)
            .map(|n| n as usize)
        else {
            continue;
        };
        if node >= nodes.len() {
            continue;
        }
        let sampler_index = channel.get("sampler").and_then(Value::as_u64).unwrap_or(0) as usize;
        let Some(sampler) = samplers.get(sampler_index) else {
            continue;
        };
        let input = sampler
            .get("input")
            .and_then(Value::as_u64)
            .ok_or_else(|| {
                MuslinError::Simulation("glTF animation sampler has no input".to_owned())
            })? as usize;
        let output = sampler
            .get("output")
            .and_then(Value::as_u64)
            .ok_or_else(|| {
                MuslinError::Simulation("glTF animation sampler has no output".to_owned())
            })? as usize;
        let interpolation = match sampler
            .get("interpolation")
            .and_then(Value::as_str)
            .unwrap_or("LINEAR")
        {
            "STEP" => AvatarInterpolation::Step,
            "CUBICSPLINE" => AvatarInterpolation::CubicSpline,
            _ => AvatarInterpolation::Linear,
        };
        let times = read_accessor_f64(accessors, views, buffers, input)?;
        let values_flat = read_accessor_f64(accessors, views, buffers, output)?;
        let components = match path {
            AvatarPath::Rotation => 4,
            _ => 3,
        };
        if times.is_empty() || values_flat.len() < times.len() * components {
            continue;
        }
        if let Some(&last) = times.last() {
            duration = duration.max(last);
        }
        let value_stride = match interpolation {
            AvatarInterpolation::CubicSpline => components * 3,
            _ => components,
        };
        let mut values = Vec::with_capacity(
            times.len()
                * match interpolation {
                    AvatarInterpolation::CubicSpline => 3,
                    _ => 1,
                },
        );
        if interpolation == AvatarInterpolation::CubicSpline {
            for key in 0..times.len() {
                for part in 0..3 {
                    let base = key * value_stride + part * components;
                    if base + components > values_flat.len() {
                        break;
                    }
                    let mut row = [0.0; 4];
                    row[..components].copy_from_slice(&values_flat[base..base + components]);
                    if path == AvatarPath::Rotation && part == 1 {
                        row = normalize_quat(row);
                    }
                    values.push(row);
                }
            }
        } else {
            let stride = match interpolation {
                AvatarInterpolation::CubicSpline => components * 3,
                _ => components,
            };
            for key in 0..times.len() {
                let base = key * stride;
                if base + components > values_flat.len() {
                    break;
                }
                let mut row = [0.0; 4];
                row[..components].copy_from_slice(&values_flat[base..base + components]);
                if path == AvatarPath::Rotation {
                    row = normalize_quat(row);
                }
                values.push(row);
            }
        }
        // Make sure the key count matches the time count for cubic spline channels.
        if interpolation == AvatarInterpolation::CubicSpline && values.len() != times.len() * 3 {
            continue;
        }
        channels.push(AvatarChannel {
            node,
            path,
            times_s: times,
            values,
            interpolation,
        });
    }
    if channels.is_empty() && duration <= 0.0 {
        return Ok(None);
    }
    // Validate that the mesh node is represented.
    let animation = AvatarAnimation {
        name,
        duration_s: duration,
        nodes: nodes.to_vec(),
        roots: roots.to_vec(),
        skin: skin.cloned(),
        mesh_node: if skin.is_some() {
            None
        } else {
            Some(mesh_node)
        },
        channels,
        rest_vertices_m: raw_vertices.to_vec(),
        normalization_scale: scale,
        normalization_offset: offset,
    };
    Ok(Some(animation))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cube_obj() -> String {
        // A closed 1 m cube from y = 0 to 1, but authored at 100x scale (100 units tall).
        let mut out = String::from("o body\n");
        let corners = [
            (-0.5, 0.0, -0.5),
            (0.5, 0.0, -0.5),
            (0.5, 0.0, 0.5),
            (-0.5, 0.0, 0.5),
            (-0.5, 1.0, -0.5),
            (0.5, 1.0, -0.5),
            (0.5, 1.0, 0.5),
            (-0.5, 1.0, 0.5),
        ];
        for (x, y, z) in corners {
            out.push_str(&format!("v {} {} {}\n", x * 100.0, y * 100.0, z * 100.0));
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
    fn obj_avatar_imports_normalizes_and_hashes_outward_normals() {
        let avatar = import_avatar_obj_str(&cube_obj(), "cube", 1.78).unwrap();
        assert_eq!(avatar.source_format, "obj");
        assert_eq!(avatar.triangles.len(), 12);
        assert!(!avatar.is_animated());
        let mut min_y = f64::INFINITY;
        let mut max_y = f64::NEG_INFINITY;
        for p in &avatar.vertices_m {
            min_y = min_y.min(p.y);
            max_y = max_y.max(p.y);
        }
        assert!((min_y).abs() < 1e-9);
        assert!((max_y - 1.78).abs() < 1e-9);
        let collider = avatar.collider().unwrap();
        // Centre of the cube is inside: gets pushed to the nearest face.
        let mut p = Vec3::new(0.0, 0.89, 0.0);
        assert!(collider.project_out(&mut p, 0.005));
        let half_x = 0.5 * 1.78;
        let half_z = 0.5 * 1.78;
        let dist = (p.x.abs() - half_x).abs().min((p.z.abs() - half_z).abs());
        assert!((0.0049..=0.0051).contains(&dist), "dist {dist}");
        // A far point is untouched.
        let mut far = Vec3::new(5.0, 5.0, 5.0);
        assert!(!collider.project_out(&mut far, 0.005));
        assert_eq!(far, Vec3::new(5.0, 5.0, 5.0));
        // Outside near the surface gets pushed out to the margin.
        let mut near = Vec3::new(half_x + 0.001, 0.89, 0.0);
        assert!(collider.project_out(&mut near, 0.005));
        assert!(near.x >= half_x + 0.0049, "near {near:?}");
    }

    #[test]
    fn obj_importer_rejects_empty_and_bad_input() {
        assert!(import_avatar_obj_str("v 0 0 0\n", "empty", 1.78).is_err());
        assert!(
            import_avatar_obj_str("v 0 0 0\nv 1 0 0\nv 0 1 0\nf 1 2 9\n", "bad", 1.78).is_err()
        );
        let avatar =
            import_avatar_obj_str("v 0 0 0\nv 1 0 0\nv 0 2 0\nf -3 -2 -1\n", "tri", 2.0).unwrap();
        assert_eq!(avatar.triangles.len(), 1);
    }

    fn quad_glb(animation: bool) -> Vec<u8> {
        // A simple rigged strip: two joints and a quad, animated by translating joint 1.
        let vertices: [[f32; 3]; 4] = [
            [-0.5, 0.0, 0.0],
            [0.5, 0.0, 0.0],
            [-0.5, 2.0, 0.0],
            [0.5, 2.0, 0.0],
        ];
        let mut bin = Vec::new();
        let mut views = Vec::new();
        let mut accessors = Vec::new();
        let push = |bin: &mut Vec<u8>,
                    views: &mut Vec<Value>,
                    data: &[u8],
                    target: Option<u32>|
         -> usize {
            while !bin.len().is_multiple_of(4) {
                bin.push(0);
            }
            let offset = bin.len();
            bin.extend_from_slice(data);
            let mut view =
                serde_json::json!({"buffer":0,"byteOffset":offset,"byteLength":data.len()});
            if let Some(target) = target {
                view["target"] = serde_json::json!(target);
            }
            views.push(view);
            views.len() - 1
        };
        let mut pos_bytes = Vec::new();
        for v in vertices {
            for c in v {
                pos_bytes.extend_from_slice(&c.to_le_bytes());
            }
        }
        let pos_view = push(&mut bin, &mut views, &pos_bytes, Some(34962));
        accessors.push(serde_json::json!({"bufferView":pos_view,"componentType":5126,"count":4,"type":"VEC3","min":[-0.5,0.0,0.0],"max":[0.5,2.0,0.0]}));
        let mut idx_bytes = Vec::new();
        for i in [0u16, 1, 3, 0, 3, 2] {
            idx_bytes.extend_from_slice(&i.to_le_bytes());
        }
        let idx_view = push(&mut bin, &mut views, &idx_bytes, Some(34963));
        accessors.push(serde_json::json!({"bufferView":idx_view,"componentType":5123,"count":6,"type":"SCALAR"}));
        let mut joint_bytes = Vec::new();
        let mut weight_bytes = Vec::new();
        for (index, _) in vertices.iter().enumerate() {
            let j: u16 = if index < 2 { 0 } else { 1 };
            joint_bytes.extend_from_slice(
                &[j, 0, 0, 0]
                    .iter()
                    .flat_map(|v| v.to_le_bytes())
                    .collect::<Vec<_>>(),
            );
            for w in [1.0f32, 0.0, 0.0, 0.0] {
                weight_bytes.extend_from_slice(&w.to_le_bytes());
            }
        }
        let joint_view = push(&mut bin, &mut views, &joint_bytes, Some(34962));
        accessors.push(serde_json::json!({"bufferView":joint_view,"componentType":5123,"count":4,"type":"VEC4"}));
        let weight_view = push(&mut bin, &mut views, &weight_bytes, Some(34962));
        accessors.push(serde_json::json!({"bufferView":weight_view,"componentType":5126,"count":4,"type":"VEC4"}));
        // Inverse bind: joint 0 at y=0, joint 1 at y=2 (translate -2 in y).
        let mut ibm_bytes = Vec::new();
        for m in [
            [
                1.0f32, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0,
            ],
            [
                1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, -2.0, 0.0, 1.0,
            ],
        ] {
            for value in m {
                ibm_bytes.extend_from_slice(&value.to_le_bytes());
            }
        }
        let ibm_view = push(&mut bin, &mut views, &ibm_bytes, None);
        accessors.push(
            serde_json::json!({"bufferView":ibm_view,"componentType":5126,"count":2,"type":"MAT4"}),
        );
        let mut document = serde_json::json!({
            "asset": {"version": "2.0"},
            "scene": 0,
            "scenes": [{"nodes": [0]}],
            "nodes": [
                {"name": "root", "children": [1, 2], "translation": [0.0, 0.0, 0.0]},
                {"name": "hip", "translation": [0.0, 0.0, 0.0]},
                {"name": "chest", "translation": [0.0, 2.0, 0.0]},
                {"name": "mesh", "mesh": 0, "skin": 0}
            ],
            "meshes": [{"primitives": [{"attributes": {"POSITION": 0, "JOINTS_0": 2, "WEIGHTS_0": 3}, "indices": 1}]}],
            "skins": [{"joints": [1, 2], "inverseBindMatrices": 4}],
            "accessors": accessors,
            "bufferViews": views,
            "buffers": [{"byteLength": bin.len()}]
        });
        if animation {
            let mut time_bytes = Vec::new();
            for t in [0.0f32, 1.0] {
                time_bytes.extend_from_slice(&t.to_le_bytes());
            }
            let time_view = push(&mut bin, &mut views, &time_bytes, None);
            accessors.push(serde_json::json!({"bufferView":time_view,"componentType":5126,"count":2,"type":"SCALAR","min":[0.0],"max":[1.0]}));
            let time_accessor = accessors.len() - 1;
            let mut trans_bytes = Vec::new();
            for t in [[0.0f32, 2.0, 0.0], [0.5, 2.0, 0.0]] {
                for c in t {
                    trans_bytes.extend_from_slice(&c.to_le_bytes());
                }
            }
            let trans_view = push(&mut bin, &mut views, &trans_bytes, None);
            accessors.push(serde_json::json!({"bufferView":trans_view,"componentType":5126,"count":2,"type":"VEC3"}));
            let trans_accessor = accessors.len() - 1;
            document["animations"] = serde_json::json!([{
                "name": "wave",
                "samplers": [{"input": time_accessor, "output": trans_accessor, "interpolation": "LINEAR"}],
                "channels": [{"sampler": 0, "target": {"node": 2, "path": "translation"}}]
            }]);
        }
        document["accessors"] = serde_json::json!(accessors);
        document["bufferViews"] = serde_json::json!(views);
        document["buffers"][0]["byteLength"] = serde_json::json!(bin.len());
        // Pack GLB.
        let mut json_bytes = serde_json::to_vec(&document).unwrap();
        while !json_bytes.len().is_multiple_of(4) {
            json_bytes.push(b' ');
        }
        while !bin.len().is_multiple_of(4) {
            bin.push(0);
        }
        let total = 12 + 8 + json_bytes.len() + 8 + bin.len();
        let mut out = Vec::new();
        out.extend_from_slice(b"glTF");
        out.extend_from_slice(&2u32.to_le_bytes());
        out.extend_from_slice(&(total as u32).to_le_bytes());
        out.extend_from_slice(&(json_bytes.len() as u32).to_le_bytes());
        out.extend_from_slice(b"JSON");
        out.extend_from_slice(&json_bytes);
        out.extend_from_slice(&(bin.len() as u32).to_le_bytes());
        out.extend_from_slice(b"BIN\0");
        out.extend_from_slice(&bin);
        out
    }

    #[test]
    fn glb_rigged_avatar_imports_and_animates() {
        let glb = quad_glb(true);
        let avatar = import_avatar_gltf_bytes(&glb, "rig", 2.0, None, None).unwrap();
        assert_eq!(avatar.source_format, "glb");
        assert!(avatar.is_animated());
        assert_eq!(avatar.animation_name(), Some("wave"));
        assert!((avatar.duration_s() - 1.0).abs() < 1e-9);
        let t0 = avatar.posed_vertices_at(0.0).unwrap();
        let t1 = avatar.posed_vertices_at(1.0).unwrap();
        // Top vertices move with the chest joint by 0.5 m in x.
        assert!(
            (t1[2].x - t0[2].x - 0.5).abs() < 1e-6,
            "{:?} {:?}",
            t0[2],
            t1[2]
        );
        assert!((t0[0].x + 0.5).abs() < 1e-6);
        assert!((t1[0].x - t0[0].x).abs() < 1e-9);
        let pose = avatar.posed_at(0.5);
        assert!(!pose.is_animated());
        assert!((pose.vertices_m[2].x + 0.25).abs() < 1e-6);
        let collider = avatar.collider_at(&t1).unwrap();
        let mut center = Vec3::new(0.25, 1.0, 0.0);
        assert!(collider.project_out(&mut center, 0.004));
        // Static skinned import without animation.
        let static_glb = quad_glb(false);
        let static_avatar =
            import_avatar_gltf_bytes(&static_glb, "static", 2.0, None, None).unwrap();
        assert!(!static_avatar.is_animated());
        assert_eq!(static_avatar.vertices_m.len(), 4);
    }

    #[test]
    fn animated_glb_avatar_drapes_with_cloth_and_records_animation_frames() {
        use crate::sim::{simulate_with_frames, SimConfig};
        use crate::templates::{create_pattern, TemplateKind};
        let glb = quad_glb(true);
        let avatar = import_avatar_gltf_bytes(&glb, "rig", 1.78, None, None).unwrap();
        let pattern = create_pattern(TemplateKind::Panel, None);
        let config = SimConfig {
            avatar: true,
            imported_avatar: Some(avatar),
            steps: 12,
            spacing_mm: 60.0,
            iterations: 4,
            substeps: 1,
            ..SimConfig::default()
        };
        let result = simulate_with_frames(&pattern, &config, 6, |_| {}).unwrap();
        let avatar_mesh = result.avatar_mesh.as_ref().expect("avatar mesh stored");
        assert!(avatar_mesh.vertices_m.len() == 4);
        assert!(result.frames.len() >= 3);
        let first = result
            .frames
            .first()
            .unwrap()
            .body_positions_m
            .as_ref()
            .unwrap();
        let last = result
            .frames
            .last()
            .unwrap()
            .body_positions_m
            .as_ref()
            .unwrap();
        // The clip moves the top vertices; the timeline frames carry both body and cloth.
        assert!(
            (last[2].x - first[2].x).abs() > 0.01,
            "avatar did not animate"
        );
        assert!(result.frames.iter().all(|f| f.body_positions_m.is_some()));
    }

    #[test]
    fn example_avatars_load_and_animated_avatar_drapes_without_penetration() {
        use crate::sim::{simulate_with_frames, SimConfig};
        use crate::templates::{create_pattern, TemplateKind};
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples");
        let static_gltf = load_avatar_file(&dir.join("avatar-static.gltf"), 1.78).unwrap();
        assert_eq!(static_gltf.source_format, "gltf");
        assert!(!static_gltf.is_animated());
        assert!(static_gltf.vertices_m.len() > 200);
        assert!(static_gltf.triangles.len() > 400);
        let obj = load_avatar_file(&dir.join("avatar-body.obj"), 1.78).unwrap();
        assert_eq!(obj.source_format, "obj");
        assert_eq!(obj.vertices_m.len(), static_gltf.vertices_m.len());

        let animated =
            load_avatar_file_with_clip(&dir.join("avatar-rigged.glb"), 1.78, Some("sway")).unwrap();
        assert!(animated.is_animated());
        assert_eq!(animated.animation_name(), Some("sway"));
        assert!((animated.duration_s() - 2.0).abs() < 1e-9);
        let pattern = create_pattern(TemplateKind::Tshirt, None);
        let config = SimConfig {
            avatar: true,
            imported_avatar: Some(animated),
            steps: 24,
            spacing_mm: 60.0,
            iterations: 6,
            substeps: 1,
            ..SimConfig::default()
        };
        let result = simulate_with_frames(&pattern, &config, 8, |_| {}).unwrap();
        let mesh = result.avatar_mesh.as_ref().unwrap();
        assert_eq!(mesh.source_format, "glb");
        assert!(result.frames.len() >= 3);
        let first = result
            .frames
            .first()
            .unwrap()
            .body_positions_m
            .as_ref()
            .unwrap();
        let last = result
            .frames
            .last()
            .unwrap()
            .body_positions_m
            .as_ref()
            .unwrap();
        assert!(last
            .iter()
            .zip(first)
            .any(|(a, b)| (a.x - b.x).abs() > 0.02));
        // Cloth stays draped on the shoulders through the animation and never penetrates.
        assert!(result.summary.bounds_max_m.y > 1.45);
        assert!(result.summary.bounds_min_m.y > 0.85);
        let collider = mesh.collider().unwrap();
        for p in &result.positions_m {
            let mut q = *p;
            assert!(
                !collider.project_out(&mut q, 0.003),
                "cloth penetrated avatar"
            );
        }
    }
}
