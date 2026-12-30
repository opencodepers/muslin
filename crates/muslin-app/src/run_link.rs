//! Stable desktop run links: `#run=v3p.<base64url>` carrying the full pattern and
//! the body and avatar the run was made with.
//!
//! JSON payload:
//! `{"v":3,"p":<Pattern>,"r":{"steps":..,"fabric":"..","spacingMm":..,"substeps":..,
//! "iterations":..,"windSpeedMS":..,"avatar":bool,"selfCollision":bool,
//! "bodySize":"s|m|l","bodyPose":"a_pose|t_pose|arms_down|sitting",
//! "avatarMeasurements":..|null,"poseBlend":..|null,"importedAvatar":..|null}}`
//!
//! Old links that omit the body/avatar keys open with the desktop defaults:
//! bodySize `m`, bodyPose `a_pose`, no custom measurements, no pose blend, no
//! imported avatar, avatar on and self-collision off.

use muslin_core::body::ImportedAvatar;
use muslin_core::{AvatarMeasurements, BodyPose, BodySize, FabricKind, Pattern, PoseBlend};
use serde_json::{json, Value};
use std::str::FromStr;

/// Maximum accepted link length for v3 links (the full pattern is carried).
pub const RUN_LINK_V3_MAX: usize = 200_000;
/// Prefix of a desktop run link.
pub const RUN_LINK_PREFIX: &str = "#run=v3p.";

/// Run settings and body/avatar carried by a desktop run link.
#[derive(Clone, Debug, PartialEq)]
pub struct RunLinkRun {
    pub steps: u32,
    pub fabric: FabricKind,
    pub spacing_mm: f64,
    pub substeps: u32,
    pub iterations: u32,
    pub wind_speed_m_s: f64,
    pub avatar: bool,
    pub self_collision: bool,
    pub body_size: BodySize,
    pub body_pose: BodyPose,
    pub avatar_measurements: Option<AvatarMeasurements>,
    pub pose_blend: Option<PoseBlend>,
    pub imported_avatar: Option<ImportedAvatar>,
}

impl Default for RunLinkRun {
    fn default() -> Self {
        Self {
            steps: 240,
            fabric: FabricKind::CottonPoplin,
            spacing_mm: 25.0,
            substeps: 2,
            iterations: 12,
            wind_speed_m_s: 0.0,
            avatar: true,
            self_collision: false,
            body_size: BodySize::Medium,
            body_pose: BodyPose::APose,
            avatar_measurements: None,
            pose_blend: None,
            imported_avatar: None,
        }
    }
}

/// Decoded desktop run link.
#[derive(Clone, Debug)]
pub struct RunLinkData {
    pub pattern: Pattern,
    pub run: RunLinkRun,
    pub link_length: usize,
}

pub(crate) fn b64url_encode(bytes: &[u8]) -> String {
    const TABLE: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-_";
    let mut out = String::with_capacity(bytes.len().div_ceil(3) * 4);
    for chunk in bytes.chunks(3) {
        let b0 = chunk[0] as u32;
        let b1 = *chunk.get(1).unwrap_or(&0) as u32;
        let b2 = *chunk.get(2).unwrap_or(&0) as u32;
        let n = (b0 << 16) | (b1 << 8) | b2;
        out.push(TABLE[((n >> 18) & 63) as usize] as char);
        out.push(TABLE[((n >> 12) & 63) as usize] as char);
        if chunk.len() > 1 {
            out.push(TABLE[((n >> 6) & 63) as usize] as char);
        }
        if chunk.len() > 2 {
            out.push(TABLE[(n & 63) as usize] as char);
        }
    }
    out
}

fn b64url_decode(text: &str) -> Result<Vec<u8>, String> {
    if !text
        .bytes()
        .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
    {
        return Err("malformed run link: the data is not valid base64url".to_owned());
    }
    let val = |b: u8| -> Option<u32> {
        match b {
            b'A'..=b'Z' => Some((b - b'A') as u32),
            b'a'..=b'z' => Some((b - b'a' + 26) as u32),
            b'0'..=b'9' => Some((b - b'0' + 52) as u32),
            b'-' => Some(62),
            b'_' => Some(63),
            _ => None,
        }
    };
    let bytes = text.as_bytes();
    if bytes.len() % 4 == 1 {
        return Err("malformed run link: the base64url data has an invalid length".to_owned());
    }
    let mut out = Vec::with_capacity(bytes.len() / 4 * 3);
    for chunk in bytes.chunks(4) {
        let mut n = 0u32;
        for (i, &b) in chunk.iter().enumerate() {
            let v = val(b)
                .ok_or_else(|| "malformed run link: the data is not valid base64url".to_owned())?;
            n |= v << (18 - 6 * i);
        }
        out.push(((n >> 16) & 255) as u8);
        if chunk.len() > 2 {
            out.push(((n >> 8) & 255) as u8);
        }
        if chunk.len() > 3 {
            out.push((n & 255) as u8);
        }
    }
    Ok(out)
}

fn number_in_range(value: Option<&Value>, name: &str, lo: f64, hi: f64) -> Result<f64, String> {
    let v = value.and_then(Value::as_f64);
    match v {
        Some(v) if v.is_finite() && (lo..=hi).contains(&v) => Ok(v),
        _ => Err(format!(
            "malformed run link: run {name} must be a number from {lo} to {hi}"
        )),
    }
}

fn integer_in_range(value: Option<&Value>, name: &str, lo: u32, hi: u32) -> Result<u32, String> {
    let v = value.and_then(Value::as_u64);
    match v {
        Some(v) if v >= u64::from(lo) && v <= u64::from(hi) => Ok(v as u32),
        _ => Err(format!(
            "malformed run link: run {name} must be an integer from {lo} to {hi}"
        )),
    }
}

/// Encodes the pattern and run settings into a stable `#run=v3p.<data>` link.
pub fn encode_run_link(pattern: &Pattern, run: &RunLinkRun) -> Result<String, String> {
    let pattern_value = serde_json::to_value(pattern)
        .map_err(|err| format!("could not encode the pattern for the run link: {err}"))?;
    let payload = json!({
        "v": 3,
        "p": pattern_value,
        "r": {
            "steps": run.steps,
            "fabric": run.fabric.as_str(),
            "spacingMm": run.spacing_mm,
            "substeps": run.substeps,
            "iterations": run.iterations,
            "windSpeedMS": run.wind_speed_m_s,
            "avatar": run.avatar,
            "selfCollision": run.self_collision,
            "bodySize": run.body_size.as_str(),
            "bodyPose": run.body_pose.as_str(),
            "avatarMeasurements": run.avatar_measurements,
            "poseBlend": run.pose_blend,
            "importedAvatar": run.imported_avatar,
        }
    });
    let text = serde_json::to_string(&payload)
        .map_err(|err| format!("could not encode the run link JSON: {err}"))?;
    let link = format!("{RUN_LINK_PREFIX}{}", b64url_encode(text.as_bytes()));
    if link.len() > RUN_LINK_V3_MAX {
        return Err(format!(
            "run link is {} characters, above the {RUN_LINK_V3_MAX}-character cap",
            link.len()
        ));
    }
    Ok(link)
}

/// Decodes a run link (full URL, fragment, or bare `run=...`). Old v3 links
/// without body/avatar keys get the desktop defaults.
pub fn decode_run_link(input: &str) -> Result<RunLinkData, String> {
    let text = input.trim();
    if text.is_empty() {
        return Err("no run link given".to_owned());
    }
    let link_length = text.len();
    if link_length > RUN_LINK_V3_MAX {
        return Err(format!(
            "run link is {link_length} characters, above the {RUN_LINK_V3_MAX}-character cap"
        ));
    }
    let hash = if let Some(i) = text.find('#') {
        &text[i..]
    } else if text.starts_with("run=") {
        return decode_run_link(&format!("#{text}"));
    } else {
        return Err(
            "malformed run link: expected a #run=v3p.<data> fragment or a full URL".to_owned(),
        );
    };
    let token = hash
        .strip_prefix(RUN_LINK_PREFIX)
        .ok_or_else(|| "malformed run link: expected a #run=v3p.<data> fragment".to_owned())?;
    if token.is_empty() {
        return Err("malformed run link: the payload is missing".to_owned());
    }
    let bytes = b64url_decode(token)?;
    let text = String::from_utf8(bytes)
        .map_err(|_| "malformed run link: the payload is not UTF-8 JSON".to_owned())?;
    let payload: Value = serde_json::from_str(&text)
        .map_err(|err| format!("malformed run link: the payload is not JSON ({err})"))?;
    if payload.get("v").and_then(Value::as_u64) != Some(3) {
        return Err("malformed run link: payload version must be 3".to_owned());
    }
    let pattern_value = payload
        .get("p")
        .ok_or_else(|| "malformed run link: the pattern is missing".to_owned())?;
    let pattern: Pattern = serde_json::from_value(pattern_value.clone())
        .map_err(|err| format!("malformed run link: the pattern is invalid ({err})"))?;
    let r = payload
        .get("r")
        .and_then(Value::as_object)
        .ok_or_else(|| "malformed run link: the run settings are missing".to_owned())?;
    let steps = integer_in_range(r.get("steps"), "steps", 1, 1000)?;
    let fabric_name = r
        .get("fabric")
        .and_then(Value::as_str)
        .ok_or_else(|| "malformed run link: the run fabric preset is missing".to_owned())?;
    let fabric =
        FabricKind::from_str(fabric_name).map_err(|err| format!("malformed run link: {err}"))?;
    let spacing_mm = number_in_range(r.get("spacingMm"), "spacingMm", 20.0, 80.0)?;
    let substeps = integer_in_range(r.get("substeps"), "substeps", 1, 4)?;
    let iterations = integer_in_range(r.get("iterations"), "iterations", 1, 12)?;
    let wind_speed_m_s = number_in_range(r.get("windSpeedMS"), "windSpeedMS", 0.0, 10.0)?;
    let avatar = match r.get("avatar") {
        None => true,
        Some(v) => v
            .as_bool()
            .ok_or_else(|| "malformed run link: run avatar must be true or false".to_owned())?,
    };
    let self_collision = match r.get("selfCollision") {
        None => false,
        Some(v) => v.as_bool().ok_or_else(|| {
            "malformed run link: run selfCollision must be true or false".to_owned()
        })?,
    };
    let body_size = match r.get("bodySize") {
        None | Some(Value::Null) => BodySize::Medium,
        Some(v) => {
            let s = v
                .as_str()
                .ok_or_else(|| "malformed run link: bodySize must be a string".to_owned())?;
            BodySize::from_str(s).map_err(|err| format!("malformed run link: {err}"))?
        }
    };
    let body_pose = match r.get("bodyPose") {
        None | Some(Value::Null) => BodyPose::APose,
        Some(v) => {
            let s = v
                .as_str()
                .ok_or_else(|| "malformed run link: bodyPose must be a string".to_owned())?;
            BodyPose::from_str(s).map_err(|err| format!("malformed run link: {err}"))?
        }
    };
    let avatar_measurements: Option<AvatarMeasurements> =
        match r.get("avatarMeasurements") {
            None | Some(Value::Null) => None,
            Some(v) => Some(serde_json::from_value(v.clone()).map_err(|err| {
                format!("malformed run link: avatarMeasurements is invalid ({err})")
            })?),
        };
    if let Some(m) = avatar_measurements {
        if !m.height_cm.is_finite()
            || !m.chest_cm.is_finite()
            || !m.waist_cm.is_finite()
            || !m.hip_cm.is_finite()
            || m.height_cm <= 0.0
            || m.chest_cm <= 0.0
            || m.waist_cm <= 0.0
            || m.hip_cm <= 0.0
        {
            return Err(
                "malformed run link: avatarMeasurements must be positive numbers".to_owned(),
            );
        }
    }
    let pose_blend: Option<PoseBlend> = match r.get("poseBlend") {
        None | Some(Value::Null) => None,
        Some(v) => Some(
            serde_json::from_value(v.clone())
                .map_err(|err| format!("malformed run link: poseBlend is invalid ({err})"))?,
        ),
    };
    if let Some(blend) = pose_blend {
        blend
            .validate()
            .map_err(|err| format!("malformed run link: poseBlend is invalid ({err})"))?;
    }
    let imported_avatar: Option<ImportedAvatar> = match r.get("importedAvatar") {
        None | Some(Value::Null) => None,
        Some(v) => Some(
            serde_json::from_value(v.clone())
                .map_err(|err| format!("malformed run link: importedAvatar is invalid ({err})"))?,
        ),
    };
    if let Some(avatar) = &imported_avatar {
        if avatar.triangles.is_empty() || avatar.vertices_m.is_empty() {
            return Err("malformed run link: importedAvatar has no mesh".to_owned());
        }
        let count = avatar.vertices_m.len() as u32;
        if avatar
            .triangles
            .iter()
            .any(|tri| tri.iter().any(|&index| index >= count))
        {
            return Err(
                "malformed run link: importedAvatar has an out-of-range triangle".to_owned(),
            );
        }
    }
    Ok(RunLinkData {
        pattern,
        run: RunLinkRun {
            steps,
            fabric,
            spacing_mm,
            substeps,
            iterations,
            wind_speed_m_s,
            avatar,
            self_collision,
            body_size,
            body_pose,
            avatar_measurements,
            pose_blend,
            imported_avatar,
        },
        link_length,
    })
}
