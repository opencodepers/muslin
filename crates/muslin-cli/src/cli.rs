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
    long_about = "Muslin is a free, MIT-licensed clothing design studio. v0.2.0 adds the muslin-editor desktop app, a wgpu 3D viewport renderer, avatar cloth simulation, pattern editing commands, and an extended MCP server."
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
    /// Render the 3D viewport (avatar and cloth) to a PNG headlessly with wgpu.
    #[command(name = "render-3d")]
    Render3d(Render3dArgs),
    /// Add a rectangular piece to a pattern file.
    AddPiece(AddPieceArgs),
    /// Rename a piece in a pattern file.
    RenamePiece(RenamePieceArgs),
    /// Move an outline point (start, segment end, or cubic control point).
    SetPoint(SetPointArgs),
    /// Insert a point on an outline segment at parameter t.
    AddPoint(AddPointArgs),
    /// Remove the vertex at the end of an outline segment.
    RemovePoint(RemovePointArgs),
    /// Convert an outline segment between line and cubic Bezier.
    SetSegment(SetSegmentArgs),
    /// Add a seam line naming one or more outline segments.
    AddSeam(AddSeamArgs),
    /// Add a straight internal line (guide, dart, or grain line).
    AddInternalLine(AddInternalLineArgs),
    /// Sew two seam lines together.
    AddSewing(AddSewingArgs),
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
    /// Four-piece T-shirt sewn and draped on the avatar mannequin.
    #[value(alias = "t-shirt", alias = "tee")]
    Tshirt,
}

impl TemplateArg {
    /// Template identifier used on the command line.
    pub fn as_str(self) -> &'static str {
        match self {
            TemplateArg::Drape => "drape",
            TemplateArg::Panel => "panel",
            TemplateArg::Tshirt => "tshirt",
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
            TemplateArg::Tshirt => TemplateKind::Tshirt,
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
    /// Wrap the garment around the avatar mannequin and collide it with the body.
    #[arg(long)]
    pub avatar: bool,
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
        if self.avatar {
            config.avatar = true;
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

/// Arguments for `muslin render-3d`.
#[derive(Debug, Args)]
pub struct Render3dArgs {
    /// Simulation result JSON previously written by `--save-result`.
    pub input: PathBuf,
    /// Output PNG path.
    #[arg(long)]
    pub png: PathBuf,
    /// Output width in pixels.
    #[arg(long, default_value_t = 1400)]
    pub width: u32,
    /// Output height in pixels.
    #[arg(long, default_value_t = 1400)]
    pub height: u32,
    /// Orbit camera yaw in degrees (0 looks at the front).
    #[arg(long, default_value_t = 24.0)]
    pub yaw: f32,
    /// Orbit camera pitch in degrees.
    #[arg(long, default_value_t = 7.0)]
    pub pitch: f32,
    /// Orbit camera distance in metres.
    #[arg(long, default_value_t = 3.55)]
    pub distance: f32,
    /// Camera look-at height in metres.
    #[arg(long, default_value_t = 0.96)]
    pub target_y: f32,
    /// Vertical field of view in degrees.
    #[arg(long, default_value_t = 30.0)]
    pub fov: f32,
    /// Do not draw the avatar mannequin.
    #[arg(long)]
    pub no_avatar: bool,
    /// Do not draw the studio floor and grid.
    #[arg(long)]
    pub no_floor: bool,
}

/// Arguments for `muslin add-piece`.
#[derive(Debug, Args)]
pub struct AddPieceArgs {
    /// Pattern file to edit.
    pub input: PathBuf,
    /// Unique piece identifier.
    #[arg(long)]
    pub id: String,
    /// Display name (defaults to the id).
    #[arg(long)]
    pub name: Option<String>,
    /// Panel width in millimetres.
    #[arg(long)]
    pub width: f64,
    /// Panel height in millimetres.
    #[arg(long)]
    pub height: f64,
    /// Left edge X in pattern millimetres.
    #[arg(long, default_value_t = 0.0)]
    pub x: f64,
    /// Bottom edge Y in pattern millimetres.
    #[arg(long, default_value_t = 0.0)]
    pub y: f64,
    /// Write to this path instead of overwriting the input.
    #[arg(long)]
    pub output: Option<PathBuf>,
}

/// Arguments for `muslin rename-piece`.
#[derive(Debug, Args)]
pub struct RenamePieceArgs {
    /// Pattern file to edit.
    pub input: PathBuf,
    /// Piece identifier.
    #[arg(long)]
    pub piece: String,
    /// New display name.
    #[arg(long)]
    pub name: String,
    /// Write to this path instead of overwriting the input.
    #[arg(long)]
    pub output: Option<PathBuf>,
}

/// Point field accepted by `muslin set-point`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, ValueEnum)]
pub enum PointFieldArg {
    Start,
    To,
    C1,
    C2,
}

impl From<PointFieldArg> for muslin_core::PointField {
    fn from(value: PointFieldArg) -> Self {
        match value {
            PointFieldArg::Start => muslin_core::PointField::Start,
            PointFieldArg::To => muslin_core::PointField::To,
            PointFieldArg::C1 => muslin_core::PointField::C1,
            PointFieldArg::C2 => muslin_core::PointField::C2,
        }
    }
}

/// Arguments for `muslin set-point`.
#[derive(Debug, Args)]
pub struct SetPointArgs {
    /// Pattern file to edit.
    pub input: PathBuf,
    /// Piece identifier.
    #[arg(long)]
    pub piece: String,
    /// Outline segment identifier (omit for the start point).
    #[arg(long)]
    pub segment: Option<String>,
    /// Which point to move.
    #[arg(long, value_enum)]
    pub field: PointFieldArg,
    /// New X in pattern millimetres.
    #[arg(long)]
    pub x: f64,
    /// New Y in pattern millimetres.
    #[arg(long)]
    pub y: f64,
    /// Write to this path instead of overwriting the input.
    #[arg(long)]
    pub output: Option<PathBuf>,
}

/// Arguments for `muslin add-point`.
#[derive(Debug, Args)]
pub struct AddPointArgs {
    /// Pattern file to edit.
    pub input: PathBuf,
    /// Piece identifier.
    #[arg(long)]
    pub piece: String,
    /// Outline segment to split.
    #[arg(long)]
    pub segment: String,
    /// Split parameter strictly between 0 and 1.
    #[arg(long, default_value_t = 0.5)]
    pub t: f64,
    /// Write to this path instead of overwriting the input.
    #[arg(long)]
    pub output: Option<PathBuf>,
}

/// Arguments for `muslin remove-point`.
#[derive(Debug, Args)]
pub struct RemovePointArgs {
    /// Pattern file to edit.
    pub input: PathBuf,
    /// Piece identifier.
    #[arg(long)]
    pub piece: String,
    /// Outline segment whose end vertex is removed.
    #[arg(long)]
    pub segment: String,
    /// Write to this path instead of overwriting the input.
    #[arg(long)]
    pub output: Option<PathBuf>,
}

/// Segment kind accepted by `muslin set-segment`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, ValueEnum)]
pub enum SegmentKindArg {
    Line,
    Cubic,
}

impl From<SegmentKindArg> for muslin_core::SegmentKind {
    fn from(value: SegmentKindArg) -> Self {
        match value {
            SegmentKindArg::Line => muslin_core::SegmentKind::Line,
            SegmentKindArg::Cubic => muslin_core::SegmentKind::Cubic,
        }
    }
}

/// Arguments for `muslin set-segment`.
#[derive(Debug, Args)]
pub struct SetSegmentArgs {
    /// Pattern file to edit.
    pub input: PathBuf,
    /// Piece identifier.
    #[arg(long)]
    pub piece: String,
    /// Outline segment identifier.
    #[arg(long)]
    pub segment: String,
    /// Target geometry kind.
    #[arg(long, value_enum)]
    pub kind: SegmentKindArg,
    /// Write to this path instead of overwriting the input.
    #[arg(long)]
    pub output: Option<PathBuf>,
}

/// Arguments for `muslin add-seam`.
#[derive(Debug, Args)]
pub struct AddSeamArgs {
    /// Pattern file to edit.
    pub input: PathBuf,
    /// Piece identifier.
    #[arg(long)]
    pub piece: String,
    /// New seam line identifier.
    #[arg(long)]
    pub id: String,
    /// Display name (defaults to the id).
    #[arg(long)]
    pub name: Option<String>,
    /// Outline segment identifiers in order (repeat the flag for a chain).
    #[arg(long = "segment", required = true)]
    pub segments: Vec<String>,
    /// Write to this path instead of overwriting the input.
    #[arg(long)]
    pub output: Option<PathBuf>,
}

/// Internal line kind accepted by `muslin add-internal-line`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, ValueEnum)]
pub enum InternalKindArg {
    Dart,
    Grainline,
    Guide,
}

impl From<InternalKindArg> for muslin_core::InternalLineKind {
    fn from(value: InternalKindArg) -> Self {
        match value {
            InternalKindArg::Dart => muslin_core::InternalLineKind::Dart,
            InternalKindArg::Grainline => muslin_core::InternalLineKind::Grainline,
            InternalKindArg::Guide => muslin_core::InternalLineKind::Guide,
        }
    }
}

/// Arguments for `muslin add-internal-line`.
#[derive(Debug, Args)]
pub struct AddInternalLineArgs {
    /// Pattern file to edit.
    pub input: PathBuf,
    /// Piece identifier.
    #[arg(long)]
    pub piece: String,
    /// New internal line identifier.
    #[arg(long)]
    pub id: String,
    /// Display name (defaults to the id).
    #[arg(long)]
    pub name: Option<String>,
    /// Line kind.
    #[arg(long, value_enum, default_value = "guide")]
    pub kind: InternalKindArg,
    /// Start X in pattern millimetres.
    #[arg(long)]
    pub x1: f64,
    /// Start Y in pattern millimetres.
    #[arg(long)]
    pub y1: f64,
    /// End X in pattern millimetres.
    #[arg(long)]
    pub x2: f64,
    /// End Y in pattern millimetres.
    #[arg(long)]
    pub y2: f64,
    /// Write to this path instead of overwriting the input.
    #[arg(long)]
    pub output: Option<PathBuf>,
}

/// Arguments for `muslin add-sewing`.
#[derive(Debug, Args)]
pub struct AddSewingArgs {
    /// Pattern file to edit.
    pub input: PathBuf,
    /// Unique sewing relation identifier.
    #[arg(long)]
    pub id: String,
    /// Display name (defaults to the id).
    #[arg(long)]
    pub name: Option<String>,
    /// First piece identifier.
    #[arg(long)]
    pub piece_a: String,
    /// Seam line identifier on piece_a.
    #[arg(long)]
    pub seam_a: String,
    /// Second piece identifier.
    #[arg(long)]
    pub piece_b: String,
    /// Seam line identifier on piece_b.
    #[arg(long)]
    pub seam_b: String,
    /// Reverse seam B before pairing points.
    #[arg(long)]
    pub reverse_b: bool,
    /// Write to this path instead of overwriting the input.
    #[arg(long)]
    pub output: Option<PathBuf>,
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
