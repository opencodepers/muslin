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
        },
        BenchmarkScene {
            name: "layered_outfit_avatar_40".to_owned(),
            description: "Four-layer layered outfit template on the avatar, 40 steps, spacing 35 mm".to_owned(),
            template: TemplateKind::Layered,
            config: layered,
        },
        BenchmarkScene {
            name: "ensemble_trims_avatar_60".to_owned(),
            description: "Ensemble template with blocks, pleats, trims, buttonholes and zipper on the avatar, 60 steps, spacing 32 mm".to_owned(),
            template: TemplateKind::Ensemble,
            config: ensemble,
        },
        BenchmarkScene {
            name: "stack_three_layer_flat_60".to_owned(),
            description: "Three stacked cloth panels falling flat, 60 steps, spacing 30 mm".to_owned(),
            template: TemplateKind::Stack,
            config: stack,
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
        let pattern: Pattern = create_pattern(scene.template, None);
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
                steps: 4,
                spacing_mm: 50.0,
                ..SimConfig::default()
            },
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
