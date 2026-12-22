//! Repeatable benchmark harness: fixed scenes, wall time, CPU time, and peak memory with
//! named machine metadata. Numbers are measured on the machine that runs the command.

use crate::error::{MuslinError, Result};
use crate::fabric::FabricKind;
use crate::pattern::Pattern;
use crate::regression::result_hash;
use crate::sim::{simulate, SimConfig};
use crate::templates::{create_pattern, TemplateKind};
use crate::VERSION;
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::Path;
use std::time::Instant;

/// Schema version of the benchmark report.
pub const BENCH_SCHEMA_VERSION: u32 = 1;

/// One fixed benchmark scene.
#[derive(Clone, Debug)]
pub struct BenchmarkScene {
    /// Scene name used in the report.
    pub name: String,
    /// Short description of the workload.
    pub description: String,
    /// Built-in template used to build the scene pattern.
    pub template: TemplateKind,
    /// Simulation configuration for the scene.
    pub config: SimConfig,
    /// Optional layer count for the layered pressure T-shirt scene. When set, the T-shirt
    /// template is duplicated onto layers `0..layer_count` with per-layer fabric and pressure.
    pub layer_count: Option<u8>,
}

/// Machine metadata stored with every benchmark report.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct BenchmarkMachine {
    /// Host name reported by the operating system.
    pub hostname: String,
    /// Number of logical CPUs available to the process.
    pub cpu_count: usize,
    /// CPU model string when the operating system exposes it.
    #[serde(default)]
    pub cpu_model: String,
    /// Operating system family.
    pub os: String,
    /// CPU architecture.
    pub arch: String,
}

/// Measured result for one scene.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct BenchmarkSceneResult {
    /// Scene name.
    pub name: String,
    /// Scene description.
    pub description: String,
    /// Template identifier.
    pub template: String,
    /// Number of solver steps.
    pub steps: usize,
    /// Number of cloth particles at the configured spacing.
    pub particle_count: usize,
    /// Number of cloth triangles.
    pub triangle_count: usize,
    /// Number of measured runs.
    pub runs: usize,
    /// Wall time of each run in milliseconds.
    pub run_wall_ms: Vec<f64>,
    /// CPU time of each run in milliseconds.
    pub run_cpu_ms: Vec<f64>,
    /// Median wall time in milliseconds.
    pub wall_ms_median: f64,
    /// Median CPU time in milliseconds.
    pub cpu_ms_median: f64,
    /// Process peak resident memory observed after this scene, in MiB (Linux `VmHWM`).
    pub peak_rss_mb: f64,
    /// Deterministic hash of the final state of the last run.
    pub hash: String,
}

/// Full benchmark report written to JSON and shown as a table.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct BenchmarkReport {
    /// Report schema version.
    pub schema_version: u32,
    /// Muslin version that ran the benchmark.
    pub muslin_version: String,
    /// Machine metadata.
    pub machine: BenchmarkMachine,
    /// Number of measured runs per scene.
    pub runs_per_scene: usize,
    /// Highest process resident memory observed during the run, in MiB.
    pub peak_rss_mb: f64,
    /// How memory was measured.
    pub memory_metric: String,
    /// How CPU time was measured.
    pub cpu_time_metric: String,
    /// Per-scene results in fixed order.
    pub scenes: Vec<BenchmarkSceneResult>,
}

impl BenchmarkReport {
    /// Pretty JSON with a trailing newline.
    pub fn to_json(&self) -> Result<String> {
        let mut text = serde_json::to_string_pretty(self)?;
        text.push('\n');
        Ok(text)
    }

    /// Markdown table with machine metadata and per-scene numbers.
    pub fn to_markdown(&self) -> String {
        let mut out = String::new();
        out.push_str(&format!(
            "Machine: `{}` · {} logical CPUs · {} · {} {} · Muslin {}\n\n",
            self.machine.hostname,
            self.machine.cpu_count,
            if self.machine.cpu_model.is_empty() {
                "CPU model unknown"
            } else {
                self.machine.cpu_model.as_str()
            },
            self.machine.os,
            self.machine.arch,
            self.muslin_version
        ));
        out.push_str(
            "| Scene | Steps | Particles | Wall ms (median) | CPU ms (median) | Peak RSS MiB |\n",
        );
        out.push_str("| --- | ---: | ---: | ---: | ---: | ---: |\n");
        for scene in &self.scenes {
            out.push_str(&format!(
                "| {} | {} | {} | {:.1} | {:.1} | {:.1} |\n",
                scene.name,
                scene.steps,
                scene.particle_count,
                scene.wall_ms_median,
                scene.cpu_ms_median,
                scene.peak_rss_mb
            ));
        }
        out.push_str(&format!(
            "\nRuns per scene: {}. Memory: {}. CPU: {}.\n",
            self.runs_per_scene, self.memory_metric, self.cpu_time_metric
        ));
        out
    }

    /// Write the report JSON to `path`.
    pub fn write_json(&self, path: &Path) -> Result<()> {
        if let Some(parent) = path.parent() {
            if !parent.as_os_str().is_empty() {
                fs::create_dir_all(parent)?;
            }
        }
        fs::write(path, self.to_json()?)?;
        Ok(())
    }
}

fn read_trimmed(path: &str) -> Option<String> {
    fs::read_to_string(path).ok().map(|s| s.trim().to_owned())
}

fn cpu_model() -> String {
    let Ok(text) = fs::read_to_string("/proc/cpuinfo") else {
        return String::new();
    };
    for line in text.lines() {
        if let Some(rest) = line.strip_prefix("model name") {
            if let Some((_, value)) = rest.split_once(':') {
                return value.trim().to_owned();
            }
        }
        if let Some(rest) = line.strip_prefix("Hardware") {
            if let Some((_, value)) = rest.split_once(':') {
                return value.trim().to_owned();
            }
        }
    }
    String::new()
}

/// Metadata for the machine running the benchmark.
pub fn machine_info() -> BenchmarkMachine {
    let hostname = read_trimmed("/etc/hostname")
        .or_else(|| std::env::var("HOSTNAME").ok())
        .or_else(|| std::env::var("COMPUTERNAME").ok())
        .unwrap_or_else(|| "unknown".to_owned());
    let cpu_count = std::thread::available_parallelism()
        .map(|n| n.get())
        .unwrap_or(1);
    BenchmarkMachine {
        hostname,
        cpu_count,
        cpu_model: cpu_model(),
        os: std::env::consts::OS.to_owned(),
        arch: std::env::consts::ARCH.to_owned(),
    }
}

/// Process CPU time in seconds (Linux `/proc/self/stat`). Returns `None` elsewhere.
fn process_cpu_seconds() -> Option<f64> {
    let text = fs::read_to_string("/proc/self/stat").ok()?;
    let close = text.rfind(')')?;
    let rest: Vec<&str> = text[close + 1..].split_whitespace().collect();
    // After the comm field, index 11 is utime and index 12 is stime (1-based fields 14 and 15).
    let utime: f64 = rest.get(11)?.parse().ok()?;
    let stime: f64 = rest.get(12)?.parse().ok()?;
    Some((utime + stime) / 100.0)
}

/// Process peak resident set size in MiB (Linux `VmHWM` in `/proc/self/status`).
fn peak_rss_mb_now() -> f64 {
    let Ok(text) = fs::read_to_string("/proc/self/status") else {
        return 0.0;
    };
    for line in text.lines() {
        if let Some(rest) = line.strip_prefix("VmHWM:") {
            if let Some(kb) = rest
                .split_whitespace()
                .next()
                .and_then(|v| v.parse::<f64>().ok())
            {
                return kb / 1024.0;
            }
        }
    }
    0.0
}

fn median(values: &[f64]) -> f64 {
    if values.is_empty() {
        return 0.0;
    }
    let mut sorted = values.to_vec();
    sorted.sort_by(|a, b| a.total_cmp(b));
    let mid = sorted.len() / 2;
    if sorted.len().is_multiple_of(2) {
        (sorted[mid - 1] + sorted[mid]) * 0.5
    } else {
        sorted[mid]
    }
}

/// Build the fixed layered-pressure T-shirt scene: `layers` copies of the T-shirt template on
/// collision layers 0..layers, each with its own fabric and pressure multiplier.
pub fn pressure_layer_pattern(layers: u8) -> Pattern {
    let base = create_pattern(TemplateKind::Tshirt, None);
    let mut pattern = base.clone();
    pattern.name = format!("Pressure layers ({layers})");
    pattern.pieces.clear();
    for layer in 0..layers {
        for piece in &base.pieces {
            let mut copy = piece.clone();
            copy.id = format!("{}_l{}", piece.id, layer);
            copy.name = format!("{} (layer {})", piece.name, layer);
            copy.layer = layer as i32;
            pattern.pieces.push(copy);
        }
    }
    pattern.sewing.clear();
    for layer in 0..layers {
        for relation in &base.sewing {
            let mut copy = relation.clone();
            copy.id = format!("{}_l{}", relation.id, layer);
            copy.a.piece = format!("{}_l{}", relation.a.piece, layer);
            copy.b.piece = format!("{}_l{}", relation.b.piece, layer);
            pattern.sewing.push(copy);
        }
    }
    pattern.pins.clear();
    pattern.tacks.clear();
    pattern.pleats.clear();
    pattern.trims.clear();
    pattern.buttonholes.clear();
    pattern
}

fn motion_config(motion: crate::avatar::BodyMotion) -> SimConfig {
    let mut config = SimConfig {
        avatar: true,
        steps: 45,
        spacing_mm: 40.0,
        substeps: 1,
        iterations: 8,
        body_motion: motion,
        body_motion_cycles: 1,
        ..SimConfig::with_fabric(FabricKind::CottonPoplin)
    };
    config.fabric = FabricKind::CottonPoplin;
    config
}

fn pressure_layer_config(layers: u8) -> SimConfig {
    let mut config = SimConfig {
        avatar: true,
        steps: 45,
        spacing_mm: 35.0,
        substeps: 1,
        iterations: 8,
        pressure_pa: 12.0,
        ..SimConfig::with_fabric(FabricKind::CottonPoplin)
    };
    config.fabric = FabricKind::CottonPoplin;
    let fabrics = [
        FabricKind::CottonPoplin,
        FabricKind::Wool,
        FabricKind::Denim,
    ];
    let scales = [1.0, 1.5, 2.0];
    config.layer_settings = (0..layers)
        .map(|layer| crate::sim::LayerSetting {
            layer: layer as i32,
            fabric: Some(fabrics[layer as usize % fabrics.len()]),
            pressure_scale: scales[layer as usize % scales.len()],
        })
        .collect();
    config
}

/// Fixed set of benchmark scenes used by `muslin bench`.
pub fn benchmark_scenes() -> Vec<BenchmarkScene> {
    let mut tshirt = SimConfig {
        avatar: true,
        steps: 60,
        spacing_mm: 25.0,
        substeps: 1,
        iterations: 8,
        ..SimConfig::with_fabric(FabricKind::CottonPoplin)
    };
    tshirt.fabric = FabricKind::CottonPoplin;
    let mut layered = SimConfig {
        avatar: true,
        steps: 40,
        spacing_mm: 35.0,
        substeps: 1,
        iterations: 8,
        ..SimConfig::with_fabric(FabricKind::Wool)
    };
    layered.fabric = FabricKind::Wool;
    let mut ensemble = SimConfig {
        avatar: true,
        steps: 60,
        spacing_mm: 32.0,
        substeps: 2,
        iterations: 8,
        ..SimConfig::with_fabric(FabricKind::CottonPoplin)
    };
    ensemble.fabric = FabricKind::CottonPoplin;
    let mut stack = SimConfig {
        avatar: false,
        steps: 60,
        spacing_mm: 30.0,
        substeps: 1,
        iterations: 8,
        ..SimConfig::with_fabric(FabricKind::Denim)
    };
    stack.fabric = FabricKind::Denim;
    vec![
        BenchmarkScene {
            name: "tshirt_avatar_60".to_owned(),
            description: "T-shirt template on the avatar mannequin, 60 steps, spacing 25 mm".to_owned(),
            template: TemplateKind::Tshirt,
            config: tshirt,
            layer_count: None,
        },
        BenchmarkScene {
            name: "layered_outfit_avatar_40".to_owned(),
            description: "Four-layer layered outfit template on the avatar, 40 steps, spacing 35 mm".to_owned(),
            template: TemplateKind::Layered,
            config: layered,
            layer_count: None,
        },
        BenchmarkScene {
            name: "ensemble_trims_avatar_60".to_owned(),
            description: "Ensemble template with blocks, pleats, trims, buttonholes and zipper on the avatar, 60 steps, spacing 32 mm".to_owned(),
            template: TemplateKind::Ensemble,
            config: ensemble,
            layer_count: None,
        },
        BenchmarkScene {
            name: "stack_three_layer_flat_60".to_owned(),
            description: "Three stacked cloth panels falling flat, 60 steps, spacing 30 mm".to_owned(),
            template: TemplateKind::Stack,
            config: stack,
            layer_count: None,
        },
        BenchmarkScene {
            name: "pressure_layers_1".to_owned(),
            description: "One T-shirt layer on the avatar with 12 Pa pressure and 1x pressure scale, 45 steps, spacing 35 mm".to_owned(),
            template: TemplateKind::Tshirt,
            config: pressure_layer_config(1),
            layer_count: Some(1),
        },
        BenchmarkScene {
            name: "pressure_layers_2".to_owned(),
            description: "Two layered T-shirts on the avatar (cotton 1x, wool 1.5x; 12 Pa), 45 steps, spacing 35 mm".to_owned(),
            template: TemplateKind::Tshirt,
            config: pressure_layer_config(2),
            layer_count: Some(2),
        },
        BenchmarkScene {
            name: "pressure_layers_3".to_owned(),
            description: "Three layered T-shirts on the avatar (cotton 1x, wool 1.5x, denim 2x; 12 Pa), 45 steps, spacing 35 mm".to_owned(),
            template: TemplateKind::Tshirt,
            config: pressure_layer_config(3),
            layer_count: Some(3),
        },
        BenchmarkScene {
            name: "motion_still_45".to_owned(),
            description: "T-shirt on the avatar with no body motion, 45 steps, spacing 40 mm".to_owned(),
            template: TemplateKind::Tshirt,
            config: motion_config(crate::avatar::BodyMotion::None),
            layer_count: None,
        },
        BenchmarkScene {
            name: "motion_walk_45".to_owned(),
            description: "T-shirt on the avatar with one walk body motion cycle, 45 steps, spacing 40 mm".to_owned(),
            template: TemplateKind::Tshirt,
            config: motion_config(crate::avatar::BodyMotion::Walk),
            layer_count: None,
        },
        BenchmarkScene {
            name: "motion_turn_45".to_owned(),
            description: "T-shirt on the avatar with one turn body motion cycle, 45 steps, spacing 40 mm".to_owned(),
            template: TemplateKind::Tshirt,
            config: motion_config(crate::avatar::BodyMotion::Turn),
            layer_count: None,
        },
    ]
}

/// Run an explicit scene list. Each scene is simulated `runs` times; median wall and CPU time
/// and the process peak RSS are reported.
pub fn run_benchmark_scenes(scenes: &[BenchmarkScene], runs: usize) -> Result<BenchmarkReport> {
    if scenes.is_empty() {
        return Err(MuslinError::Simulation(
            "benchmark needs at least one scene".to_owned(),
        ));
    }
    let runs = runs.max(1);
    let mut results = Vec::with_capacity(scenes.len());
    let mut report_peak = 0.0_f64;
    for scene in scenes {
        let pattern: Pattern = match scene.layer_count {
            Some(layers) if layers > 0 => pressure_layer_pattern(layers),
            _ => create_pattern(scene.template, None),
        };
        pattern.validate()?;
        scene.config.validate()?;
        let mut wall_ms = Vec::with_capacity(runs);
        let mut cpu_ms = Vec::with_capacity(runs);
        let mut particle_count = 0usize;
        let mut triangle_count = 0usize;
        let mut hash = String::new();
        for _ in 0..runs {
            let cpu_start = process_cpu_seconds();
            let start = Instant::now();
            let sim = simulate(&pattern, &scene.config)?;
            let elapsed = start.elapsed().as_secs_f64() * 1000.0;
            let cpu_end = process_cpu_seconds();
            wall_ms.push(elapsed);
            cpu_ms.push(match (cpu_start, cpu_end) {
                (Some(a), Some(b)) => ((b - a) * 1000.0).max(0.0),
                _ => elapsed,
            });
            particle_count = sim.summary.particle_count;
            triangle_count = sim.summary.triangle_count;
            hash = result_hash(&sim);
        }
        let peak_rss_mb = peak_rss_mb_now();
        report_peak = report_peak.max(peak_rss_mb);
        results.push(BenchmarkSceneResult {
            name: scene.name.clone(),
            description: scene.description.clone(),
            template: scene.template.as_str().to_owned(),
            steps: scene.config.steps,
            particle_count,
            triangle_count,
            runs,
            wall_ms_median: median(&wall_ms),
            cpu_ms_median: median(&cpu_ms),
            peak_rss_mb,
            run_wall_ms: wall_ms,
            run_cpu_ms: cpu_ms,
            hash,
        });
    }
    Ok(BenchmarkReport {
        schema_version: BENCH_SCHEMA_VERSION,
        muslin_version: VERSION.to_owned(),
        machine: machine_info(),
        runs_per_scene: runs,
        peak_rss_mb: report_peak,
        memory_metric:
            "Linux /proc/self/status VmHWM (process peak resident set size); 0 when unavailable"
                .to_owned(),
        cpu_time_metric:
            "Linux /proc/self/stat utime+stime clock ticks (100 Hz); wall time when unavailable"
                .to_owned(),
        scenes: results,
    })
}

/// Run the fixed benchmark scene set.
pub fn run_benchmarks(runs: usize) -> Result<BenchmarkReport> {
    run_benchmark_scenes(&benchmark_scenes(), runs)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn benchmark_reports_machine_and_real_measurements() {
        let scenes = vec![BenchmarkScene {
            name: "panel_smoke".to_owned(),
            description: "Small fixed panel".to_owned(),
            template: TemplateKind::Panel,
            config: SimConfig {
                steps: 20,
                spacing_mm: 35.0,
                ..SimConfig::default()
            },
            layer_count: None,
        }];
        let report = run_benchmark_scenes(&scenes, 1).unwrap();
        assert_eq!(report.scenes.len(), 1);
        assert!(!report.machine.hostname.is_empty());
        assert!(report.machine.cpu_count >= 1);
        let scene = &report.scenes[0];
        assert!(scene.wall_ms_median > 0.0);
        assert!(scene.cpu_ms_median > 0.0);
        assert!(scene.particle_count > 0);
        assert_eq!(scene.hash.len(), 16);
        assert!(report.to_markdown().contains("Wall ms"));
        let json = report.to_json().unwrap();
        let parsed: BenchmarkReport = serde_json::from_str(&json).unwrap();
        assert_eq!(parsed, report);
    }
}
