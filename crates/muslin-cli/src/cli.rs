//! Command-line argument definitions for the `muslin` binary.

use clap::{Args, Parser, Subcommand, ValueEnum};
use muslin_core::templates::TemplateKind;
use std::fmt;
use std::path::PathBuf;

/// Muslin - open-source 3D clothing design and cloth simulation.
#[derive(Debug, Parser)]
#[command(
    name = "muslin",
    version,
    about = "Muslin - open-source 3D clothing design and cloth simulation",
    long_about = "Muslin is a free, MIT-licensed clothing design studio. v0.1.0 ships the headless foundation: pattern files, a cloth solver, OBJ export, an SVG preview, batch scripts, and a built-in MCP server. There is no GUI in v0.1.0."
)]
pub struct Cli {
    /// Subcommand to run.
    #[command(subcommand)]
    pub command: Command,
}

impl Cli {
    /// Parse arguments from the process environment.
    pub fn parse_args() -> Self {
        Self::parse()
    }
}

/// Top-level commands.
#[derive(Debug, Subcommand)]
pub enum Command {
    /// Create a new pattern file from a built-in template.
    New(NewArgs),
    /// Validate a pattern file and print a summary.
    Open(OpenArgs),
    /// Run the cloth solver headlessly and optionally write outputs.
    Simulate(SimulateArgs),
    /// Export a saved simulation result to Wavefront OBJ.
    Export(ExportArgs),
    /// Render a software SVG preview from a saved simulation result.
    Render(RenderArgs),
    /// Run a scripted batch of Muslin commands.
    Batch(BatchArgs),
    /// Start the built-in Model Context Protocol server over stdio.
    Mcp(McpArgs),
}

/// Template names accepted by `muslin new`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, ValueEnum)]
pub enum TemplateArg {
    /// Two sewn panels pinned along a centre seam.
    Drape,
    /// One rectangular panel pinned along its top edge.
    Panel,
}

impl TemplateArg {
    /// Template identifier used on the command line.
    pub fn as_str(self) -> &'static str {
        match self {
            TemplateArg::Drape => "drape",
            TemplateArg::Panel => "panel",
        }
    }
}

impl fmt::Display for TemplateArg {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

impl From<TemplateArg> for TemplateKind {
    fn from(value: TemplateArg) -> Self {
        match value {
            TemplateArg::Drape => TemplateKind::Drape,
            TemplateArg::Panel => TemplateKind::Panel,
        }
    }
}

/// Arguments for `muslin new`.
#[derive(Debug, Args)]
pub struct NewArgs {
    /// Output pattern file path (normally ends in .muslin).
    pub output: PathBuf,
    /// Built-in template to use.
    #[arg(long, value_enum, default_value = "drape")]
    pub template: TemplateArg,
    /// Pattern name. Defaults to the template name.
    #[arg(long)]
    pub name: Option<String>,
    /// Overwrite the output file if it already exists.
    #[arg(long)]
    pub force: bool,
}

/// Arguments for `muslin open`.
#[derive(Debug, Args)]
pub struct OpenArgs {
    /// Pattern file to load and validate.
    pub input: PathBuf,
    /// Print the summary as JSON.
    #[arg(long)]
    pub json: bool,
}

/// Arguments for `muslin simulate`.
#[derive(Debug, Args)]
pub struct SimulateArgs {
    /// Pattern file to simulate.
    pub input: PathBuf,
    /// Number of time steps.
    #[arg(long)]
    pub steps: Option<usize>,
    /// Mesh target spacing in millimetres.
    #[arg(long)]
    pub spacing: Option<f64>,
    /// Solver substeps per time step.
    #[arg(long)]
    pub substeps: Option<usize>,
    /// Constraint iterations per substep.
    #[arg(long)]
    pub iterations: Option<usize>,
    /// Ground friction factor, 0..=1.
    #[arg(long)]
    pub friction: Option<f64>,
    /// Bend projection stiffness, 0..=1.
    #[arg(long)]
    pub bend_stiffness: Option<f64>,
    /// Initial flat layout height above ground, in metres.
    #[arg(long)]
    pub drop_height: Option<f64>,
    /// Save the full SimulationResult JSON for later export or render.
    #[arg(long)]
    pub save_result: Option<PathBuf>,
    /// Write a JSON summary report (metrics, sewing stats, outputs, timings).
    #[arg(long)]
    pub summary: Option<PathBuf>,
    /// Write the final cloth mesh as OBJ.
    #[arg(long)]
    pub obj: Option<PathBuf>,
    /// Write a software SVG preview.
    #[arg(long)]
    pub preview: Option<PathBuf>,
}

impl SimulateArgs {
    /// Build a simulation configuration from defaults plus command-line overrides.
    pub fn sim_config(&self) -> muslin_core::SimConfig {
        let mut config = muslin_core::SimConfig::default();
        if let Some(value) = self.steps {
            config.steps = value;
        }
        if let Some(value) = self.spacing {
            config.spacing_mm = value;
        }
        if let Some(value) = self.substeps {
            config.substeps = value;
        }
        if let Some(value) = self.iterations {
            config.iterations = value;
        }
        if let Some(value) = self.friction {
            config.friction = value;
        }
        if let Some(value) = self.bend_stiffness {
            config.bend_stiffness = value;
        }
        if let Some(value) = self.drop_height {
            config.drop_height_m = value;
        }
        config
    }
}

/// Arguments for `muslin export`.
#[derive(Debug, Args)]
pub struct ExportArgs {
    /// Simulation result JSON previously written by `--save-result`.
    pub input: PathBuf,
    /// Output OBJ path.
    #[arg(long)]
    pub obj: PathBuf,
}

/// Arguments for `muslin render`.
#[derive(Debug, Args)]
pub struct RenderArgs {
    /// Simulation result JSON previously written by `--save-result`.
    pub input: PathBuf,
    /// Output SVG path.
    #[arg(long)]
    pub svg: PathBuf,
    /// Output width in pixels.
    #[arg(long, default_value_t = 1200)]
    pub width: u32,
    /// Output height in pixels.
    #[arg(long, default_value_t = 800)]
    pub height: u32,
}

/// Arguments for `muslin batch`.
#[derive(Debug, Args)]
pub struct BatchArgs {
    /// Batch script file. One command per line; `#` starts a comment.
    pub script: PathBuf,
}

/// Arguments for `muslin mcp`.
#[derive(Debug, Args)]
pub struct McpArgs {
    /// Optional pattern file to load before serving.
    #[arg(long)]
    pub load: Option<PathBuf>,
}
