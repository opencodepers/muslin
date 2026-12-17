//! Regression scene runner: runs a directory of scene files twice to check deterministic
//! hashes and stability across fabric presets, poses, custom measurements, and solver settings.

use crate::error::{MuslinError, Result};
use crate::pattern::Pattern;
use crate::sim::{simulate, SimConfig};
use crate::VERSION;
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::{Path, PathBuf};
use std::time::Instant;

/// Schema version of the regression report.
pub const REGRESSION_SCHEMA_VERSION: u32 = 1;

/// One scene file on disk (for example `examples/regression/tshirt_cotton.scene.json`).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RegressionScene {
    /// Unique scene name.
    pub name: String,
    /// Short description of what the scene exercises.
    #[serde(default)]
    pub description: String,
    /// Pattern path, relative to the scene file's directory when not absolute.
    pub pattern: String,
    /// Partial or full `SimConfig`. A `fabric` string applies that preset first, then other
    /// fields override it.
    #[serde(default)]
    pub config: serde_json::Value,
}

/// Result for one scene after running it several times.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RegressionSceneResult {
    /// Scene name.
    pub name: String,
    /// Scene description.
    pub description: String,
    /// Pattern path as written in the scene file.
    pub pattern: String,
    /// Number of runs compared.
    pub runs: usize,
    /// True when all runs produced the same deterministic hash.
    pub deterministic: bool,
    /// True when every run was finite and within stability bounds.
    pub stable: bool,
    /// Final deterministic hash (FNV-1a 64 over quantised final positions and counts).
    pub hash: String,
    /// Hashes of each run, in order.
    pub run_hashes: Vec<String>,
    /// Wall time in milliseconds for each run.
    pub run_ms: Vec<f64>,
    /// Number of cloth particles.
    pub particle_count: usize,
    /// Number of cloth triangles.
    pub triangle_count: usize,
    /// Maximum final particle speed in metres per second.
    pub max_speed_m_s: f64,
    /// Maximum absolute final coordinate across all axes, in metres.
    pub max_abs_coordinate_m: f64,
    /// Mean relative stretch error at the end.
    pub stretch_error_mean_ratio: f64,
    /// Error message when a run failed.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
}

/// Full regression suite report.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RegressionReport {
    /// Report schema version.
    pub schema_version: u32,
    /// Muslin version that produced the report.
    pub muslin_version: String,
    /// Number of runs per scene.
    pub runs_per_scene: usize,
    /// True when every scene was deterministic.
    pub all_deterministic: bool,
    /// True when every scene was stable.
    pub all_stable: bool,
    /// Total wall time across scenes and runs, in milliseconds.
    pub total_elapsed_ms: f64,
    /// Per-scene results in sorted file-name order.
    pub scenes: Vec<RegressionSceneResult>,
}

impl RegressionReport {
    /// Serialise as pretty JSON with a trailing newline.
    pub fn to_json(&self) -> Result<String> {
        let mut text = serde_json::to_string_pretty(self)?;
        text.push('\n');
        Ok(text)
    }
}

/// Load and validate one scene file, resolving the pattern path relative to `scene_path`.
pub fn load_scene(scene_path: &Path) -> Result<(RegressionScene, PathBuf)> {
    let text = fs::read_to_string(scene_path)?;
    let scene: RegressionScene = serde_json::from_str(&text)?;
    if scene.name.trim().is_empty() {
        return Err(MuslinError::Simulation(format!(
            "scene {} has an empty name",
            scene_path.display()
        )));
    }
    let pattern_path = {
        let path = PathBuf::from(&scene.pattern);
        if path.is_absolute() {
            path
        } else {
            scene_path
                .parent()
                .unwrap_or_else(|| Path::new("."))
                .join(path)
        }
    };
    Ok((scene, pattern_path))
}

/// Turn a scene's partial config JSON into a validated `SimConfig`.
pub fn scene_config(scene: &RegressionScene) -> Result<SimConfig> {
    let mut map = scene.config.as_object().cloned().unwrap_or_default();
    let mut config = if let Some(value) = map.remove("fabric") {
        let kind = serde_json::from_value(value)?;
        SimConfig::with_fabric(kind)
    } else {
        SimConfig::default()
    };
    let mut base = serde_json::to_value(&config)?;
    let base_map = base
        .as_object_mut()
        .ok_or_else(|| MuslinError::Simulation("internal config merge error".to_owned()))?;
    for (key, value) in map {
        base_map.insert(key, value);
    }
    config = serde_json::from_value(base)?;
    config.validate()?;
    Ok(config)
}

/// Deterministic FNV-1a 64 hash of final positions and mesh counts, as 16 hex digits.
pub fn result_hash(result: &crate::sim::SimulationResult) -> String {
    let mut hash = 0xcbf2_9ce4_8422_2325_u64;
    let mut feed = |bytes: &[u8]| {
        for &byte in bytes {
            hash ^= byte as u64;
            hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
        }
    };
    feed(&(result.positions_m.len() as u64).to_le_bytes());
    feed(&(result.triangles.len() as u64).to_le_bytes());
    feed(&result.summary.step_count.to_le_bytes());
    for p in &result.positions_m {
        // Round to nanometre precision so harmless last-bit noise cannot mask a real change.
        let q = |v: f64| (v * 1e9).round() as i64;
        feed(&q(p.x).to_le_bytes());
        feed(&q(p.y).to_le_bytes());
        feed(&q(p.z).to_le_bytes());
    }
    format!("{hash:016x}")
}

fn run_scene(scene: &RegressionScene, scene_path: &Path, runs: usize) -> RegressionSceneResult {
    let mut result = RegressionSceneResult {
        name: scene.name.clone(),
        description: scene.description.clone(),
        pattern: scene.pattern.clone(),
        runs,
        deterministic: false,
        stable: false,
        hash: String::new(),
        run_hashes: Vec::new(),
        run_ms: Vec::new(),
        particle_count: 0,
        triangle_count: 0,
        max_speed_m_s: 0.0,
        max_abs_coordinate_m: 0.0,
        stretch_error_mean_ratio: 0.0,
        error: None,
    };
    let (_, pattern_path) = match load_scene(scene_path) {
        Ok(value) => value,
        Err(err) => {
            result.error = Some(err.to_string());
            return result;
        }
    };
    let pattern = match Pattern::load(&pattern_path) {
        Ok(pattern) => pattern,
        Err(err) => {
            result.error = Some(format!("loading pattern {}: {err}", pattern_path.display()));
            return result;
        }
    };
    let config = match scene_config(scene) {
        Ok(config) => config,
        Err(err) => {
            result.error = Some(err.to_string());
            return result;
        }
    };
    let mut all_stable = true;
    for _ in 0..runs {
        let start = Instant::now();
        match simulate(&pattern, &config) {
            Ok(sim) => {
                let elapsed = start.elapsed().as_secs_f64() * 1000.0;
                let hash = result_hash(&sim);
                let finite = sim.positions_m.iter().all(|p| p.is_finite())
                    && sim.summary.max_speed_m_s.is_finite();
                let max_abs = sim
                    .positions_m
                    .iter()
                    .map(|p| p.x.abs().max(p.y.abs()).max(p.z.abs()))
                    .fold(0.0_f64, f64::max);
                let stable = finite
                    && max_abs <= 25.0
                    && sim.summary.max_speed_m_s <= 100.0
                    && sim.summary.stretch_error_mean_ratio.is_finite()
                    && sim.summary.stretch_error_mean_ratio < 0.5;
                all_stable &= stable;
                result.run_hashes.push(hash);
                result.run_ms.push(elapsed);
                result.particle_count = sim.summary.particle_count;
                result.triangle_count = sim.summary.triangle_count;
                result.max_speed_m_s = sim.summary.max_speed_m_s;
                result.max_abs_coordinate_m = max_abs;
                result.stretch_error_mean_ratio = sim.summary.stretch_error_mean_ratio;
            }
            Err(err) => {
                let elapsed = start.elapsed().as_secs_f64() * 1000.0;
                result.run_ms.push(elapsed);
                result.run_hashes.push(format!("error:{err}"));
                result.error = Some(err.to_string());
                all_stable = false;
            }
        }
    }
    result.deterministic = result.run_hashes.len() == runs
        && result.error.is_none()
        && result
            .run_hashes
            .first()
            .is_some_and(|first| result.run_hashes.iter().all(|h| h == first));
    result.hash = result.run_hashes.first().cloned().unwrap_or_default();
    result.stable = all_stable && result.error.is_none();
    result
}

/// Run every `*.json` scene in `dir` (sorted by file name) and compare deterministic hashes.
pub fn run_regression_dir(dir: &Path, runs: usize) -> Result<RegressionReport> {
    let runs = runs.max(1);
    let mut files: Vec<PathBuf> = fs::read_dir(dir)?
        .filter_map(|entry| entry.ok().map(|e| e.path()))
        .filter(|path| path.extension().and_then(|e| e.to_str()) == Some("json"))
        .collect();
    files.sort();
    if files.is_empty() {
        return Err(MuslinError::Simulation(format!(
            "no regression scene .json files found in {}",
            dir.display()
        )));
    }
    let mut total_elapsed_ms = 0.0;
    let mut scenes = Vec::new();
    for path in files {
        let scene = match load_scene(&path) {
            Ok((scene, _)) => scene,
            Err(err) => {
                scenes.push(RegressionSceneResult {
                    name: path.display().to_string(),
                    description: String::new(),
                    pattern: String::new(),
                    runs,
                    deterministic: false,
                    stable: false,
                    hash: String::new(),
                    run_hashes: Vec::new(),
                    run_ms: Vec::new(),
                    particle_count: 0,
                    triangle_count: 0,
                    max_speed_m_s: 0.0,
                    max_abs_coordinate_m: 0.0,
                    stretch_error_mean_ratio: 0.0,
                    error: Some(err.to_string()),
                });
                continue;
            }
        };
        let result = run_scene(&scene, &path, runs);
        total_elapsed_ms += result.run_ms.iter().sum::<f64>();
        scenes.push(result);
    }
    let all_deterministic = scenes.iter().all(|s| s.deterministic);
    let all_stable = scenes.iter().all(|s| s.stable);
    Ok(RegressionReport {
        schema_version: REGRESSION_SCHEMA_VERSION,
        muslin_version: VERSION.to_owned(),
        runs_per_scene: runs,
        all_deterministic,
        all_stable,
        total_elapsed_ms,
        scenes,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn regression_reports_deterministic_hash_and_stability() {
        let dir =
            std::env::temp_dir().join(format!("muslin-regression-test-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        let pattern = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../examples/tshirt.muslin")
            .canonicalize()
            .unwrap_or_else(|_| PathBuf::from("../../examples/tshirt.muslin"));
        let scene = RegressionScene {
            name: "unit_tshirt".to_owned(),
            description: "Determinism check".to_owned(),
            pattern: pattern.display().to_string(),
            config: serde_json::json!({
                "avatar": true,
                "steps": 4,
                "spacing_mm": 50.0
            }),
        };
        fs::write(
            dir.join("tshirt.scene.json"),
            serde_json::to_string_pretty(&scene).unwrap(),
        )
        .unwrap();
        let report = run_regression_dir(&dir, 2).unwrap();
        assert_eq!(report.scenes.len(), 1);
        assert!(report.all_deterministic, "report: {report:?}");
        assert!(report.all_stable, "report: {report:?}");
        assert_eq!(report.scenes[0].hash.len(), 16);
        assert_eq!(report.scenes[0].run_hashes.len(), 2);
        assert_eq!(
            report.scenes[0].run_hashes[0],
            report.scenes[0].run_hashes[1]
        );
        assert!(report.scenes[0].particle_count > 0);
        let _ = fs::remove_dir_all(&dir);
    }
}
