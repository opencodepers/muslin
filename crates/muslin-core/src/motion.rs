//! Motion-capture import (BVH and ASCII FBX animation), retiming, and clip blending.
//!
//! Source clips keep named joint tracks with local rotations (quaternions `[x, y, z, w]`)
//! relative to each joint's rest orientation and local translations in metres. Retiming
//! resamples a clip with a speed factor, start offset, optional output duration, and output
//! frame rate. Blending matches joints by normalized name and interpolates with quaternion
//! slerp. [`retarget_motion_to_rig`] maps a source clip onto the generated Muslin rig by joint
//! name and stores it as a [`RigClip`] so the existing transport and export paths can use it.
//!
//! Limits: BVH covers the standard HIERARCHY/MOTION format. FBX import covers ASCII FBX 7.x
//! animation curves (Lcl Rotation / Lcl Translation on animated `Model` nodes); binary FBX is
//! rejected with a clear error. FBX key times are converted from FBX ticks to seconds with
//! linear resampling onto a common key grid.

use crate::error::{MuslinError, Result};
use crate::rig::{RigClip, RigData, RigTrack};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::fs;
use std::path::Path;

/// FBX time units per second (KTime ticks).
const FBX_TICKS_PER_SECOND: f64 = 46_186_158_000.0;

/// One named joint track from a motion clip.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct MotionJointTrack {
    /// Source joint name.
    pub joint: String,
    /// Local rotation quaternions `[x, y, z, w]`, one per clip time.
    pub rotations: Vec<[f64; 4]>,
    /// Optional local translation keys in metres, one per clip time.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub translations: Vec<[f64; 3]>,
}

/// A motion-capture clip with named joint tracks and a shared time grid.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct MotionClip {
    /// Clip name.
    pub name: String,
    /// Source format: `bvh` or `fbx`.
    pub source_format: String,
    /// Number of joints in the source hierarchy (before mapping to a rig).
    pub source_joint_count: usize,
    /// Number of source frames.
    pub source_frame_count: usize,
    /// Source sampling rate in frames per second.
    pub fps: f64,
    /// Clip duration in seconds (`times_s` last value).
    pub duration_s: f64,
    /// Source joint names in hierarchy order.
    pub joint_names: Vec<String>,
    /// Key times in seconds.
    pub times_s: Vec<f64>,
    /// Named joint tracks keyed at `times_s`.
    pub tracks: Vec<MotionJointTrack>,
}

/// Retiming controls for a motion clip or rig clip.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct MotionRetime {
    /// Playback speed multiplier (2.0 is twice as fast). Must be finite and positive.
    pub speed: f64,
    /// Source start offset in seconds. Must be finite and non-negative.
    pub start_s: f64,
    /// Optional output duration in seconds. `None` uses `(duration - start) / speed`.
    pub duration_s: Option<f64>,
    /// Output sampling rate in frames per second (1..=240).
    pub sample_fps: f64,
}

impl Default for MotionRetime {
    fn default() -> Self {
        Self {
            speed: 1.0,
            start_s: 0.0,
            duration_s: None,
            sample_fps: 30.0,
        }
    }
}

impl MotionRetime {
    /// Validate retime values.
    pub fn validate(&self) -> Result<()> {
        if !self.speed.is_finite() || self.speed <= 0.0 || self.speed > 100.0 {
            return Err(motion_error(
                "motion retime speed must be finite and in (0, 100]",
            ));
        }
        if !self.start_s.is_finite() || self.start_s < 0.0 {
            return Err(motion_error(
                "motion retime start_s must be finite and non-negative",
            ));
        }
        if let Some(duration) = self.duration_s {
            if !duration.is_finite() || duration <= 0.0 || duration > 3600.0 {
                return Err(motion_error(
                    "motion retime duration_s must be finite and in (0, 3600]",
                ));
            }
        }
        if !self.sample_fps.is_finite() || !(1.0..=240.0).contains(&self.sample_fps) {
            return Err(motion_error(
                "motion retime sample_fps must be finite and in [1, 240]",
            ));
        }
        Ok(())
    }
}

fn motion_error(message: impl Into<String>) -> MuslinError {
    MuslinError::InvalidPattern(format!("motion: {}", message.into()))
}

/// Clip duration in seconds, or 0 when there are fewer than two keys.
pub fn rig_clip_duration(clip: &RigClip) -> f64 {
    match (clip.times_s.first(), clip.times_s.last()) {
        (Some(first), Some(last)) => (last - first).max(0.0),
        _ => 0.0,
    }
}

/// Clip duration in seconds, computed from its time grid.
pub fn motion_clip_duration(clip: &MotionClip) -> f64 {
    match (clip.times_s.first(), clip.times_s.last()) {
        (Some(first), Some(last)) => (last - first).max(0.0),
        _ => 0.0,
    }
}

// ---------------------------------------------------------------------------
// Quaternion helpers
// ---------------------------------------------------------------------------

const Q_IDENTITY: [f64; 4] = [0.0, 0.0, 0.0, 1.0];

fn q_normalize(q: [f64; 4]) -> [f64; 4] {
    let n = (q[0] * q[0] + q[1] * q[1] + q[2] * q[2] + q[3] * q[3]).sqrt();
    if !n.is_finite() || n < 1e-12 {
        Q_IDENTITY
    } else {
        [q[0] / n, q[1] / n, q[2] / n, q[3] / n]
    }
}

fn q_mul(a: [f64; 4], b: [f64; 4]) -> [f64; 4] {
    [
        a[3] * b[0] + a[0] * b[3] + a[1] * b[2] - a[2] * b[1],
        a[3] * b[1] - a[0] * b[2] + a[1] * b[3] + a[2] * b[0],
        a[3] * b[2] + a[0] * b[1] - a[1] * b[0] + a[2] * b[3],
        a[3] * b[3] - a[0] * b[0] - a[1] * b[1] - a[2] * b[2],
    ]
}

fn q_axis_angle(axis: [f64; 3], angle_rad: f64) -> [f64; 4] {
    let n = (axis[0] * axis[0] + axis[1] * axis[1] + axis[2] * axis[2]).sqrt();
    if n < 1e-12 {
        return Q_IDENTITY;
    }
    let half = angle_rad * 0.5;
    let s = half.sin() / n;
    q_normalize([axis[0] * s, axis[1] * s, axis[2] * s, half.cos()])
}

fn q_slerp(a: [f64; 4], b: [f64; 4], t: f64) -> [f64; 4] {
    let mut a = q_normalize(a);
    let mut b = q_normalize(b);
    let mut dot = a[0] * b[0] + a[1] * b[1] + a[2] * b[2] + a[3] * b[3];
    if dot < 0.0 {
        dot = -dot;
        for value in &mut b {
            *value = -*value;
        }
    }
    if dot > 0.9995 {
        let out = [
            a[0] + (b[0] - a[0]) * t,
            a[1] + (b[1] - a[1]) * t,
            a[2] + (b[2] - a[2]) * t,
            a[3] + (b[3] - a[3]) * t,
        ];
        return q_normalize(out);
    }
    let theta = dot.clamp(-1.0, 1.0).acos();
    let sin_theta = theta.sin();
    let wa = ((1.0 - t) * theta).sin() / sin_theta;
    let wb = (t * theta).sin() / sin_theta;
    a = q_normalize(a);
    b = q_normalize(b);
    q_normalize([
        a[0] * wa + b[0] * wb,
        a[1] * wa + b[1] * wb,
        a[2] * wa + b[2] * wb,
        a[3] * wa + b[3] * wb,
    ])
}

/// Build a quaternion from Euler angles in degrees, applied in the given axis order.
/// For example `order = ['X', 'Y', 'Z']` applies the X rotation, then Y, then Z (extrinsic
/// composition `qz * qy * qx`).
fn euler_quat(angles_deg: [f64; 3], order: &[char; 3]) -> [f64; 4] {
    let mut q = Q_IDENTITY;
    for &axis in order {
        let angle = match axis {
            'X' | 'x' => angles_deg[0],
            'Y' | 'y' => angles_deg[1],
            'Z' | 'z' => angles_deg[2],
            _ => 0.0,
        }
        .to_radians();
        let axis_vec = match axis {
            'X' | 'x' => [1.0, 0.0, 0.0],
            'Y' | 'y' => [0.0, 1.0, 0.0],
            'Z' | 'z' => [0.0, 0.0, 1.0],
            _ => [0.0, 0.0, 1.0],
        };
        q = q_mul(q, q_axis_angle(axis_vec, angle));
    }
    q_normalize(q)
}

fn lerp_vec3(a: [f64; 3], b: [f64; 3], t: f64) -> [f64; 3] {
    [
        a[0] + (b[0] - a[0]) * t,
        a[1] + (b[1] - a[1]) * t,
        a[2] + (b[2] - a[2]) * t,
    ]
}

fn sample_vec3_at(keys: &[[f64; 3]], times: &[f64], t: f64) -> [f64; 3] {
    if keys.is_empty() {
        return [0.0, 0.0, 0.0];
    }
    if keys.len() == 1 || times.len() < 2 {
        return keys[0];
    }
    let n = keys.len().min(times.len());
    let (i, alpha) = locate(times, t, n);
    let a = keys[i];
    let b = keys[(i + 1).min(n - 1)];
    lerp_vec3(a, b, alpha)
}

fn sample_quat_at(keys: &[[f64; 4]], times: &[f64], t: f64) -> [f64; 4] {
    if keys.is_empty() {
        return Q_IDENTITY;
    }
    if keys.len() == 1 || times.len() < 2 {
        return q_normalize(keys[0]);
    }
    let n = keys.len().min(times.len());
    let (i, alpha) = locate(times, t, n);
    let a = keys[i];
    let b = keys[(i + 1).min(n - 1)];
    q_slerp(a, b, alpha)
}

fn locate(times: &[f64], t: f64, key_count: usize) -> (usize, f64) {
    let last = key_count.min(times.len()).saturating_sub(1);
    if last == 0 {
        return (0, 0.0);
    }
    if t <= times[0] {
        return (0, 0.0);
    }
    if t >= times[last] {
        return (last, 0.0);
    }
    let mut lo = 0usize;
    let mut hi = last;
    while hi - lo > 1 {
        let mid = (lo + hi) / 2;
        if times[mid] <= t {
            lo = mid;
        } else {
            hi = mid;
        }
    }
    let span = (times[hi] - times[lo]).max(1e-12);
    (lo, ((t - times[lo]) / span).clamp(0.0, 1.0))
}

fn timestamp_ok(value: f64) -> bool {
    value.is_finite()
}

fn validate_clip(clip: &MotionClip) -> Result<()> {
    if clip.name.trim().is_empty() {
        return Err(motion_error("clip name must not be empty"));
    }
    if clip.times_s.len() < 2 {
        return Err(motion_error(format!(
            "clip '{}' must have at least two keys",
            clip.name
        )));
    }
    if !clip.fps.is_finite() || clip.fps <= 0.0 {
        return Err(motion_error("clip fps must be finite and positive"));
    }
    if clip.times_s.iter().any(|t| !timestamp_ok(*t)) {
        return Err(motion_error("clip has a non-finite key time"));
    }
    for track in &clip.tracks {
        if track.joint.trim().is_empty() {
            return Err(motion_error("clip has a track with an empty joint name"));
        }
        if track.rotations.len() != clip.times_s.len() {
            return Err(motion_error(format!(
                "track '{}' has {} rotation keys but clip has {} times",
                track.joint,
                track.rotations.len(),
                clip.times_s.len()
            )));
        }
        if !track.translations.is_empty() && track.translations.len() != clip.times_s.len() {
            return Err(motion_error(format!(
                "track '{}' has {} translation keys but clip has {} times",
                track.joint,
                track.translations.len(),
                clip.times_s.len()
            )));
        }
        if track
            .rotations
            .iter()
            .any(|q| q.iter().any(|v| !v.is_finite()))
            || track
                .translations
                .iter()
                .any(|v| v.iter().any(|x| !x.is_finite()))
        {
            return Err(motion_error(format!(
                "track '{}' has a non-finite value",
                track.joint
            )));
        }
    }
    if clip.tracks.is_empty() {
        return Err(motion_error("clip has no joint tracks"));
    }
    Ok(())
}

// ---------------------------------------------------------------------------
// BVH import
// ---------------------------------------------------------------------------

#[derive(Clone, Debug)]
#[allow(dead_code)]
struct BvhJoint {
    name: String,
    parent: Option<usize>,
    offset: [f64; 3],
    channels: Vec<String>,
    channel_start: usize,
}

fn parse_bvh_channels(line: &str) -> Result<Vec<String>> {
    let rest = line
        .strip_prefix("CHANNELS")
        .ok_or_else(|| motion_error("expected CHANNELS"))?
        .trim();
    let mut parts = rest.split_whitespace();
    let count: usize = parts
        .next()
        .ok_or_else(|| motion_error("CHANNELS is missing its count"))?
        .parse()
        .map_err(|_| motion_error("CHANNELS count is not a number"))?;
    let channels: Vec<String> = parts.map(|s| s.to_owned()).collect();
    if channels.len() != count {
        return Err(motion_error(format!(
            "CHANNELS declares {count} channels but lists {}",
            channels.len()
        )));
    }
    for channel in &channels {
        let lower = channel.to_ascii_lowercase();
        let known = matches!(
            lower.as_str(),
            "xposition" | "yposition" | "zposition" | "xrotation" | "yrotation" | "zrotation"
        );
        if !known {
            return Err(motion_error(format!("unsupported BVH channel '{channel}'")));
        }
    }
    Ok(channels)
}

fn parse_offset(line: &str) -> Result<[f64; 3]> {
    let rest = line
        .strip_prefix("OFFSET")
        .ok_or_else(|| motion_error("expected OFFSET"))?
        .trim();
    let values: Vec<f64> = rest
        .split_whitespace()
        .map(|part| {
            part.parse::<f64>()
                .map_err(|_| motion_error(format!("invalid OFFSET value '{part}'")))
        })
        .collect::<Result<Vec<_>>>()?;
    if values.len() != 3 || values.iter().any(|v| !v.is_finite()) {
        return Err(motion_error("OFFSET needs three finite values"));
    }
    Ok([values[0], values[1], values[2]])
}

struct LineCursor<'a> {
    lines: Vec<&'a str>,
    pos: usize,
}

#[allow(dead_code)]
impl<'a> LineCursor<'a> {
    fn new(text: &'a str) -> Self {
        Self {
            lines: text.lines().map(str::trim).collect(),
            pos: 0,
        }
    }

    fn next(&mut self) -> Option<&'a str> {
        while self.pos < self.lines.len() {
            let line = self.lines[self.pos];
            self.pos += 1;
            if !line.is_empty() {
                return Some(line);
            }
        }
        None
    }

    fn peek(&self) -> Option<&'a str> {
        let mut pos = self.pos;
        while pos < self.lines.len() {
            let line = self.lines[pos];
            if !line.is_empty() {
                return Some(line);
            }
            pos += 1;
        }
        None
    }
}

fn parse_bvh_joint(
    cursor: &mut LineCursor<'_>,
    header: &str,
    parent: Option<usize>,
    joints: &mut Vec<BvhJoint>,
) -> Result<()> {
    let name = header
        .split_whitespace()
        .nth(1)
        .ok_or_else(|| motion_error("BVH ROOT/JOINT is missing a name"))?
        .to_owned();
    let index = joints.len();
    joints.push(BvhJoint {
        name,
        parent,
        offset: [0.0, 0.0, 0.0],
        channels: Vec::new(),
        channel_start: 0,
    });
    let open = cursor
        .next()
        .ok_or_else(|| motion_error("unexpected end of BVH before '{'"))?;
    if open != "{" {
        return Err(motion_error(format!(
            "expected '{{' after BVH joint header, found '{open}'"
        )));
    }
    loop {
        let line = cursor
            .next()
            .ok_or_else(|| motion_error("unexpected end of BVH inside hierarchy"))?;
        if line == "}" {
            break;
        }
        let upper = line.to_ascii_uppercase();
        if upper.starts_with("OFFSET") {
            joints[index].offset = parse_offset(line)?;
        } else if upper.starts_with("CHANNELS") {
            joints[index].channels = parse_bvh_channels(line)?;
        } else if upper.starts_with("JOINT") {
            parse_bvh_joint(cursor, line, Some(index), joints)?;
        } else if upper.starts_with("END SITE") || upper.starts_with("END") {
            // End Site block is skipped.
            let end_open = cursor
                .next()
                .ok_or_else(|| motion_error("unexpected end of BVH in End Site"))?;
            if end_open != "{" {
                return Err(motion_error("expected '{' after End Site"));
            }
            loop {
                let inner = cursor
                    .next()
                    .ok_or_else(|| motion_error("unexpected end of BVH in End Site"))?;
                if inner == "}" {
                    break;
                }
            }
        } else {
            return Err(motion_error(format!(
                "unexpected BVH hierarchy line '{line}'"
            )));
        }
    }
    Ok(())
}

/// Import a BVH motion-capture clip.
pub fn import_bvh_motion(text: &str, name: &str) -> Result<MotionClip> {
    let mut cursor = LineCursor::new(text);
    let first = cursor
        .next()
        .ok_or_else(|| motion_error("BVH file is empty"))?;
    if !first.eq_ignore_ascii_case("HIERARCHY") {
        return Err(motion_error("BVH file must start with HIERARCHY"));
    }
    let root_line = cursor
        .next()
        .ok_or_else(|| motion_error("BVH file has no ROOT joint"))?;
    if !root_line.to_ascii_uppercase().starts_with("ROOT") {
        return Err(motion_error("BVH hierarchy must start with ROOT"));
    }
    let mut joints = Vec::new();
    parse_bvh_joint(&mut cursor, root_line, None, &mut joints)?;
    let motion_line = cursor
        .next()
        .ok_or_else(|| motion_error("BVH file has no MOTION section"))?;
    if !motion_line.eq_ignore_ascii_case("MOTION") {
        return Err(motion_error("expected MOTION after BVH hierarchy"));
    }
    let frames_line = cursor
        .next()
        .ok_or_else(|| motion_error("BVH MOTION has no Frames line"))?;
    let frames: usize = frames_line
        .strip_prefix("Frames:")
        .ok_or_else(|| motion_error("expected 'Frames:' in BVH MOTION"))?
        .trim()
        .parse()
        .map_err(|_| motion_error("BVH Frames is not a number"))?;
    if frames < 2 {
        return Err(motion_error("BVH must contain at least two frames"));
    }
    let time_line = cursor
        .next()
        .ok_or_else(|| motion_error("BVH MOTION has no Frame Time line"))?;
    let frame_time: f64 = time_line
        .strip_prefix("Frame Time:")
        .ok_or_else(|| motion_error("expected 'Frame Time:' in BVH MOTION"))?
        .trim()
        .parse()
        .map_err(|_| motion_error("BVH Frame Time is not a number"))?;
    if !frame_time.is_finite() || frame_time <= 0.0 {
        return Err(motion_error("BVH Frame Time must be finite and positive"));
    }
    // Channel layout.
    let mut offset = 0usize;
    for joint in &mut joints {
        joint.channel_start = offset;
        offset += joint.channels.len();
    }
    let floats_per_frame = offset;
    if floats_per_frame == 0 {
        return Err(motion_error("BVH hierarchy has no animation channels"));
    }
    // Read all frame numbers from the remaining text lines.
    let mut numbers: Vec<f64> = Vec::with_capacity(frames * floats_per_frame);
    while let Some(line) = cursor.next() {
        for token in line.split_whitespace() {
            let value: f64 = token
                .parse()
                .map_err(|_| motion_error(format!("invalid BVH motion value '{token}'")))?;
            if !value.is_finite() {
                return Err(motion_error("BVH motion contains a non-finite value"));
            }
            numbers.push(value);
        }
    }
    let expected = frames * floats_per_frame;
    if numbers.len() < expected {
        return Err(motion_error(format!(
            "BVH has {} motion values but {frames} frames x {floats_per_frame} channels need {expected}",
            numbers.len()
        )));
    }

    let fps = 1.0 / frame_time;
    let times_s: Vec<f64> = (0..frames).map(|i| i as f64 * frame_time).collect();
    let mut tracks = Vec::with_capacity(joints.len());
    for (joint_index, joint) in joints.iter().enumerate() {
        if joint.channels.is_empty() {
            continue;
        }
        let mut rotations = Vec::with_capacity(frames);
        let mut translations = Vec::with_capacity(frames);
        let has_position = joint
            .channels
            .iter()
            .any(|c| c.to_ascii_lowercase().ends_with("position"));
        // Rotation channels in the order they appear in CHANNELS.
        let mut rotation_axis_order: Vec<usize> = Vec::new();
        for channel in &joint.channels {
            let lower = channel.to_ascii_lowercase();
            if lower.ends_with("rotation") {
                let axis = match lower.chars().next() {
                    Some('x') => 0usize,
                    Some('y') => 1usize,
                    Some('z') => 2usize,
                    _ => continue,
                };
                rotation_axis_order.push(axis);
            }
        }
        for frame in 0..frames {
            let base = frame * floats_per_frame + joint.channel_start;
            let mut translation = joint.offset;
            let mut angles = [0.0f64; 3];
            let mut used_rotation = [false; 3];
            for (slot, channel) in joint.channels.iter().enumerate() {
                let value = numbers[base + slot];
                let lower = channel.to_ascii_lowercase();
                let axis = match lower.chars().next() {
                    Some('x') => 0usize,
                    Some('y') => 1usize,
                    Some('z') => 2usize,
                    _ => continue,
                };
                if lower.ends_with("position") {
                    translation[axis] += value;
                } else {
                    angles[axis] = value.to_radians();
                    used_rotation[axis] = true;
                }
            }
            let mut q = Q_IDENTITY;
            for &axis in &rotation_axis_order {
                if used_rotation[axis] {
                    let axis_vec = match axis {
                        0 => [1.0, 0.0, 0.0],
                        1 => [0.0, 1.0, 0.0],
                        _ => [0.0, 0.0, 1.0],
                    };
                    q = q_mul(q, q_axis_angle(axis_vec, angles[axis]));
                }
            }
            rotations.push(q_normalize(q));
            if has_position {
                translations.push(translation);
            }
        }
        // Only keep translation keys for the root or joints with position channels.
        if !has_position {
            translations.clear();
        }
        let _ = joint_index;
        tracks.push(MotionJointTrack {
            joint: joint.name.clone(),
            rotations,
            translations,
        });
    }
    if tracks.is_empty() {
        return Err(motion_error("BVH has no animated joints"));
    }
    let clip = MotionClip {
        name: if name.trim().is_empty() {
            "bvh_motion".to_owned()
        } else {
            name.to_owned()
        },
        source_format: "bvh".to_owned(),
        source_joint_count: joints.len(),
        source_frame_count: frames,
        fps,
        duration_s: times_s.last().copied().unwrap_or(0.0),
        joint_names: joints.iter().map(|j| j.name.clone()).collect(),
        times_s,
        tracks,
    };
    validate_clip(&clip)?;
    Ok(clip)
}

// ---------------------------------------------------------------------------
// ASCII FBX animation import
// ---------------------------------------------------------------------------

/// Extract a `{ ... }` block that starts at the first `{` at or after `start` in `text`.
fn brace_block(text: &str, start: usize) -> Option<(usize, usize)> {
    let open = text[start..].find('{')? + start;
    let mut depth = 0i32;
    for (offset, ch) in text[open..].char_indices() {
        match ch {
            '{' => depth += 1,
            '}' => {
                depth -= 1;
                if depth == 0 {
                    return Some((open, open + offset + 1));
                }
            }
            _ => {}
        }
    }
    None
}

/// Find all blocks with the given ASCII FBX header prefix (for example `Model:`).
/// Returns `(header_line, body_text)` pairs.
fn find_fbx_blocks<'a>(text: &'a str, prefix: &str) -> Vec<(&'a str, &'a str)> {
    let mut out = Vec::new();
    let mut search = 0usize;
    while let Some(found) = text[search..].find(prefix) {
        let at = search + found;
        // Must be at line start (after optional whitespace).
        let line_start = text[..at].rfind('\n').map_or(0, |i| i + 1);
        if !text[line_start..at].trim().is_empty() {
            search = at + prefix.len();
            continue;
        }
        let line_end = text[at..].find('\n').map_or(text.len(), |i| at + i);
        let header = &text[line_start..line_end];
        if let Some((open, close)) = brace_block(text, line_start) {
            out.push((header, &text[open + 1..close - 1]));
            search = close;
        } else {
            search = at + prefix.len();
        }
    }
    out
}

/// Split an FBX object header line into `(id, name)`, e.g.
/// `Model: 2000, "Model::Hips", "Null"` -> `(2000, "Hips")`.
fn parse_fbx_header(header: &str, kind: &str) -> Option<(u64, String)> {
    let header = header.trim_start();
    let rest = header.strip_prefix(&format!("{kind}:"))?.trim();
    let mut parts = rest.splitn(2, ',');
    let id_part = parts.next()?.trim();
    let id: u64 = id_part.parse().ok()?;
    let remainder = parts.next().unwrap_or("");
    let name = if let Some(start) = remainder.find('"') {
        let after = &remainder[start + 1..];
        let end = after.find('"').unwrap_or(after.len());
        after[..end].to_owned()
    } else {
        remainder.split(',').next().unwrap_or("").trim().to_owned()
    };
    let name = name
        .rsplit("::")
        .next()
        .unwrap_or(name.as_str())
        .trim()
        .to_owned();
    Some((id, name))
}

/// Parse the quoted-string/name field of an FBX `P:` line.
fn parse_property_line(line: &str) -> Option<(String, Vec<f64>)> {
    let rest = line.trim().strip_prefix("P:")?.trim();
    let mut tokens: Vec<String> = Vec::new();
    let mut current = String::new();
    let mut in_quotes = false;
    for ch in rest.chars() {
        match ch {
            '"' => in_quotes = !in_quotes,
            ',' if !in_quotes => {
                tokens.push(current.trim().to_owned());
                current.clear();
            }
            _ => current.push(ch),
        }
    }
    tokens.push(current.trim().to_owned());
    if tokens.is_empty() {
        return None;
    }
    let name = tokens[0].clone();
    let mut values = Vec::new();
    for token in tokens.iter().skip(4) {
        if let Ok(value) = token.parse::<f64>() {
            values.push(value);
        }
    }
    Some((name, values))
}

/// Parse an FBX numeric array property inside a block, e.g.
/// `KeyTime: *31 { a: 0,1539538600 }` or `KeyValueFloat: *3 { a: 1,2,3 }`.
fn extract_fbx_array(block: &str, key: &str) -> Option<Vec<f64>> {
    let start = block.find(key)?;
    let (open, close) = brace_block(block, start)?;
    let inner = &block[open + 1..close - 1];
    let inner = match inner.find("a:") {
        Some(at) => &inner[at + 2..],
        None => inner,
    };
    let mut out = Vec::new();
    let mut current = String::new();
    for ch in inner.chars() {
        if ch == ',' || ch.is_whitespace() {
            if !current.is_empty() {
                if let Ok(value) = current.parse::<f64>() {
                    out.push(value);
                }
                current.clear();
            }
        } else {
            current.push(ch);
        }
    }
    if !current.is_empty() {
        if let Ok(value) = current.parse::<f64>() {
            out.push(value);
        }
    }
    Some(out)
}

struct FbxCurve {
    times: Vec<f64>,
    values: Vec<f64>,
}

fn resample_curve(curve: &FbxCurve, times: &[f64]) -> Vec<f64> {
    times
        .iter()
        .map(|&t| {
            if curve.times.is_empty() {
                0.0
            } else if curve.times.len() == 1 || t <= curve.times[0] {
                curve.values[0]
            } else if let Some(last) = curve.times.len().checked_sub(1) {
                if t >= curve.times[last] {
                    curve.values[last]
                } else {
                    let idx = match curve.times.binary_search_by(|v| v.total_cmp(&t)) {
                        Ok(exact) => exact,
                        Err(insert) => insert.saturating_sub(1),
                    };
                    let next = (idx + 1).min(curve.times.len() - 1);
                    let span = (curve.times[next] - curve.times[idx]).max(1e-12);
                    let alpha = ((t - curve.times[idx]) / span).clamp(0.0, 1.0);
                    curve.values[idx] + (curve.values[next] - curve.values[idx]) * alpha
                }
            } else {
                0.0
            }
        })
        .collect()
}

/// Import an ASCII FBX animation clip. The importer reads animated `Model` nodes and their
/// `Lcl Translation` / `Lcl Rotation` curves.
pub fn import_fbx_motion(text: &str, name: &str) -> Result<MotionClip> {
    if text.trim_start().starts_with("Kaydara FBX Binary")
        || text.contains("Kaydara FBX Binary  \0")
    {
        return Err(motion_error(
            "binary FBX is not supported; export ASCII FBX 7.x animation instead",
        ));
    }
    if !text.contains("FBXHeaderExtension") && !text.contains("FBXVersion") {
        return Err(motion_error(
            "FBX motion import supports ASCII FBX only (missing FBXHeaderExtension)",
        ));
    }
    // Models and their default local properties.
    #[derive(Clone, Default)]
    struct ModelInfo {
        name: String,
        default_translation: [f64; 3],
        default_rotation: [f64; 3],
    }
    let mut models: BTreeMap<u64, ModelInfo> = BTreeMap::new();
    for (header, body) in find_fbx_blocks(text, "Model:") {
        let Some((id, model_name)) = parse_fbx_header(header, "Model") else {
            continue;
        };
        let mut info = ModelInfo {
            name: model_name,
            ..ModelInfo::default()
        };
        for line in body.lines() {
            let trimmed = line.trim();
            if let Some((prop, values)) = parse_property_line(trimmed) {
                if values.len() >= 3 {
                    if prop == "Lcl Translation" {
                        info.default_translation = [values[0], values[1], values[2]];
                    } else if prop == "Lcl Rotation" {
                        info.default_rotation = [values[0], values[1], values[2]];
                    }
                }
            }
        }
        models.insert(id, info);
    }
    if models.is_empty() {
        return Err(motion_error("FBX motion file has no Model nodes"));
    }
    // Curve nodes.
    #[allow(dead_code)]
    struct CurveNodeInfo {
        defaults: [f64; 3],
    }
    let mut curve_nodes: BTreeMap<u64, CurveNodeInfo> = BTreeMap::new();
    for (header, body) in find_fbx_blocks(text, "AnimationCurveNode:") {
        let Some((id, _)) = parse_fbx_header(header, "AnimationCurveNode") else {
            continue;
        };
        let mut defaults = [0.0f64; 3];
        for line in body.lines() {
            let trimmed = line.trim();
            if let Some((prop, values)) = parse_property_line(trimmed) {
                if values.is_empty() {
                    continue;
                }
                match prop.as_str() {
                    "d|X" => defaults[0] = values[0],
                    "d|Y" => defaults[1] = values[0],
                    "d|Z" => defaults[2] = values[0],
                    _ => {}
                }
            }
        }
        curve_nodes.insert(id, CurveNodeInfo { defaults });
    }
    // Curves.
    let mut curves: BTreeMap<u64, FbxCurve> = BTreeMap::new();
    for (header, body) in find_fbx_blocks(text, "AnimationCurve:") {
        let Some((id, _)) = parse_fbx_header(header, "AnimationCurve") else {
            continue;
        };
        let keys = extract_fbx_array(body, "KeyTime:").unwrap_or_default();
        let values = extract_fbx_array(body, "KeyValueFloat:").unwrap_or_default();
        let len = keys.len().min(values.len());
        if len == 0 {
            continue;
        }
        let times: Vec<f64> = keys[..len]
            .iter()
            .map(|tick| tick / FBX_TICKS_PER_SECOND)
            .collect();
        curves.insert(
            id,
            FbxCurve {
                times,
                values: values[..len].to_vec(),
            },
        );
    }
    if curves.is_empty() {
        return Err(motion_error(
            "FBX motion file has no AnimationCurve key data (is this an animated ASCII FBX?)",
        ));
    }
    // Connections: curve -> curve node axis, curve node -> model property.
    struct Target {
        model_id: u64,
        property: String,
    }
    // curve id -> (curve_node_id, axis)
    let mut curve_to_node: BTreeMap<u64, (u64, usize)> = BTreeMap::new();
    let mut node_to_target: BTreeMap<u64, Target> = BTreeMap::new();
    for line in text.lines() {
        let trimmed = line.trim();
        if !trimmed.starts_with("C:") {
            continue;
        }
        let rest = trimmed.trim_start_matches("C:").trim();
        let tokens: Vec<String> = split_fbx_csv(rest);
        if tokens.len() < 3 {
            continue;
        }
        let kind = tokens[0].trim_matches('"').to_owned();
        let Ok(child) = tokens[1].parse::<u64>() else {
            continue;
        };
        let Ok(parent) = tokens[2].parse::<u64>() else {
            continue;
        };
        if kind == "OP" {
            if tokens.len() >= 4 && curves.contains_key(&child) && curve_nodes.contains_key(&parent)
            {
                let axis = match tokens[3].trim_matches('"') {
                    "d|X" => Some(0usize),
                    "d|Y" => Some(1usize),
                    "d|Z" => Some(2usize),
                    _ => None,
                };
                if let Some(axis) = axis {
                    curve_to_node.insert(child, (parent, axis));
                }
            } else if tokens.len() >= 4
                && curve_nodes.contains_key(&child)
                && models.contains_key(&parent)
            {
                let property = tokens[3].trim_matches('"').to_owned();
                if property == "Lcl Translation" || property == "Lcl Rotation" {
                    node_to_target.insert(
                        child,
                        Target {
                            model_id: parent,
                            property,
                        },
                    );
                }
            }
        } else if kind == "OO" {
            // Some exporters connect curve directly to curve node with OO.
            if curves.contains_key(&child) && curve_nodes.contains_key(&parent) {
                // Axis is unknown; try the curve node name suffix T/R or fall back to X.
                curve_to_node.entry(child).or_insert((parent, 0));
            }
        }
    }
    // Collect per-model curves by property and axis.
    // model_id -> property -> [Option<FbxCurve>; 3]
    let mut model_curves: BTreeMap<u64, BTreeMap<String, [Option<FbxCurve>; 3]>> = BTreeMap::new();
    for (&curve_id, &(node_id, axis)) in &curve_to_node {
        let Some(target) = node_to_target.get(&node_id) else {
            continue;
        };
        let Some(curve) = curves.get(&curve_id) else {
            continue;
        };
        let entry = model_curves
            .entry(target.model_id)
            .or_default()
            .entry(target.property.clone())
            .or_insert_with(|| [None, None, None]);
        entry[axis] = Some(FbxCurve {
            times: curve.times.clone(),
            values: curve.values.clone(),
        });
    }
    if model_curves.is_empty() {
        return Err(motion_error(
            "FBX motion file has animation curves but none are connected to a Model property",
        ));
    }
    // Union key times across all curves (in seconds), normalized so the clip starts at 0.
    let mut time_set: Vec<f64> = Vec::new();
    for props in model_curves.values() {
        for axes in props.values() {
            for curve in axes.iter().flatten() {
                time_set.extend_from_slice(&curve.times);
            }
        }
    }
    time_set.sort_by(|a, b| a.total_cmp(b));
    time_set.dedup_by(|a, b| (*a - *b).abs() < 1e-6);
    if time_set.len() < 2 {
        return Err(motion_error("FBX motion needs at least two key times"));
    }
    let start_time = time_set[0];
    let times_s: Vec<f64> = time_set.iter().map(|t| t - start_time).collect();
    let duration_s = times_s.last().copied().unwrap_or(0.0);
    let frame_count = times_s.len();
    let dt = if frame_count > 1 {
        duration_s / (frame_count - 1) as f64
    } else {
        1.0 / 30.0
    };
    let fps = if dt > 1e-9 { 1.0 / dt } else { 30.0 };

    // Unit scale: FBX default unit is centimetres (UnitScaleFactor 100).
    let unit_scale = text
        .lines()
        .find_map(|line| {
            let trimmed = line.trim();
            if trimmed.starts_with("P: \"UnitScaleFactor\"") {
                trimmed.rsplit(',').next()?.trim().parse::<f64>().ok()
            } else {
                None
            }
        })
        .unwrap_or(100.0);
    let to_metres = unit_scale / 100.0;

    let mut joint_names: Vec<String> = Vec::new();
    let mut tracks: Vec<MotionJointTrack> = Vec::new();
    for (&model_id, props) in &model_curves {
        let Some(model) = models.get(&model_id) else {
            continue;
        };
        let mut rotations = Vec::with_capacity(frame_count);
        let mut translations = Vec::with_capacity(frame_count);
        let has_translation = props.contains_key("Lcl Translation");
        let rotation_axes = props.get("Lcl Rotation");
        for frame in 0..frame_count {
            let mut angles = model.default_rotation;
            if let Some(axes) = rotation_axes {
                for (axis, curve) in axes.iter().enumerate() {
                    if let Some(curve) = curve {
                        angles[axis] = resample_curve(curve, &time_set)[frame];
                    }
                }
            }
            rotations.push(euler_quat(angles, &['X', 'Y', 'Z']));
            if has_translation {
                let mut translation = model.default_translation;
                if let Some(axes) = props.get("Lcl Translation") {
                    for (axis, curve) in axes.iter().enumerate() {
                        if let Some(curve) = curve {
                            translation[axis] = resample_curve(curve, &time_set)[frame];
                        }
                    }
                }
                translations.push([
                    translation[0] * to_metres,
                    translation[1] * to_metres,
                    translation[2] * to_metres,
                ]);
            }
        }
        joint_names.push(model.name.clone());
        tracks.push(MotionJointTrack {
            joint: model.name.clone(),
            rotations,
            translations,
        });
    }
    let stack_name = find_fbx_blocks(text, "AnimationStack:")
        .first()
        .and_then(|(header, _)| parse_fbx_header(header, "AnimationStack"))
        .map(|(_, stack)| stack)
        .filter(|s| !s.trim().is_empty());
    let clip_name = if name.trim().is_empty() {
        stack_name.unwrap_or_else(|| "fbx_motion".to_owned())
    } else {
        name.to_owned()
    };
    let clip = MotionClip {
        name: clip_name,
        source_format: "fbx".to_owned(),
        source_joint_count: models.len(),
        source_frame_count: frame_count,
        fps,
        duration_s,
        joint_names,
        times_s,
        tracks,
    };
    validate_clip(&clip)?;
    Ok(clip)
}

fn split_fbx_csv(rest: &str) -> Vec<String> {
    let mut tokens = Vec::new();
    let mut current = String::new();
    let mut in_quotes = false;
    for ch in rest.chars() {
        match ch {
            '"' => {
                in_quotes = !in_quotes;
                current.push(ch);
            }
            ',' if !in_quotes => {
                tokens.push(current.trim().to_owned());
                current.clear();
            }
            _ => current.push(ch),
        }
    }
    tokens.push(current.trim().to_owned());
    tokens
}

/// Import a motion clip from a `.bvh` or `.fbx` file.
pub fn import_motion_file(path: &Path, name: Option<&str>) -> Result<MotionClip> {
    let extension = path
        .extension()
        .and_then(|ext| ext.to_str())
        .map(str::to_ascii_lowercase)
        .unwrap_or_default();
    let text = fs::read_to_string(path).map_err(|err| {
        motion_error(format!(
            "could not read motion file '{}': {err}",
            path.display()
        ))
    })?;
    let default_name = path
        .file_stem()
        .and_then(|stem| stem.to_str())
        .filter(|stem| !stem.trim().is_empty())
        .unwrap_or("motion");
    let clip_name = name.unwrap_or(default_name);
    match extension.as_str() {
        "bvh" => import_bvh_motion(&text, clip_name),
        "fbx" => import_fbx_motion(&text, clip_name),
        other => Err(motion_error(format!(
            "unsupported motion file extension '.{other}' (expected .bvh or .fbx)"
        ))),
    }
}

// ---------------------------------------------------------------------------
// Retime and blend
// ---------------------------------------------------------------------------

fn retime_times(clip: &MotionClip, retime: &MotionRetime) -> Result<(Vec<f64>, f64)> {
    retime.validate()?;
    validate_clip(clip)?;
    let source_span = (clip.duration_s - retime.start_s).max(1e-6);
    let out_duration = retime
        .duration_s
        .unwrap_or((source_span / retime.speed).max(1.0 / retime.sample_fps));
    if !out_duration.is_finite() || out_duration <= 0.0 {
        return Err(motion_error("retimed clip duration must be positive"));
    }
    let intervals = ((out_duration * retime.sample_fps).ceil() as usize).max(1);
    let times: Vec<f64> = (0..=intervals)
        .map(|i| {
            let t = i as f64 / retime.sample_fps;
            t.min(out_duration)
        })
        .collect();
    let mut times = times;
    if times.last().copied().unwrap_or(0.0) < out_duration - 1e-9 {
        times.push(out_duration);
    }
    if times.len() < 2 {
        times.push(out_duration.max(1.0 / retime.sample_fps));
    }
    Ok((times, out_duration))
}

/// Retime a motion clip: speed, start offset, optional output duration, and output frame rate.
pub fn retime_motion_clip(clip: &MotionClip, retime: &MotionRetime) -> Result<MotionClip> {
    validate_clip(clip)?;
    let (times_s, out_duration) = retime_times(clip, retime)?;
    let source_times: Vec<f64> = times_s
        .iter()
        .map(|t| (retime.start_s + t * retime.speed).clamp(0.0, clip.duration_s))
        .collect();
    let mut tracks = Vec::with_capacity(clip.tracks.len());
    for track in &clip.tracks {
        let rotations: Vec<[f64; 4]> = source_times
            .iter()
            .map(|&t| sample_quat_at(&track.rotations, &clip.times_s, t))
            .collect();
        let translations: Vec<[f64; 3]> = if track.translations.is_empty() {
            Vec::new()
        } else {
            source_times
                .iter()
                .map(|&t| sample_vec3_at(&track.translations, &clip.times_s, t))
                .collect()
        };
        tracks.push(MotionJointTrack {
            joint: track.joint.clone(),
            rotations,
            translations,
        });
    }
    let sample_fps = retime.sample_fps;
    let clip_out = MotionClip {
        name: clip.name.clone(),
        source_format: clip.source_format.clone(),
        source_joint_count: clip.source_joint_count,
        source_frame_count: times_s.len(),
        fps: sample_fps,
        duration_s: out_duration,
        joint_names: clip.joint_names.clone(),
        times_s,
        tracks,
    };
    validate_clip(&clip_out)?;
    Ok(clip_out)
}

fn normalized_joint_name(name: &str) -> String {
    let lowered = name.to_ascii_lowercase();
    let cleaned: String = lowered
        .chars()
        .filter(|ch| ch.is_ascii_alphanumeric())
        .collect();
    let mut out = cleaned.as_str();
    for prefix in ["mixamorig", "armature", "bip01", "rig"] {
        if let Some(rest) = out.strip_prefix(prefix) {
            if !rest.is_empty() {
                out = rest;
            }
        }
    }
    out.to_owned()
}

fn common_grid(a: &[f64], b: &[f64]) -> Vec<f64> {
    let mut times: Vec<f64> = a.iter().chain(b.iter()).copied().collect();
    times.sort_by(|x, y| x.total_cmp(y));
    times.dedup_by(|x, y| (*x - *y).abs() < 1e-6);
    if times.len() == 1 {
        times.push(times[0] + 1.0);
    }
    times
}

/// Blend two motion clips. Joints are matched by normalized name; the output stays at the
/// grid union of both clips (or a regular grid when neither has keys) with `weight` in `[0, 1]`.
pub fn blend_motion_clips(
    a: &MotionClip,
    b: &MotionClip,
    weight: f64,
    name: &str,
) -> Result<MotionClip> {
    if !weight.is_finite() || !(0.0..=1.0).contains(&weight) {
        return Err(motion_error("blend weight must be finite and in [0, 1]"));
    }
    validate_clip(a)?;
    validate_clip(b)?;
    let times_s = common_grid(&a.times_s, &b.times_s);
    let duration_s = a.duration_s.max(b.duration_s);
    let fps = a.fps.max(b.fps);
    let mut names: Vec<String> = Vec::new();
    let mut by_norm: BTreeMap<String, (Option<usize>, Option<usize>)> = BTreeMap::new();
    for (index, track) in a.tracks.iter().enumerate() {
        let key = normalized_joint_name(&track.joint);
        by_norm.entry(key.clone()).or_insert((None, None)).0 = Some(index);
        if !names.iter().any(|n| normalized_joint_name(n) == key) {
            names.push(track.joint.clone());
        }
    }
    for (index, track) in b.tracks.iter().enumerate() {
        let key = normalized_joint_name(&track.joint);
        let entry = by_norm.entry(key.clone()).or_insert((None, None));
        entry.1 = Some(index);
        if !names.iter().any(|n| normalized_joint_name(n) == key) {
            names.push(track.joint.clone());
        }
    }
    let mut tracks = Vec::new();
    for key in by_norm.keys() {
        let (a_idx, b_idx) = by_norm[key];
        let a_track = a_idx.and_then(|i| a.tracks.get(i));
        let b_track = b_idx.and_then(|i| b.tracks.get(i));
        let joint = b_track
            .or(a_track)
            .map(|t| t.joint.clone())
            .unwrap_or_else(|| key.clone());
        let mut rotations = Vec::with_capacity(times_s.len());
        for &t in &times_s {
            let qa = a_track
                .map(|track| sample_quat_at(&track.rotations, &a.times_s, t))
                .unwrap_or(Q_IDENTITY);
            let qb = b_track
                .map(|track| sample_quat_at(&track.rotations, &b.times_s, t))
                .unwrap_or(Q_IDENTITY);
            rotations.push(q_slerp(qa, qb, weight));
        }
        let has_translation = a_track.is_some_and(|t| !t.translations.is_empty())
            || b_track.is_some_and(|t| !t.translations.is_empty());
        let translations = if has_translation {
            times_s
                .iter()
                .map(|&t| {
                    let ta = a_track
                        .filter(|track| !track.translations.is_empty())
                        .map(|track| sample_vec3_at(&track.translations, &a.times_s, t))
                        .unwrap_or([0.0, 0.0, 0.0]);
                    let tb = b_track
                        .filter(|track| !track.translations.is_empty())
                        .map(|track| sample_vec3_at(&track.translations, &b.times_s, t))
                        .unwrap_or([0.0, 0.0, 0.0]);
                    lerp_vec3(ta, tb, weight)
                })
                .collect()
        } else {
            Vec::new()
        };
        tracks.push(MotionJointTrack {
            joint,
            rotations,
            translations,
        });
    }
    let mut joint_names = a.joint_names.clone();
    for name in &b.joint_names {
        if !joint_names
            .iter()
            .any(|n| normalized_joint_name(n) == normalized_joint_name(name))
        {
            joint_names.push(name.clone());
        }
    }
    let clip = MotionClip {
        name: if name.trim().is_empty() {
            format!("{}_blend", a.name)
        } else {
            name.to_owned()
        },
        source_format: format!("blend({}+{})", a.source_format, b.source_format),
        source_joint_count: a.source_joint_count.max(b.source_joint_count),
        source_frame_count: times_s.len(),
        fps,
        duration_s,
        joint_names,
        times_s,
        tracks,
    };
    validate_clip(&clip)?;
    Ok(clip)
}

// ---------------------------------------------------------------------------
// Rig mapping
// ---------------------------------------------------------------------------

fn side_of(name: &str) -> Option<&'static str> {
    let lower = name.to_ascii_lowercase();
    let tokens: Vec<&str> = lower
        .split(|ch: char| !ch.is_ascii_alphanumeric())
        .filter(|t| !t.is_empty())
        .collect();
    let has_left = lower.contains("left")
        || tokens.iter().any(|t| *t == "l" || *t == "lf")
        || lower.ends_with(".l")
        || lower.ends_with("_l")
        || lower.starts_with("l_")
        || lower.starts_with("left");
    let has_right = lower.contains("right")
        || tokens.iter().any(|t| *t == "r" || *t == "rt")
        || lower.ends_with(".r")
        || lower.ends_with("_r")
        || lower.starts_with("r_")
        || lower.starts_with("right");
    // Mixamo-style names like LeftArm contain "left"; fallback prefix checks for names that
    // start directly with L/R followed by an uppercase letter in the original name.
    if !has_left && !has_right {
        let mut chars = name.chars();
        if let (Some(first), Some(second)) = (chars.next(), chars.next()) {
            if first.eq_ignore_ascii_case(&'l') && second.is_uppercase() {
                return Some("left");
            }
            if first.eq_ignore_ascii_case(&'r') && second.is_uppercase() {
                return Some("right");
            }
        }
    }
    if has_left && !has_right {
        Some("left")
    } else if has_right && !has_left {
        Some("right")
    } else {
        None
    }
}

fn rig_joint_target(source_name: &str, rig: &RigData) -> Option<usize> {
    let norm = normalized_joint_name(source_name);
    // Exact normalized match first.
    if let Some((index, _)) = rig
        .joints
        .iter()
        .enumerate()
        .find(|(_, joint)| normalized_joint_name(&joint.name) == norm)
    {
        return Some(index);
    }
    let find = |wanted: &str| rig.joints.iter().position(|joint| joint.name == wanted);
    let target: Option<&str> = if norm.contains("root")
        || norm.contains("hips")
        || norm == "hip"
        || norm.contains("pelvis")
    {
        Some("root")
    } else if norm.contains("upperchest") || norm.contains("chest") || norm.contains("torso") {
        Some("chest")
    } else if norm.contains("spine") || norm.contains("abdomen") || norm.contains("waist") {
        // spine2/spine3 map to chest; spine/spine1 to spine.
        if norm.chars().any(|ch| ch.is_ascii_digit()) && !norm.contains("1") {
            Some("chest")
        } else {
            Some("spine")
        }
    } else if norm.contains("neck") {
        Some("neck")
    } else if norm.contains("head") {
        Some("head")
    } else if norm.contains("forearm") || norm.contains("lowerarm") || norm.contains("elbow") {
        match side_of(source_name) {
            Some("left") => Some("left_forearm"),
            Some("right") => Some("right_forearm"),
            _ => None,
        }
    } else if norm.contains("upperarm")
        || norm.contains("uparm")
        || norm.contains("shoulder")
        || norm.contains("clavicle")
        || (norm.contains("arm") && !norm.contains("forearm"))
    {
        match side_of(source_name) {
            Some("left") => Some("left_upper_arm"),
            Some("right") => Some("right_upper_arm"),
            _ => None,
        }
    } else if norm.contains("upleg")
        || norm.contains("upperleg")
        || norm.contains("thigh")
        || norm.contains("upperlegs")
    {
        match side_of(source_name) {
            Some("left") => Some("left_thigh"),
            Some("right") => Some("right_thigh"),
            _ => None,
        }
    } else if norm.contains("shin")
        || norm.contains("calf")
        || norm.contains("lowerleg")
        || norm.contains("leg")
    {
        match side_of(source_name) {
            Some("left") => Some("left_shin"),
            Some("right") => Some("right_shin"),
            _ => None,
        }
    } else {
        None
    };
    target.and_then(find)
}

fn rig_height(rig: &RigData) -> f64 {
    let min = rig
        .joints
        .iter()
        .map(|j| j.rest_position_m[1])
        .fold(f64::INFINITY, f64::min);
    let max = rig
        .joints
        .iter()
        .map(|j| j.rest_position_m[1])
        .fold(f64::NEG_INFINITY, f64::max);
    if min.is_finite() && max.is_finite() {
        (max - min).max(0.1)
    } else {
        1.0
    }
}

/// Pair each source joint with a rig joint index (or `None` when no name rule matches).
pub fn motion_joint_mapping(clip: &MotionClip, rig: &RigData) -> Vec<(String, Option<usize>)> {
    clip.tracks
        .iter()
        .map(|track| (track.joint.clone(), rig_joint_target(&track.joint, rig)))
        .collect()
}

/// Retarget a motion clip onto a rig by matching joint names, retiming it first, and store
/// the resulting [`RigClip`] on the rig. Rotations are copied per mapped joint; root
/// translations are mapped from clip metres to rig-local metres around the rig rest root
/// (source human height assumed 1.70 m, scaled by rig joint height / 1.70).
pub fn retarget_motion_to_rig(
    rig: &mut RigData,
    clip: &MotionClip,
    retime: &MotionRetime,
    clip_name: Option<&str>,
) -> Result<RigClip> {
    let retimed = retime_motion_clip(clip, retime)?;
    let source_height = 1.70f64;
    let scale = rig_height(rig) / source_height;
    let mut mapped: BTreeMap<usize, RigTrack> = BTreeMap::new();
    for track in &retimed.tracks {
        let Some(rig_index) = rig_joint_target(&track.joint, rig) else {
            continue;
        };
        let entry = mapped.entry(rig_index).or_insert_with(|| RigTrack {
            joint: rig_index,
            rotations: Vec::new(),
            translations: Vec::new(),
        });
        // Prefer the first source track that maps to a rig joint; later ones only fill
        // translations if the earlier track had none.
        if entry.rotations.is_empty() {
            entry.rotations = track.rotations.clone();
            if !track.translations.is_empty() {
                let base = rig.joints[rig_index].local_translation_m;
                let first = track.translations[0];
                entry.translations = track
                    .translations
                    .iter()
                    .map(|t| {
                        [
                            base[0] + (t[0] - first[0]) * scale,
                            base[1] + (t[1] - first[1]) * scale,
                            base[2] + (t[2] - first[2]) * scale,
                        ]
                    })
                    .collect();
            }
        } else if entry.translations.is_empty() && !track.translations.is_empty() {
            let base = rig.joints[rig_index].local_translation_m;
            let first = track.translations[0];
            entry.translations = track
                .translations
                .iter()
                .map(|t| {
                    [
                        base[0] + (t[0] - first[0]) * scale,
                        base[1] + (t[1] - first[1]) * scale,
                        base[2] + (t[2] - first[2]) * scale,
                    ]
                })
                .collect();
        }
    }
    if mapped.is_empty() {
        return Err(motion_error(format!(
            "retargeting clip '{}' matched no rig joints; use BVH/FBX names such as Hips, Spine, LeftUpperArm, LeftUpLeg",
            clip.name
        )));
    }
    let name = clip_name
        .map(str::to_owned)
        .unwrap_or_else(|| clip.name.clone());
    let rig_clip = RigClip {
        name: name.clone(),
        times_s: retimed.times_s.clone(),
        tracks: mapped.into_values().collect(),
        easings: Vec::new(),
    };
    if let Some(existing) = rig.clips.iter_mut().find(|existing| existing.name == name) {
        *existing = rig_clip.clone();
    } else {
        rig.clips.push(rig_clip.clone());
    }
    Ok(rig_clip)
}

/// Blend two rig clips by joint index on the union of their key times.
pub fn blend_rig_clips(a: &RigClip, b: &RigClip, weight: f64, name: &str) -> Result<RigClip> {
    if !weight.is_finite() || !(0.0..=1.0).contains(&weight) {
        return Err(motion_error("blend weight must be finite and in [0, 1]"));
    }
    if a.times_s.len() < 2 || b.times_s.len() < 2 {
        return Err(motion_error("rig clips need at least two keys to blend"));
    }
    let times_s = common_grid(&a.times_s, &b.times_s);
    let mut joint_ids: Vec<usize> = a
        .tracks
        .iter()
        .map(|t| t.joint)
        .chain(b.tracks.iter().map(|t| t.joint))
        .collect();
    joint_ids.sort_unstable();
    joint_ids.dedup();
    let mut tracks = Vec::new();
    for joint in joint_ids {
        let ta = a.tracks.iter().find(|t| t.joint == joint);
        let tb = b.tracks.iter().find(|t| t.joint == joint);
        let rotations: Vec<[f64; 4]> = times_s
            .iter()
            .map(|&t| {
                let qa = ta
                    .filter(|track| !track.rotations.is_empty())
                    .map(|track| sample_quat_at(&track.rotations, &a.times_s, t))
                    .unwrap_or(Q_IDENTITY);
                let qb = tb
                    .filter(|track| !track.rotations.is_empty())
                    .map(|track| sample_quat_at(&track.rotations, &b.times_s, t))
                    .unwrap_or(Q_IDENTITY);
                q_slerp(qa, qb, weight)
            })
            .collect();
        let has_translation = ta.is_some_and(|t| !t.translations.is_empty())
            || tb.is_some_and(|t| !t.translations.is_empty());
        let translations = if has_translation {
            times_s
                .iter()
                .map(|&t| {
                    let pa = ta
                        .filter(|track| !track.translations.is_empty())
                        .map(|track| sample_vec3_at(&track.translations, &a.times_s, t))
                        .unwrap_or([0.0, 0.0, 0.0]);
                    let pb = tb
                        .filter(|track| !track.translations.is_empty())
                        .map(|track| sample_vec3_at(&track.translations, &b.times_s, t))
                        .unwrap_or([0.0, 0.0, 0.0]);
                    lerp_vec3(pa, pb, weight)
                })
                .collect()
        } else {
            Vec::new()
        };
        tracks.push(RigTrack {
            joint,
            rotations,
            translations,
        });
    }
    Ok(RigClip {
        name: if name.trim().is_empty() {
            format!("{}_blend", a.name)
        } else {
            name.to_owned()
        },
        times_s,
        tracks,
        easings: Vec::new(),
    })
}

/// Save a motion clip as JSON and load it back (helper used by tests and tools).
pub fn write_motion_clip(clip: &MotionClip, path: &Path) -> Result<usize> {
    validate_clip(clip)?;
    let text = serde_json::to_string_pretty(clip)
        .map_err(|err| motion_error(format!("could not serialize motion clip: {err}")))?;
    fs::write(path, &text)
        .map_err(|err| motion_error(format!("could not write '{}': {err}", path.display())))?;
    Ok(text.len())
}

/// Load a motion clip from JSON.
pub fn load_motion_clip(path: &Path) -> Result<MotionClip> {
    let text = fs::read_to_string(path)
        .map_err(|err| motion_error(format!("could not read '{}': {err}", path.display())))?;
    let clip: MotionClip = serde_json::from_str(&text)
        .map_err(|err| motion_error(format!("invalid motion clip JSON: {err}")))?;
    validate_clip(&clip)?;
    Ok(clip)
}
