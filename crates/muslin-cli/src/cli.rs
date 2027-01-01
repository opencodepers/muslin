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
    long_about = "Muslin is a free, MIT-licensed clothing design studio. v0.6.0 turns the 3D viewport into a studio: procedural fabric material previews, camera presets with orthographic and fit controls, lighting/background/floor presets, inspection overlays, turntable renders, and measured render timings. It keeps the v0.5 solver hardening, editor depth, CLI/MCP parity, and offline deterministic workflow.",
    after_help = "The Muslin editor (muslin-editor) exposes the same design panel, fabrics, wind, pressure, layers, tacks, pleats, and avatar presets, and renders headless screenshots with --screenshot."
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
#[allow(clippy::large_enum_variant)]
#[derive(Debug, Subcommand)]
pub enum Command {
    /// Create a new pattern file from a built-in template.
    New(NewArgs),
    /// Validate a pattern file and print a summary.
    Open(OpenArgs),
    /// Run the cloth solver headlessly and optionally write outputs.
    Simulate(SimulateArgs),
    /// Export a saved simulation result to OBJ, FBX, retopologised OBJ, glTF, GLB, OBJ frames,
    /// or an animation cache.
    Export(ExportArgs),
    /// Import an OBJ or ASCII FBX mesh, print a summary, and optionally rewrite it as mesh JSON,
    /// OBJ, or ASCII FBX.
    #[command(name = "import-mesh")]
    ImportMesh(ImportMeshArgs),
    /// Render a software SVG preview from a saved simulation result.
    Render(RenderArgs),
    /// Render the 3D viewport (avatar and cloth) to a PNG headlessly with wgpu.
    #[command(name = "render-3d")]
    Render3d(Render3dArgs),
    /// Add a rectangular piece to a pattern file.
    AddPiece(AddPieceArgs),
    /// Rename a piece in a pattern file.
    RenamePiece(RenamePieceArgs),
    /// Duplicate a piece under a new id and name in one validated edit.
    #[command(name = "duplicate-piece")]
    DuplicatePiece(DuplicatePieceArgs),
    /// Mirror a piece in place across the vertical centre line of its outline.
    #[command(name = "mirror-piece")]
    MirrorPiece(MirrorPieceArgs),
    /// Grade the whole pattern into an all-sizes nest in one validated edit.
    #[command(name = "grade-set")]
    GradeSet(GradeSetArgs),
    /// Delete a piece and remove every sewing relation, pin, tack, and pleat that uses it.
    RemovePiece(RemovePieceArgs),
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
    /// Add a full two-leg dart (apex, legs, and intake).
    AddDart(AddDartArgs),
    /// Edit a full dart's apex, legs, or intake.
    SetDart(SetDartArgs),
    /// Rotate a full dart around its apex.
    RotateDart(RotateDartArgs),
    /// Move a full dart to a new apex and mouth centre, keeping its intake.
    TransferDart(TransferDartArgs),
    /// Move a dart by a delta in X and Y.
    #[command(name = "move-dart")]
    MoveDart(MoveDartArgs),
    /// Resize a dart's intake width and/or length.
    #[command(name = "resize-dart")]
    ResizeDart(ResizeDartArgs),
    /// Delete a dart from a piece.
    #[command(name = "remove-dart")]
    RemoveDart(RemoveDartArgs),
    /// Sew two seam lines together.
    AddSewing(AddSewingArgs),
    /// Remove a seam line that is not used by sewing relations or pins.
    RemoveSeam(RemoveSeamArgs),
    /// Remove a sewing relation by identifier.
    RemoveSewing(RemoveSewingArgs),
    /// Set the sewing stage of a sewing relation (0 is sewn first).
    SetSewingStage(SetSewingStageArgs),
    /// Set an explicit start step and/or release step for a sewing relation.
    SetSewingTiming(SetSewingTimingArgs),
    /// Set or clear the release step of a pin group.
    SetPinRelease(SetPinReleaseArgs),
    /// Set or clear the release step of a tack.
    SetTackRelease(SetTackReleaseArgs),
    /// Remove an internal line (guide, dart, or grain line) from a piece.
    RemoveInternalLine(RemoveInternalLineArgs),
    /// Set the collision layer order of a piece. Higher layers sit outside lower layers.
    SetLayer(SetLayerArgs),
    /// Add a tack pinning a point on one piece to a point or line on another.
    AddTack(AddTackArgs),
    /// Remove a tack by identifier.
    RemoveTack(RemoveTackArgs),
    /// Add a pleat fold line to a piece.
    AddPleat(AddPleatArgs),
    /// Remove a pleat by identifier.
    RemovePleat(RemovePleatArgs),
    /// Move a pleat fold line by a delta in X and Y.
    #[command(name = "move-pleat")]
    MovePleat(MovePleatArgs),
    /// Resize a pleat's width and/or depth.
    #[command(name = "resize-pleat")]
    ResizePleat(ResizePleatArgs),
    /// Set the pitch between repeated pleats (0 uses the width).
    #[command(name = "set-pleat-spacing")]
    SetPleatSpacing(SetPleatSpacingArgs),
    /// Set a pleat's kind and fold direction.
    #[command(name = "set-pleat-fold")]
    SetPleatFold(SetPleatFoldArgs),
    /// Add a trim (button, zipper, or piping) attached to a seam or internal line.
    AddTrim(AddTrimArgs),
    /// List trims in a pattern file.
    #[command(name = "list-trims")]
    ListTrims(ListTrimsArgs),
    /// Remove a trim by identifier.
    RemoveTrim(RemoveTrimArgs),
    /// Move a trim along its edge or change its offset, spacing, size, or material.
    MoveTrim(MoveTrimArgs),
    /// Mark a buttonhole on a pattern piece.
    #[command(name = "add-buttonhole")]
    AddButtonhole(AddButtonholeArgs),
    /// List buttonholes in a pattern file.
    #[command(name = "list-buttonholes")]
    ListButtonholes(ListButtonholesArgs),
    /// Remove a buttonhole by identifier.
    #[command(name = "remove-buttonhole")]
    RemoveButtonhole(RemoveButtonholeArgs),
    /// Fasten a button trim through a buttonhole.
    #[command(name = "fasten-button")]
    FastenButton(FastenButtonArgs),
    /// Unfasten a button trim.
    #[command(name = "unfasten-button")]
    UnfastenButton(UnfastenButtonArgs),
    /// Set the opening fraction of a zipper trim (0 closed, 1 fully open).
    #[command(name = "set-zipper")]
    SetZipper(SetZipperArgs),
    /// Sew a block piece into matching seam lines on the garment pieces.
    #[command(name = "sew-block")]
    SewBlock(SewBlockArgs),
    /// Remove every sewing relation that touches a block piece.
    #[command(name = "unsew-block")]
    UnsewBlock(UnsewBlockArgs),
    /// Sew any seam line to any other seam line.
    #[command(name = "sew-seams")]
    SewSeams(SewSeamsArgs),
    /// Unsew a seam relation by id.
    #[command(name = "unsew-seams")]
    UnsewSeams(UnsewSeamsArgs),
    /// List sewing relations and the seam lines they join.
    #[command(name = "list-sewing")]
    ListSewing(ListSewingArgs),
    /// Edit a rig (joints, IK handles) or retarget a clip between rigs.
    Rig(RigArgs),
    /// Export the rig, skin, and baked walk/turn clips from a simulation result.
    #[command(name = "export-rig")]
    ExportRig(ExportRigArgs),
    /// Import pattern outlines, holes, grain lines, and matching-edge seams from SVG or DXF.
    #[command(name = "import-pattern")]
    ImportPattern(ImportPatternArgs),
    /// Show the size table, per-size grading rules, grade a pattern, or build a graded nest.
    Grade(GradeArgs),
    /// Export a pattern to SVG or ASCII DXF with outlines, darts, pleats, notches, and seam allowance.
    #[command(name = "export-pattern")]
    ExportPattern(ExportPatternArgs),
    /// Edit manual UV seams and island packing stored in the pattern document.
    #[command(name = "uv-edit")]
    UvEdit(UvEditArgs),
    /// Add a notch mark on a pattern outline segment.
    #[command(name = "add-notch")]
    AddNotch(AddNotchArgs),
    /// Change an existing notch mark.
    #[command(name = "set-notch")]
    SetNotch(SetNotchArgs),
    /// Remove a notch mark by id.
    #[command(name = "remove-notch")]
    RemoveNotch(RemoveNotchArgs),
    /// List notch marks on a pattern.
    #[command(name = "list-notches")]
    ListNotches(ListNotchesArgs),
    /// Set per-piece or per-edge seam allowance in millimetres.
    #[command(name = "set-seam-allowance")]
    SetSeamAllowance(SetSeamAllowanceArgs),
    /// List seam allowance rules on a pattern.
    #[command(name = "list-seam-allowances")]
    ListSeamAllowances(ListSeamAllowancesArgs),
    /// Retopologise a simulated pattern with target-edge or field-aligned edge-loop mode.
    Retopologize(RetopologizeArgs),
    /// Import a BVH or ASCII FBX motion clip, retime it, and optionally apply it to a result rig.
    #[command(name = "import-motion")]
    ImportMotion(ImportMotionArgs),
    /// Retime a motion clip (BVH, FBX, or clip JSON) and save the retimed clip JSON.
    #[command(name = "retime-motion")]
    RetimeMotion(RetimeMotionArgs),
    /// Blend two motion clips (BVH, FBX, or clip JSON) by weight and save the clip JSON.
    #[command(name = "blend-motion")]
    BlendMotion(BlendMotionArgs),
    /// Retarget a motion clip onto a simulation result rig and write the result.
    #[command(name = "retarget-motion")]
    RetargetMotion(RetargetMotionArgs),
    /// Run the fixed benchmark scenes and report wall time, CPU time, and peak memory.
    Bench(BenchArgs),
    /// List, show, or insert garment blocks (bodice, sleeve, skirt) in standard sizes.
    Blocks(BlocksArgs),
    /// Insert a garment block into a pattern as normal pieces.
    AddBlock(AddBlockArgs),
    /// Turn a prompt, structured spec, or sketch into a validated pattern draft (preview by default; --accept saves it).
    Design(DesignArgs),
    /// Trace an SVG or PNG sketch into a pattern draft with a mirrored back piece.
    Sketch(SketchArgs),
    /// Propose sewing relations from seam labels, lengths, and directions with a mismatch report.
    #[command(name = "sewing-proposal")]
    SewingProposal(SewingProposalArgs),
    /// Run prompt or sketch -> pattern -> sew -> simulate -> critique/iterate -> retopo -> export in one flow.
    #[command(name = "design-to-mesh")]
    DesignToMesh(DesignToMeshArgs),
    /// Generate a garment end to end from a text prompt or spec: offline procedural pattern,
    /// sew, fit simulation, target-edge quad retopo, seam-aware UV, fabric-paint texture, and
    /// textured OBJ/FBX/glTF/GLB exports. Deterministic, no network or API key.
    Generate(GenerateArgs),
    /// Generate a garment end to end from a clean SVG/PNG sketch (front+back sheet or single contour):
    /// trace, sew, fit simulation, target-edge quad retopo, seam-aware UV, fabric-paint texture,
    /// and textured OBJ/FBX/glTF/GLB exports. Offline and deterministic.
    #[command(name = "generate-sketch")]
    GenerateSketch(GenerateSketchArgs),
    /// Resize an existing pattern with the automatic fit critique loop (ease and length).
    #[command(name = "auto-fit")]
    AutoFit(AutoFitArgs),
    /// Validate a pattern file and list every problem with the piece and segment that caused it.
    Validate(ValidateArgs),
    /// List, save, open, or remove reusable patterns in the user pattern library.
    Library(LibraryArgs),
    /// Run the regression scene pack twice and check deterministic hashes and stability.
    Regression(RegressionArgs),
    /// Run a scripted batch of Muslin commands.
    Batch(BatchArgs),
    /// Search, list, and inspect the built-in fabric preset library.
    Fabric(FabricArgs),
    /// Start the built-in Model Context Protocol server over stdio.
    Mcp(McpArgs),
}

/// Arguments for `muslin fabric`.
#[derive(Debug, Args)]
pub struct FabricArgs {
    /// Fabric subcommand.
    #[command(subcommand)]
    pub command: FabricCommand,
}

/// Fabric subcommands.
#[derive(Debug, Subcommand)]
pub enum FabricCommand {
    /// List all presets, optionally filtered with --search.
    List(FabricListArgs),
    /// Show one preset and its physical parameters.
    Show(FabricShowArgs),
}

/// Arguments for `muslin fabric list`.
#[derive(Debug, Args)]
pub struct FabricListArgs {
    /// Search text matched against name, category, description, and tags.
    #[arg(long)]
    pub search: Option<String>,
    /// Print the result as JSON.
    #[arg(long)]
    pub json: bool,
}

/// Arguments for `muslin fabric show`.
#[derive(Debug, Args)]
pub struct FabricShowArgs {
    /// Preset name, id, or alias.
    pub name: String,
    /// Print the result as JSON.
    #[arg(long)]
    pub json: bool,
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
    /// Layered four-look outfit with pleated skirt, pressurised jacket, collar, and tacks.
    #[value(alias = "layered-outfit")]
    Layered,
    /// Three stacked free panels on layers 0, 1 and 2 that collide with each other.
    #[value(alias = "multilayer", alias = "layers")]
    Stack,
    /// Shirt from the size-M bodice block and pleated skirt from the size-M skirt block, with
    /// a zipper, buttons, neckline piping, and box and knife pleats.
    #[value(alias = "shirt-skirt", alias = "outfit")]
    Ensemble,
}

impl TemplateArg {
    /// Template identifier used on the command line.
    pub fn as_str(self) -> &'static str {
        match self {
            TemplateArg::Drape => "drape",
            TemplateArg::Panel => "panel",
            TemplateArg::Tshirt => "tshirt",
            TemplateArg::Layered => "layered",
            TemplateArg::Stack => "stack",
            TemplateArg::Ensemble => "ensemble",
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
            TemplateArg::Layered => TemplateKind::Layered,
            TemplateArg::Stack => TemplateKind::Stack,
            TemplateArg::Ensemble => TemplateKind::Ensemble,
        }
    }
}

/// Fabric preset accepted by `muslin simulate --fabric`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, ValueEnum)]
pub enum FabricArg {
    #[value(alias = "cotton_poplin")]
    CottonPoplin,
    Denim,
    Silk,
    #[value(alias = "knit_jersey")]
    KnitJersey,
    Wool,
    Leather,
    Organza,
    Neoprene,
    Linen,
    Chiffon,
    Satin,
    Crepe,
    Flannel,
    Corduroy,
    Canvas,
    Tweed,
    Velvet,
    Nylon,
    Fleece,
    Tulle,
}

impl From<FabricArg> for muslin_core::FabricKind {
    fn from(value: FabricArg) -> Self {
        match value {
            FabricArg::CottonPoplin => muslin_core::FabricKind::CottonPoplin,
            FabricArg::Denim => muslin_core::FabricKind::Denim,
            FabricArg::Silk => muslin_core::FabricKind::Silk,
            FabricArg::KnitJersey => muslin_core::FabricKind::KnitJersey,
            FabricArg::Wool => muslin_core::FabricKind::Wool,
            FabricArg::Leather => muslin_core::FabricKind::Leather,
            FabricArg::Organza => muslin_core::FabricKind::Organza,
            FabricArg::Neoprene => muslin_core::FabricKind::Neoprene,
            FabricArg::Linen => muslin_core::FabricKind::Linen,
            FabricArg::Chiffon => muslin_core::FabricKind::Chiffon,
            FabricArg::Satin => muslin_core::FabricKind::Satin,
            FabricArg::Crepe => muslin_core::FabricKind::Crepe,
            FabricArg::Flannel => muslin_core::FabricKind::Flannel,
            FabricArg::Corduroy => muslin_core::FabricKind::Corduroy,
            FabricArg::Canvas => muslin_core::FabricKind::Canvas,
            FabricArg::Tweed => muslin_core::FabricKind::Tweed,
            FabricArg::Velvet => muslin_core::FabricKind::Velvet,
            FabricArg::Nylon => muslin_core::FabricKind::Nylon,
            FabricArg::Fleece => muslin_core::FabricKind::Fleece,
            FabricArg::Tulle => muslin_core::FabricKind::Tulle,
        }
    }
}

/// UV layout mode accepted by `--uv-mode`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, ValueEnum)]
pub enum UvModeArg {
    #[value(name = "seam-aware", alias = "seam_aware", alias = "seam")]
    SeamAware,
    Shelf,
}

impl From<UvModeArg> for muslin_core::UvMethod {
    fn from(value: UvModeArg) -> Self {
        match value {
            UvModeArg::SeamAware => muslin_core::UvMethod::SeamAware,
            UvModeArg::Shelf => muslin_core::UvMethod::Shelf,
        }
    }
}

/// Retopology mode option.
#[derive(Clone, Copy, Debug, PartialEq, Eq, clap::ValueEnum)]
pub enum RetopoModeArg {
    #[value(name = "target-edge", alias = "target", alias = "target_edge")]
    TargetEdge,
    #[value(name = "field-aligned", alias = "field", alias = "field_aligned")]
    FieldAligned,
}

impl From<RetopoModeArg> for muslin_core::RetopoMode {
    fn from(value: RetopoModeArg) -> Self {
        match value {
            RetopoModeArg::TargetEdge => muslin_core::RetopoMode::TargetEdge,
            RetopoModeArg::FieldAligned => muslin_core::RetopoMode::FieldAligned,
        }
    }
}

/// Remesh mode accepted by `--remesh`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, ValueEnum)]
pub enum RemeshArg {
    None,
    Uniform,
}

impl From<RemeshArg> for muslin_core::RemeshMode {
    fn from(value: RemeshArg) -> Self {
        match value {
            RemeshArg::None => muslin_core::RemeshMode::None,
            RemeshArg::Uniform => muslin_core::RemeshMode::Uniform,
        }
    }
}

/// Output format for `muslin import-mesh --format`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, ValueEnum)]
pub enum MeshOutputArg {
    Json,
    Obj,
    Fbx,
    /// Binary FBX 7.4 mesh (no rig).
    #[value(name = "fbx-binary", alias = "fbx_binary")]
    FbxBinary,
}

/// Camera preset accepted by `muslin render-3d --camera-preset`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, ValueEnum)]
pub enum CameraPresetArg {
    Front,
    Back,
    Side,
    #[value(name = "three-quarter", alias = "three_quarter", alias = "3q")]
    ThreeQuarter,
}

impl From<CameraPresetArg> for muslin_render::CameraPreset {
    fn from(value: CameraPresetArg) -> Self {
        match value {
            CameraPresetArg::Front => muslin_render::CameraPreset::Front,
            CameraPresetArg::Back => muslin_render::CameraPreset::Back,
            CameraPresetArg::Side => muslin_render::CameraPreset::Side,
            CameraPresetArg::ThreeQuarter => muslin_render::CameraPreset::ThreeQuarter,
        }
    }
}

/// Studio lighting preset accepted by `muslin render-3d --lighting`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, ValueEnum)]
pub enum LightingArg {
    Studio,
    Dusk,
    Neutral,
}

impl From<LightingArg> for muslin_render::LightingPreset {
    fn from(value: LightingArg) -> Self {
        match value {
            LightingArg::Studio => muslin_render::LightingPreset::StudioSoftbox,
            LightingArg::Dusk => muslin_render::LightingPreset::Dusk,
            LightingArg::Neutral => muslin_render::LightingPreset::Neutral,
        }
    }
}

/// Background style accepted by `muslin render-3d --background`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, ValueEnum)]
pub enum BackgroundArg {
    Studio,
    Neutral,
    Clean,
}

impl From<BackgroundArg> for muslin_render::BackgroundStyle {
    fn from(value: BackgroundArg) -> Self {
        match value {
            BackgroundArg::Studio => muslin_render::BackgroundStyle::Studio,
            BackgroundArg::Neutral => muslin_render::BackgroundStyle::Neutral,
            BackgroundArg::Clean => muslin_render::BackgroundStyle::Clean,
        }
    }
}

/// Floor style accepted by `muslin render-3d --floor-style`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, ValueEnum)]
pub enum FloorStyleArg {
    Grid,
    Plain,
    None,
}

impl From<FloorStyleArg> for muslin_render::FloorStyle {
    fn from(value: FloorStyleArg) -> Self {
        match value {
            FloorStyleArg::Grid => muslin_render::FloorStyle::Grid,
            FloorStyleArg::Plain => muslin_render::FloorStyle::Plain,
            FloorStyleArg::None => muslin_render::FloorStyle::None,
        }
    }
}

/// Avatar body size accepted by `muslin simulate --body-size`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, ValueEnum)]
pub enum BodySizeArg {
    S,
    M,
    L,
}

impl From<BodySizeArg> for muslin_core::BodySize {
    fn from(value: BodySizeArg) -> Self {
        match value {
            BodySizeArg::S => muslin_core::BodySize::Small,
            BodySizeArg::M => muslin_core::BodySize::Medium,
            BodySizeArg::L => muslin_core::BodySize::Large,
        }
    }
}

/// Avatar pose accepted by `muslin simulate --body-pose`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, ValueEnum)]
pub enum BodyPoseArg {
    #[value(alias = "a_pose", alias = "apose")]
    APose,
    #[value(alias = "t_pose", alias = "tpose")]
    TPose,
    #[value(alias = "arms_down", alias = "armsdown")]
    ArmsDown,
    Sitting,
}

impl From<BodyPoseArg> for muslin_core::BodyPose {
    fn from(value: BodyPoseArg) -> Self {
        match value {
            BodyPoseArg::APose => muslin_core::BodyPose::APose,
            BodyPoseArg::TPose => muslin_core::BodyPose::TPose,
            BodyPoseArg::ArmsDown => muslin_core::BodyPose::ArmsDown,
            BodyPoseArg::Sitting => muslin_core::BodyPose::Sitting,
        }
    }
}

fn parse_vec3(value: &str) -> std::result::Result<muslin_core::Vec3, String> {
    let parts: Vec<&str> = value.split(',').collect();
    if parts.len() != 3 {
        return Err("expected three comma-separated numbers: x,y,z".to_owned());
    }
    let parse = |part: &str, axis: &str| {
        part.trim()
            .parse::<f64>()
            .ok()
            .filter(|v| v.is_finite())
            .ok_or_else(|| format!("invalid {axis} component '{part}'"))
    };
    Ok(muslin_core::Vec3::new(
        parse(parts[0], "x")?,
        parse(parts[1], "y")?,
        parse(parts[2], "z")?,
    ))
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
    /// Import an OBJ avatar mesh and collide the cloth with it (implies --avatar).
    #[arg(long = "avatar-obj", value_name = "FILE")]
    pub avatar_obj: Option<PathBuf>,
    /// Import a glTF or GLB avatar mesh (rigged clips supported) and collide the cloth with it.
    #[arg(long = "avatar-gltf", value_name = "FILE")]
    pub avatar_gltf: Option<PathBuf>,
    /// Animation clip name to play for an animated glTF/GLB avatar.
    #[arg(long = "avatar-animation", value_name = "NAME")]
    pub avatar_animation: Option<String>,
    /// Fabric preset that sets density, thickness, stretch, bend, shear, friction, and drag.
    #[arg(long, value_enum)]
    pub fabric: Option<FabricArg>,
    /// Cloth thickness in millimetres (overrides the fabric preset).
    #[arg(long)]
    pub thickness: Option<f64>,
    /// Shear projection stiffness on bias edges, 0..=1 (overrides the fabric preset).
    #[arg(long)]
    pub shear_stiffness: Option<f64>,
    /// Disable spatial-hash cloth self-collision.
    #[arg(long)]
    pub no_self_collision: bool,
    /// Self-collision separation margin in millimetres.
    #[arg(long)]
    pub self_collision_margin: Option<f64>,
    /// Extra separation per layer difference in millimetres.
    #[arg(long)]
    pub layer_gap: Option<f64>,
    /// Constant wind speed in metres per second.
    #[arg(long)]
    pub wind_speed: Option<f64>,
    /// Wind direction as x,y,z (normalised by the solver).
    #[arg(long, value_parser = parse_vec3, allow_hyphen_values = true)]
    pub wind_direction: Option<muslin_core::Vec3>,
    /// Peak gust speed added to constant wind, in metres per second.
    #[arg(long)]
    pub wind_gust: Option<f64>,
    /// Gust frequency in hertz.
    #[arg(long)]
    pub wind_gust_hz: Option<f64>,
    /// Pressure in pascals along cloth normals; positive inflates, negative deflates.
    #[arg(long)]
    pub pressure: Option<f64>,
    /// Comma-separated piece identifiers affected by pressure (default: all).
    #[arg(long, value_delimiter = ',')]
    pub pressure_pieces: Vec<String>,
    /// Avatar body size preset.
    #[arg(long, value_enum, default_value = "m")]
    pub body_size: BodySizeArg,
    /// Avatar pose preset.
    #[arg(long, value_enum, default_value = "a-pose")]
    pub body_pose: BodyPoseArg,
    /// Custom avatar height in centimetres (overrides the body size preset).
    #[arg(long)]
    pub height_cm: Option<f64>,
    /// Custom avatar chest circumference in centimetres.
    #[arg(long)]
    pub chest_cm: Option<f64>,
    /// Custom avatar waist circumference in centimetres.
    #[arg(long)]
    pub waist_cm: Option<f64>,
    /// Custom avatar hip circumference in centimetres.
    #[arg(long)]
    pub hip_cm: Option<f64>,
    /// Blend between two poses as FROM:TO:T, for example a-pose:t-pose:0.5.
    #[arg(long, value_name = "FROM:TO:T")]
    pub pose_blend: Option<String>,
    /// Per-piece fabric override as PIECE=FABRIC (repeatable).
    #[arg(long = "piece-fabric", value_name = "PIECE=FABRIC")]
    pub piece_fabrics: Vec<String>,
    /// Pressure integration mode.
    #[arg(long, value_enum)]
    pub pressure_mode: Option<PressureModeArg>,
    /// Constraint solver variant for evaluation.
    #[arg(long, value_enum)]
    pub solver: Option<SolverArg>,
    /// Steps over which sewing stages activate one by one when a pattern has several stages.
    #[arg(long)]
    pub sewing_ramp_steps: Option<usize>,
    /// Generate a skeleton, skin weights, and walk/turn clips and save them in the result.
    #[arg(long)]
    pub rig_animation: bool,
    /// Per-layer fabric override as LAYER=FABRIC (repeatable).
    #[arg(long = "layer-fabric", value_name = "LAYER=FABRIC")]
    pub layer_fabrics: Vec<String>,
    /// Per-layer pressure multiplier as LAYER=SCALE in 0..=2 (repeatable).
    #[arg(long = "layer-pressure", value_name = "LAYER=SCALE")]
    pub layer_pressures: Vec<String>,
    /// Built-in body motion cycle on the avatar: walk or turn.
    #[arg(long)]
    pub body_motion: Option<String>,
    /// Number of full body motion cycles over the run (default 1).
    #[arg(long)]
    pub motion_cycles: Option<u32>,
    /// Capture a frame every N steps (0 disables frame capture; 1 captures every step).
    #[arg(long, default_value_t = 0)]
    pub frames: usize,
    /// Save the full SimulationResult JSON for later export or render.
    #[arg(long)]
    pub save_result: Option<PathBuf>,
    /// Write a JSON summary report (metrics, sewing stats, outputs, timings).
    #[arg(long)]
    pub summary: Option<PathBuf>,
    /// Write the final cloth mesh as OBJ.
    #[arg(long)]
    pub obj: Option<PathBuf>,
    /// Write a retopologised quad OBJ with UV layout.
    #[arg(long)]
    pub obj_retopo: Option<PathBuf>,
    /// Quad budget for the all-quad retopology pass (default = 3x source triangles; seam constraints may keep it above the target).
    #[arg(long)]
    pub retopo_quads: Option<usize>,
    /// Write a glTF 2.0 file with embedded buffer (requires --frames for animation).
    #[arg(long)]
    pub gltf: Option<PathBuf>,
    /// Write a binary glTF (.glb) file (requires --frames for animation).
    #[arg(long)]
    pub glb: Option<PathBuf>,
    /// Write an ASCII FBX 7.4 mesh file.
    #[arg(long)]
    pub fbx: Option<PathBuf>,
    /// Write a binary FBX 7.4 file (mesh, rig, skin weights and clips when the run has a rig).
    #[arg(long)]
    pub fbx_binary: Option<PathBuf>,
    /// UV layout method for OBJ, retopo, FBX, glTF, and GLB outputs.
    #[arg(long, value_enum, default_value = "seam-aware")]
    pub uv_mode: UvModeArg,
    /// QEM edge-collapse decimation target triangle count (seam/boundary preserving).
    #[arg(long)]
    pub decimate: Option<usize>,
    /// Optional uniform remesh pass (requires --decimate or --remesh-edge-mm).
    #[arg(long, value_enum, default_value = "none")]
    pub remesh: RemeshArg,
    /// Target edge length in millimetres for uniform remesh.
    #[arg(long)]
    pub remesh_edge_mm: Option<f64>,
    /// Write one OBJ per captured frame into this directory.
    #[arg(long)]
    pub obj_frames: Option<PathBuf>,
    /// Write the JSON animation cache (requires --frames).
    #[arg(long)]
    pub animation_cache: Option<PathBuf>,
    /// Write a software SVG preview.
    #[arg(long)]
    pub preview: Option<PathBuf>,
    /// Write a JSON export diagnostics report (UV distortion before/after and mesh quality).
    #[arg(long)]
    pub mesh_report: Option<PathBuf>,
}

impl SimulateArgs {
    /// Build a simulation configuration from defaults plus command-line overrides.
    pub fn sim_config(&self) -> std::result::Result<muslin_core::SimConfig, String> {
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
        if self.avatar_obj.is_some() && self.avatar_gltf.is_some() {
            return Err("use only one of --avatar-obj and --avatar-gltf".to_owned());
        }
        if self.avatar_animation.is_some()
            && self.avatar_obj.is_none()
            && self.avatar_gltf.is_none()
        {
            return Err("--avatar-animation requires --avatar-gltf".to_owned());
        }
        if let Some(path) = self.avatar_obj.as_ref().or(self.avatar_gltf.as_ref()) {
            let height_m = 1.78;
            let avatar = muslin_core::load_avatar_file_with_clip(
                path,
                height_m,
                self.avatar_animation.as_deref(),
            )
            .map_err(|err| format!("loading avatar {}: {err}", path.display()))?;
            config.imported_avatar = Some(avatar);
            config.avatar = true;
        }
        if let Some(fabric) = self.fabric {
            config.apply_fabric(fabric.into());
        }
        if let Some(value) = self.thickness {
            config.thickness_mm = value;
        }
        if let Some(value) = self.shear_stiffness {
            config.shear_stiffness = value;
        }
        if self.no_self_collision {
            config.self_collision = false;
        }
        if let Some(value) = self.self_collision_margin {
            config.self_collision_margin_mm = value;
        }
        if let Some(value) = self.layer_gap {
            config.layer_gap_mm = value;
        }
        if let Some(value) = self.wind_speed {
            config.wind_speed_m_s = value;
        }
        if let Some(value) = self.wind_direction {
            config.wind_direction = value;
        }
        if let Some(value) = self.wind_gust {
            config.wind_gust_m_s = value;
        }
        if let Some(value) = self.wind_gust_hz {
            config.wind_gust_hz = value;
        }
        if let Some(value) = self.pressure {
            config.pressure_pa = value;
        }
        if !self.pressure_pieces.is_empty() {
            config.pressure_pieces = self.pressure_pieces.clone();
        }
        config.body_size = self.body_size.into();
        config.body_pose = self.body_pose.into();
        if self.height_cm.is_some()
            || self.chest_cm.is_some()
            || self.waist_cm.is_some()
            || self.hip_cm.is_some()
        {
            let base = muslin_core::BodySize::from(self.body_size);
            let base = muslin_core::AvatarMeasurements::for_size(base);
            config.avatar_measurements = Some(muslin_core::AvatarMeasurements {
                height_cm: self.height_cm.unwrap_or(base.height_cm),
                chest_cm: self.chest_cm.unwrap_or(base.chest_cm),
                waist_cm: self.waist_cm.unwrap_or(base.waist_cm),
                hip_cm: self.hip_cm.unwrap_or(base.hip_cm),
            });
        }
        if let Some(blend) = &self.pose_blend {
            let parts: Vec<&str> = blend.split(':').collect();
            if parts.len() != 3 {
                return Err(
                    "pose-blend must be FROM:TO:T, for example a-pose:t-pose:0.5".to_owned(),
                );
            }
            let from = parts[0]
                .parse::<muslin_core::BodyPose>()
                .map_err(|err| format!("invalid pose-blend FROM: {err}"))?;
            let to = parts[1]
                .parse::<muslin_core::BodyPose>()
                .map_err(|err| format!("invalid pose-blend TO: {err}"))?;
            let t = parts[2]
                .trim()
                .parse::<f64>()
                .ok()
                .filter(|v| v.is_finite())
                .ok_or_else(|| format!("invalid pose-blend t '{}'", parts[2]))?;
            let blend = muslin_core::PoseBlend { from, to, t };
            blend.validate().map_err(|err| err.to_string())?;
            config.pose_blend = Some(blend);
        }
        for spec in &self.piece_fabrics {
            let (piece, fabric) = spec
                .split_once('=')
                .ok_or_else(|| format!("piece-fabric must be PIECE=FABRIC, got '{spec}'"))?;
            let piece = piece.trim();
            if piece.is_empty() {
                return Err(format!("piece-fabric has an empty piece id: '{spec}'"));
            }
            let kind = fabric
                .trim()
                .parse::<muslin_core::FabricKind>()
                .map_err(|err| format!("invalid piece-fabric '{spec}': {err}"))?;
            config.piece_fabrics.insert(piece.to_owned(), kind);
        }
        if let Some(mode) = self.pressure_mode {
            config.pressure_mode = mode.into();
        }
        if let Some(solver) = self.solver {
            config.solver = solver.into();
        }
        if let Some(ramp) = self.sewing_ramp_steps {
            config.sewing_ramp_steps = Some(ramp);
        }
        config.rig_animation = self.rig_animation;
        for spec in &self.layer_fabrics {
            let (layer, fabric) = spec
                .split_once('=')
                .or_else(|| spec.split_once(':'))
                .ok_or_else(|| format!("invalid layer-fabric '{spec}' (expected LAYER=FABRIC)"))?;
            let layer = layer
                .trim()
                .parse::<i32>()
                .map_err(|_| format!("invalid layer '{layer}' in layer-fabric '{spec}'"))?;
            let kind = fabric
                .trim()
                .parse::<muslin_core::FabricKind>()
                .map_err(|err| format!("invalid layer-fabric '{spec}': {err}"))?;
            let entry = match config
                .layer_settings
                .iter_mut()
                .find(|setting| setting.layer == layer)
            {
                Some(setting) => setting,
                None => {
                    config.layer_settings.push(muslin_core::LayerSetting {
                        layer,
                        ..muslin_core::LayerSetting::default()
                    });
                    config
                        .layer_settings
                        .last_mut()
                        .expect("just pushed layer setting")
                }
            };
            entry.fabric = Some(kind);
        }
        for spec in &self.layer_pressures {
            let (layer, scale) = spec
                .split_once('=')
                .or_else(|| spec.split_once(':'))
                .ok_or_else(|| format!("invalid layer-pressure '{spec}' (expected LAYER=SCALE)"))?;
            let layer = layer
                .trim()
                .parse::<i32>()
                .map_err(|_| format!("invalid layer '{layer}' in layer-pressure '{spec}'"))?;
            let scale = scale.trim().parse::<f64>().map_err(|_| {
                format!("invalid pressure scale '{scale}' in layer-pressure '{spec}'")
            })?;
            let entry = match config
                .layer_settings
                .iter_mut()
                .find(|setting| setting.layer == layer)
            {
                Some(setting) => setting,
                None => {
                    config.layer_settings.push(muslin_core::LayerSetting {
                        layer,
                        ..muslin_core::LayerSetting::default()
                    });
                    config
                        .layer_settings
                        .last_mut()
                        .expect("just pushed layer setting")
                }
            };
            entry.pressure_scale = scale;
        }
        if let Some(motion) = &self.body_motion {
            config.body_motion = motion
                .trim()
                .parse::<muslin_core::BodyMotion>()
                .map_err(|err| err.to_string())?;
        }
        if let Some(cycles) = self.motion_cycles {
            config.body_motion_cycles = cycles;
        }
        Ok(config)
    }
}

/// Pressure mode accepted by `muslin simulate --pressure-mode`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, ValueEnum)]
pub enum PressureModeArg {
    Direct,
    Implicit,
}

impl From<PressureModeArg> for muslin_core::PressureMode {
    fn from(value: PressureModeArg) -> Self {
        match value {
            PressureModeArg::Direct => muslin_core::PressureMode::Direct,
            PressureModeArg::Implicit => muslin_core::PressureMode::Implicit,
        }
    }
}

/// Solver variant accepted by `muslin simulate --solver`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, ValueEnum)]
pub enum SolverArg {
    Pbd,
    Xpbd,
}

impl From<SolverArg> for muslin_core::SolverKind {
    fn from(value: SolverArg) -> Self {
        match value {
            SolverArg::Pbd => muslin_core::SolverKind::Pbd,
            SolverArg::Xpbd => muslin_core::SolverKind::Xpbd,
        }
    }
}

/// Arguments for `muslin regression`.
#[derive(Debug, Args)]
pub struct RegressionArgs {
    /// Directory of regression scene JSON files.
    #[arg(long, default_value = "examples/regression")]
    pub dir: PathBuf,
    /// Runs per scene for deterministic hash comparison.
    #[arg(long, default_value_t = 2)]
    pub runs: usize,
    /// Print the full report as JSON.
    #[arg(long)]
    pub json: bool,
    /// Write the full JSON report to this path.
    #[arg(long)]
    pub out: Option<PathBuf>,
}

/// Arguments for `muslin export`.
#[derive(Debug, Args)]
pub struct ExportArgs {
    /// Simulation result JSON previously written by `--save-result`.
    pub input: PathBuf,
    /// Output triangle OBJ path.
    #[arg(long)]
    pub obj: Option<PathBuf>,
    /// Output retopologised quad OBJ path with UV layout.
    #[arg(long)]
    pub obj_retopo: Option<PathBuf>,
    /// Quad budget for the all-quad retopology pass (default = 3x source triangles; seam constraints may keep it above the target).
    #[arg(long)]
    pub retopo_quads: Option<usize>,
    /// Output glTF 2.0 path with embedded binary buffer.
    #[arg(long)]
    pub gltf: Option<PathBuf>,
    /// Output binary glTF (.glb) path.
    #[arg(long)]
    pub glb: Option<PathBuf>,
    /// Output ASCII FBX 7.4 mesh path.
    #[arg(long)]
    pub fbx: Option<PathBuf>,
    /// Output binary FBX 7.4 path (mesh, and the result rig with skin weights and clips).
    #[arg(long)]
    pub fbx_binary: Option<PathBuf>,
    /// UV layout method for OBJ, retopo, FBX, glTF, and GLB outputs.
    #[arg(long, value_enum, default_value = "seam-aware")]
    pub uv_mode: UvModeArg,
    /// QEM edge-collapse decimation target triangle count (seam/boundary preserving).
    #[arg(long)]
    pub decimate: Option<usize>,
    /// Optional uniform remesh pass (requires --decimate or --remesh-edge-mm).
    #[arg(long, value_enum, default_value = "none")]
    pub remesh: RemeshArg,
    /// Target edge length in millimetres for uniform remesh.
    #[arg(long)]
    pub remesh_edge_mm: Option<f64>,
    /// Directory for per-frame OBJ files (requires a result saved with --frames).
    #[arg(long)]
    pub obj_frames_dir: Option<PathBuf>,
    /// Prefix for per-frame OBJ file names.
    #[arg(long, default_value = "cloth")]
    pub frame_prefix: String,
    /// Output JSON animation cache path (requires a result saved with --frames).
    #[arg(long)]
    pub animation_cache: Option<PathBuf>,
    /// Omit baked morph-target animation from glTF/GLB output.
    #[arg(long)]
    pub no_animation: bool,
    /// Omit UVs from glTF/GLB output.
    #[arg(long)]
    pub no_uvs: bool,
    /// Omit per-piece vertex colours from glTF/GLB output.
    #[arg(long)]
    pub no_colors: bool,
    /// Omit per-fabric PBR materials from glTF/GLB output.
    #[arg(long)]
    pub no_materials: bool,
    /// Write a JSON export diagnostics report (UV distortion before/after and mesh quality).
    #[arg(long)]
    pub mesh_report: Option<PathBuf>,
    /// Vertex positions to export: draped (final simulated 3D cloth, default) or flat (pattern rest positions in the pattern plane, Z = 0). Applies to OBJ, FBX, glTF and GLB.
    #[arg(long, value_enum, default_value = "draped")]
    pub mesh_state: MeshStateArg,
}

/// Mesh vertex state accepted by `muslin export --mesh-state`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, ValueEnum)]
pub enum MeshStateArg {
    /// Final simulated 3D cloth particle positions (default).
    Draped,
    /// Pattern rest positions in the pattern plane, Z = 0; no animation.
    Flat,
}

impl From<MeshStateArg> for muslin_core::MeshState {
    fn from(value: MeshStateArg) -> Self {
        match value {
            MeshStateArg::Draped => muslin_core::MeshState::Draped,
            MeshStateArg::Flat => muslin_core::MeshState::Flat,
        }
    }
}

/// Arguments for `muslin import-mesh`.
#[derive(Debug, Args)]
pub struct ImportMeshArgs {
    /// Input mesh file (.obj or ASCII .fbx).
    pub input: PathBuf,
    /// Optional output path (.json mesh document, .obj, or .fbx).
    #[arg(long)]
    pub output: Option<PathBuf>,
    /// Output format (default: infer from output extension).
    #[arg(long, value_enum)]
    pub format: Option<MeshOutputArg>,
    /// Print the summary as JSON.
    #[arg(long)]
    pub json: bool,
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
    /// Camera framing preset.
    #[arg(long, value_enum)]
    pub camera_preset: Option<CameraPresetArg>,
    /// Use an orthographic projection.
    #[arg(long)]
    pub ortho: bool,
    /// Fit the camera to the garment bounds.
    #[arg(long)]
    pub fit: bool,
    /// Studio lighting preset.
    #[arg(long, value_enum)]
    pub lighting: Option<LightingArg>,
    /// Background style.
    #[arg(long, value_enum)]
    pub background: Option<BackgroundArg>,
    /// Floor style.
    #[arg(long, value_enum)]
    pub floor_style: Option<FloorStyleArg>,
    /// Fabric material preview override (default uses the result's fabric).
    #[arg(long, value_enum)]
    pub fabric: Option<FabricArg>,
    /// Comma-separated overlays: selection,seams,pins,tacks,collision,wireframe,measurements, or all/none.
    #[arg(long)]
    pub overlay: Option<String>,
    /// Selected piece index for the selection overlay and readout.
    #[arg(long)]
    pub selected_piece: Option<usize>,
    /// Render a turntable sequence with this many frames (0 disables).
    #[arg(long, default_value_t = 0)]
    pub turntable: u32,
    /// Output directory for turntable frames.
    #[arg(long)]
    pub turntable_dir: Option<PathBuf>,
    /// File prefix for turntable frames.
    #[arg(long, default_value = "frame")]
    pub turntable_prefix: String,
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

/// Arguments for `muslin duplicate-piece`.
#[derive(Debug, Args)]
pub struct DuplicatePieceArgs {
    /// Pattern file to edit.
    pub input: PathBuf,
    /// Source piece identifier.
    #[arg(long)]
    pub piece: String,
    /// New piece identifier (must be unique).
    #[arg(long)]
    pub id: String,
    /// New display name.
    #[arg(long)]
    pub name: String,
    /// Write to this path instead of overwriting the input.
    #[arg(long, alias = "out")]
    pub output: Option<PathBuf>,
}

/// Arguments for `muslin mirror-piece`.
#[derive(Debug, Args)]
pub struct MirrorPieceArgs {
    /// Pattern file to edit.
    pub input: PathBuf,
    /// Piece identifier.
    #[arg(long)]
    pub piece: String,
    /// Write to this path instead of overwriting the input.
    #[arg(long, alias = "out")]
    pub output: Option<PathBuf>,
}

/// Arguments for `muslin grade-set`.
#[derive(Debug, Args)]
pub struct GradeSetArgs {
    /// Pattern file to edit.
    pub input: PathBuf,
    /// Base size the pattern is drafted for.
    #[arg(long, value_enum, default_value_t = GradeSizeArg::M)]
    pub base: GradeSizeArg,
    /// Gap between size nests in millimetres.
    #[arg(long, default_value_t = 40.0)]
    pub spacing: f64,
    /// Comma-separated target sizes (default: xs,s,m,l,xl,xxl).
    #[arg(long)]
    pub sizes: Option<String>,
    /// Write to this path instead of overwriting the input.
    #[arg(long, alias = "out")]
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

/// Arguments for `muslin add-dart`.
#[derive(Debug, Args)]
pub struct AddDartArgs {
    /// Pattern file to edit.
    pub input: PathBuf,
    /// Piece identifier.
    #[arg(long)]
    pub piece: String,
    /// New dart identifier.
    #[arg(long)]
    pub id: String,
    /// Display name (defaults to the id).
    #[arg(long)]
    pub name: Option<String>,
    /// Dart apex as x,y in pattern millimetres.
    #[arg(long, value_parser = parse_vec3_2, allow_hyphen_values = true)]
    pub apex: (f64, f64),
    /// First leg end as x,y in pattern millimetres.
    #[arg(long, value_parser = parse_vec3_2, allow_hyphen_values = true)]
    pub leg_a: (f64, f64),
    /// Second leg end as x,y in pattern millimetres.
    #[arg(long, value_parser = parse_vec3_2, allow_hyphen_values = true)]
    pub leg_b: (f64, f64),
    /// Write to this path instead of overwriting the input.
    #[arg(long)]
    pub output: Option<PathBuf>,
}

/// Arguments for `muslin set-dart`.
#[derive(Debug, Args)]
pub struct SetDartArgs {
    /// Pattern file to edit.
    pub input: PathBuf,
    /// Piece identifier.
    #[arg(long)]
    pub piece: String,
    /// Dart identifier.
    #[arg(long)]
    pub id: String,
    /// New apex as x,y in pattern millimetres.
    #[arg(long, value_parser = parse_vec3_2, allow_hyphen_values = true)]
    pub apex: Option<(f64, f64)>,
    /// New first leg end as x,y in pattern millimetres.
    #[arg(long, value_parser = parse_vec3_2, allow_hyphen_values = true)]
    pub leg_a: Option<(f64, f64)>,
    /// New second leg end as x,y in pattern millimetres.
    #[arg(long, value_parser = parse_vec3_2, allow_hyphen_values = true)]
    pub leg_b: Option<(f64, f64)>,
    /// New intake width in millimetres; keeps the apex and mouth centre.
    #[arg(long)]
    pub intake: Option<f64>,
    /// Write to this path instead of overwriting the input.
    #[arg(long)]
    pub output: Option<PathBuf>,
}

/// Arguments for `muslin rotate-dart`.
#[derive(Debug, Args)]
pub struct RotateDartArgs {
    /// Pattern file to edit.
    pub input: PathBuf,
    /// Piece identifier.
    #[arg(long)]
    pub piece: String,
    /// Dart identifier.
    #[arg(long)]
    pub id: String,
    /// Rotation around the apex in degrees (positive is counter-clockwise).
    #[arg(long)]
    pub degrees: f64,
    /// Write to this path instead of overwriting the input.
    #[arg(long)]
    pub output: Option<PathBuf>,
}

/// Arguments for `muslin transfer-dart`.
#[derive(Debug, Args)]
pub struct TransferDartArgs {
    /// Pattern file to edit.
    pub input: PathBuf,
    /// Piece identifier.
    #[arg(long)]
    pub piece: String,
    /// Dart identifier.
    #[arg(long)]
    pub id: String,
    /// New apex as x,y in pattern millimetres.
    #[arg(long, value_parser = parse_vec3_2, allow_hyphen_values = true)]
    pub apex: (f64, f64),
    /// New mouth centre as x,y in pattern millimetres.
    #[arg(long, value_parser = parse_vec3_2, allow_hyphen_values = true)]
    pub at: (f64, f64),
    /// Write to this path instead of overwriting the input.
    #[arg(long)]
    pub output: Option<PathBuf>,
}

/// Arguments for `muslin move-dart`.
#[derive(Debug, Args)]
pub struct MoveDartArgs {
    /// Pattern file to edit.
    pub input: PathBuf,
    /// Piece identifier.
    #[arg(long)]
    pub piece: String,
    /// Dart identifier.
    #[arg(long)]
    pub id: String,
    /// X delta in pattern millimetres.
    #[arg(long, allow_hyphen_values = true)]
    pub dx: f64,
    /// Y delta in pattern millimetres.
    #[arg(long, allow_hyphen_values = true)]
    pub dy: f64,
    /// Write to this path instead of overwriting the input.
    #[arg(long)]
    pub output: Option<PathBuf>,
}

/// Arguments for `muslin resize-dart`.
#[derive(Debug, Args)]
pub struct ResizeDartArgs {
    /// Pattern file to edit.
    pub input: PathBuf,
    /// Piece identifier.
    #[arg(long)]
    pub piece: String,
    /// Dart identifier.
    #[arg(long)]
    pub id: String,
    /// New intake width in millimetres.
    #[arg(long)]
    pub intake: Option<f64>,
    /// New dart length from apex to mouth centre in millimetres.
    #[arg(long)]
    pub length: Option<f64>,
    /// Write to this path instead of overwriting the input.
    #[arg(long)]
    pub output: Option<PathBuf>,
}

/// Arguments for `muslin remove-dart`.
#[derive(Debug, Args)]
pub struct RemoveDartArgs {
    /// Pattern file to edit.
    pub input: PathBuf,
    /// Piece identifier.
    #[arg(long)]
    pub piece: String,
    /// Dart identifier.
    #[arg(long)]
    pub id: String,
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
    /// Sewing stage (0 is sewn first; higher stages are sewn later).
    #[arg(long, default_value_t = 0)]
    pub stage: u32,
    /// Explicit first simulation step at which this relation sews (overrides the stage schedule).
    #[arg(long)]
    pub start_step: Option<usize>,
    /// Explicit step after which this relation is released (stitches active before it).
    #[arg(long)]
    pub release_step: Option<usize>,
    /// Write to this path instead of overwriting the input.
    #[arg(long)]
    pub output: Option<PathBuf>,
}

/// Arguments for `muslin set-sewing-stage`.
#[derive(Debug, Args)]
pub struct SetSewingStageArgs {
    /// Pattern file to edit.
    pub input: PathBuf,
    /// Sewing relation identifier.
    #[arg(long)]
    pub id: String,
    /// Sewing stage (0 is sewn first; higher stages are sewn later).
    #[arg(long)]
    pub stage: u32,
    /// Write to this path instead of overwriting the input.
    #[arg(long)]
    pub output: Option<PathBuf>,
}

/// Arguments for `muslin set-sewing-timing`.
#[derive(Debug, Args)]
pub struct SetSewingTimingArgs {
    /// Pattern file to edit.
    pub input: PathBuf,
    /// Sewing relation identifier.
    #[arg(long)]
    pub id: String,
    /// Explicit first simulation step at which this relation sews.
    #[arg(long)]
    pub start_step: Option<usize>,
    /// Explicit step after which this relation is released.
    #[arg(long)]
    pub release_step: Option<usize>,
    /// Clear both the explicit start and release steps.
    #[arg(long, conflicts_with_all = ["start_step", "release_step"])]
    pub clear: bool,
    /// Write to this path instead of overwriting the input.
    #[arg(long)]
    pub output: Option<PathBuf>,
}

/// Arguments for `muslin set-pin-release`.
#[derive(Debug, Args)]
pub struct SetPinReleaseArgs {
    /// Pattern file to edit.
    pub input: PathBuf,
    /// Pin group identifier.
    #[arg(long)]
    pub id: String,
    /// Explicit simulation step at which the pin releases (1-based).
    #[arg(long, conflicts_with = "clear")]
    pub release_step: Option<usize>,
    /// Clear the release step so the pin holds for the whole run.
    #[arg(long, conflicts_with = "release_step")]
    pub clear: bool,
    /// Write to this path instead of overwriting the input.
    #[arg(long)]
    pub output: Option<PathBuf>,
}

/// Arguments for `muslin set-tack-release`.
#[derive(Debug, Args)]
pub struct SetTackReleaseArgs {
    /// Pattern file to edit.
    pub input: PathBuf,
    /// Tack identifier.
    #[arg(long)]
    pub id: String,
    /// Explicit simulation step at which the tack releases (1-based).
    #[arg(long, conflicts_with = "clear")]
    pub release_step: Option<usize>,
    /// Clear the release step so the tack holds for the whole run.
    #[arg(long, conflicts_with = "release_step")]
    pub clear: bool,
    /// Write to this path instead of overwriting the input.
    #[arg(long)]
    pub output: Option<PathBuf>,
}

/// Arguments for `muslin auto-fit`.
#[derive(Debug, Args)]
pub struct AutoFitArgs {
    /// Pattern file to resize.
    pub input: PathBuf,
    /// Automatic re-runs after the baseline run (0..=4).
    #[arg(long, default_value_t = 2)]
    pub max_iterations: usize,
    /// Number of time steps per run.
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
    /// Fabric preset used for every run.
    #[arg(long, value_enum)]
    pub fabric: Option<FabricArg>,
    /// Avatar body size preset.
    #[arg(long, value_enum, default_value = "m")]
    pub body_size: BodySizeArg,
    /// Avatar pose preset.
    #[arg(long, value_enum, default_value = "a-pose")]
    pub body_pose: BodyPoseArg,
    /// Write the best pattern to this path instead of overwriting the input.
    #[arg(long)]
    pub output: Option<PathBuf>,
    /// Write the best simulation result JSON.
    #[arg(long)]
    pub result: Option<PathBuf>,
    /// Write the fit report JSON (every iteration, metrics, decision).
    #[arg(long)]
    pub report: Option<PathBuf>,
    /// Print the fit report as JSON instead of text.
    #[arg(long)]
    pub json: bool,
}

/// Arguments for `muslin remove-piece`.
#[derive(Debug, Args)]
pub struct RemovePieceArgs {
    /// Pattern file to edit.
    pub input: PathBuf,
    /// Piece identifier to delete.
    #[arg(long)]
    pub piece: String,
    /// Write to this path instead of overwriting the input.
    #[arg(long)]
    pub output: Option<PathBuf>,
}

/// Arguments for `muslin remove-seam`.
#[derive(Debug, Args)]
pub struct RemoveSeamArgs {
    /// Pattern file to edit.
    pub input: PathBuf,
    /// Piece identifier.
    #[arg(long)]
    pub piece: String,
    /// Seam line identifier to remove.
    #[arg(long)]
    pub seam: String,
    /// Write to this path instead of overwriting the input.
    #[arg(long)]
    pub output: Option<PathBuf>,
}

/// Arguments for `muslin remove-sewing`.
#[derive(Debug, Args)]
pub struct RemoveSewingArgs {
    /// Pattern file to edit.
    pub input: PathBuf,
    /// Sewing relation identifier to remove.
    #[arg(long)]
    pub id: String,
    /// Write to this path instead of overwriting the input.
    #[arg(long)]
    pub output: Option<PathBuf>,
}

/// Arguments for `muslin validate`.
#[derive(Debug, Args)]
pub struct ValidateArgs {
    /// Pattern file to validate.
    pub input: PathBuf,
    /// Print the issues as JSON.
    #[arg(long)]
    pub json: bool,
}

/// Arguments for `muslin library`.
#[derive(Debug, Args)]
pub struct LibraryArgs {
    /// Library action.
    #[command(subcommand)]
    pub command: LibraryCommand,
}

/// Library subcommands.
#[derive(Debug, Subcommand)]
pub enum LibraryCommand {
    /// List saved patterns in the library.
    List(LibraryListArgs),
    /// Save a pattern file into the library.
    Save(LibrarySaveArgs),
    /// Open a library pattern, print its summary, and optionally write it to a path.
    Open(LibraryOpenArgs),
    /// Remove a pattern from the library.
    Remove(LibraryRemoveArgs),
}

/// Arguments for `muslin library list`.
#[derive(Debug, Args)]
pub struct LibraryListArgs {
    /// Library folder (default: MUSLIN_LIBRARY or ~/.muslin/patterns).
    #[arg(long)]
    pub dir: Option<PathBuf>,
    /// Print the entries as JSON.
    #[arg(long)]
    pub json: bool,
}

/// Arguments for `muslin library save`.
#[derive(Debug, Args)]
pub struct LibrarySaveArgs {
    /// Pattern file to save into the library.
    pub input: PathBuf,
    /// Library name (default: the pattern name in the file).
    #[arg(long)]
    pub name: Option<String>,
    /// Library folder (default: MUSLIN_LIBRARY or ~/.muslin/patterns).
    #[arg(long)]
    pub dir: Option<PathBuf>,
    /// Overwrite an existing library pattern with the same name.
    #[arg(long)]
    pub force: bool,
}

/// Arguments for `muslin library open`.
#[derive(Debug, Args)]
pub struct LibraryOpenArgs {
    /// Library name, slug, or file name.
    pub name: String,
    /// Write the pattern to this path instead of only printing its summary.
    #[arg(long)]
    pub output: Option<PathBuf>,
    /// Library folder (default: MUSLIN_LIBRARY or ~/.muslin/patterns).
    #[arg(long)]
    pub dir: Option<PathBuf>,
}

/// Arguments for `muslin library remove`.
#[derive(Debug, Args)]
pub struct LibraryRemoveArgs {
    /// Library name, slug, or file name.
    pub name: String,
    /// Library folder (default: MUSLIN_LIBRARY or ~/.muslin/patterns).
    #[arg(long)]
    pub dir: Option<PathBuf>,
}

/// Arguments for `muslin remove-internal-line`.
#[derive(Debug, Args)]
pub struct RemoveInternalLineArgs {
    /// Pattern file to edit.
    pub input: PathBuf,
    /// Piece identifier.
    #[arg(long)]
    pub piece: String,
    /// Internal line identifier to remove.
    #[arg(long)]
    pub line: String,
    /// Write to this path instead of overwriting the input.
    #[arg(long)]
    pub output: Option<PathBuf>,
}

/// Arguments for `muslin set-layer`.
#[derive(Debug, Args)]
pub struct SetLayerArgs {
    /// Pattern file to edit.
    pub input: PathBuf,
    /// Piece identifier.
    #[arg(long)]
    pub piece: String,
    /// Layer order; higher numbers sit outside lower numbers.
    #[arg(long)]
    pub layer: i32,
    /// Write to this path instead of overwriting the input.
    #[arg(long)]
    pub output: Option<PathBuf>,
}

/// Arguments for `muslin add-tack`.
#[derive(Debug, Args)]
pub struct AddTackArgs {
    /// Pattern file to edit.
    pub input: PathBuf,
    /// Unique tack identifier.
    #[arg(long)]
    pub id: String,
    /// Display name (defaults to the id).
    #[arg(long)]
    pub name: Option<String>,
    /// Piece that owns the pinned point.
    #[arg(long)]
    pub piece: String,
    /// Point on `piece` as x,y in pattern millimetres.
    #[arg(long, value_parser = parse_vec3_2, allow_hyphen_values = true)]
    pub at: (f64, f64),
    /// Target piece.
    #[arg(long)]
    pub target_piece: String,
    /// Target point on the target piece as x,y. Cannot be combined with --line-end.
    #[arg(long, value_parser = parse_vec3_2, allow_hyphen_values = true, conflicts_with = "line_end")]
    pub target_point: Option<(f64, f64)>,
    /// Start of a target line as x,y. Requires --line-end.
    #[arg(long, value_parser = parse_vec3_2, allow_hyphen_values = true, requires = "line_end")]
    pub line_start: Option<(f64, f64)>,
    /// End of a target line as x,y.
    #[arg(long, value_parser = parse_vec3_2, allow_hyphen_values = true)]
    pub line_end: Option<(f64, f64)>,
    /// Outline segment id on the target piece: the tack targets that whole outline edge.
    #[arg(long, conflicts_with_all = ["target_point", "line_start", "line_end", "target_seam"])]
    pub target_segment: Option<String>,
    /// Seam line id on the target piece: the tack targets that whole seam line.
    #[arg(long, conflicts_with_all = ["target_point", "line_start", "line_end", "target_segment"])]
    pub target_seam: Option<String>,
    /// Write to this path instead of overwriting the input.
    #[arg(long)]
    pub output: Option<PathBuf>,
}

/// Arguments for `muslin remove-tack`.
#[derive(Debug, Args)]
pub struct RemoveTackArgs {
    /// Pattern file to edit.
    pub input: PathBuf,
    /// Tack identifier.
    #[arg(long)]
    pub id: String,
    /// Write to this path instead of overwriting the input.
    #[arg(long)]
    pub output: Option<PathBuf>,
}

/// Arguments for `muslin add-pleat`.
#[derive(Debug, Args)]
pub struct AddPleatArgs {
    /// Pattern file to edit.
    pub input: PathBuf,
    /// Unique pleat identifier.
    #[arg(long)]
    pub id: String,
    /// Display name (defaults to the id).
    #[arg(long)]
    pub name: Option<String>,
    /// Piece identifier.
    #[arg(long)]
    pub piece: String,
    /// Fold line start as x,y in pattern millimetres.
    #[arg(long, value_parser = parse_vec3_2, allow_hyphen_values = true)]
    pub start: (f64, f64),
    /// Fold line end as x,y in pattern millimetres.
    #[arg(long, value_parser = parse_vec3_2, allow_hyphen_values = true)]
    pub end: (f64, f64),
    /// Pleat width in millimetres.
    #[arg(long, default_value_t = 50.0)]
    pub width: f64,
    /// Pleat fold depth in millimetres.
    #[arg(long, default_value_t = 15.0)]
    pub depth: f64,
    /// Pleat construction: knife folds to one side, box spreads to both sides.
    #[arg(long, value_enum, default_value_t = PleatKindArg::Knife)]
    pub kind: PleatKindArg,
    /// Number of parallel pleats.
    #[arg(long, default_value_t = 1)]
    pub count: u32,
    /// Pitch between repeated pleats in millimetres (0 uses the pleat width).
    #[arg(long, default_value_t = 0.0)]
    pub spacing: f64,
    /// Knife fold side: 1 or -1 (box pleats fold to both sides).
    #[arg(long, default_value_t = 1, allow_hyphen_values = true)]
    pub fold_direction: i32,
    /// Write to this path instead of overwriting the input.
    #[arg(long)]
    pub output: Option<PathBuf>,
}

/// Arguments for `muslin move-pleat`.
#[derive(Debug, Args)]
pub struct MovePleatArgs {
    /// Pattern file to edit.
    pub input: PathBuf,
    /// Pleat identifier.
    #[arg(long)]
    pub id: String,
    /// X delta in pattern millimetres.
    #[arg(long, allow_hyphen_values = true)]
    pub dx: f64,
    /// Y delta in pattern millimetres.
    #[arg(long, allow_hyphen_values = true)]
    pub dy: f64,
    /// Write to this path instead of overwriting the input.
    #[arg(long)]
    pub output: Option<PathBuf>,
}

/// Arguments for `muslin resize-pleat`.
#[derive(Debug, Args)]
pub struct ResizePleatArgs {
    /// Pattern file to edit.
    pub input: PathBuf,
    /// Pleat identifier.
    #[arg(long)]
    pub id: String,
    /// New pleat width in millimetres.
    #[arg(long)]
    pub width: Option<f64>,
    /// New pleat fold depth in millimetres.
    #[arg(long)]
    pub depth: Option<f64>,
    /// Write to this path instead of overwriting the input.
    #[arg(long)]
    pub output: Option<PathBuf>,
}

/// Arguments for `muslin set-pleat-spacing`.
#[derive(Debug, Args)]
pub struct SetPleatSpacingArgs {
    /// Pattern file to edit.
    pub input: PathBuf,
    /// Pleat identifier.
    #[arg(long)]
    pub id: String,
    /// Pitch between repeated pleats in millimetres (0 uses the pleat width).
    #[arg(long)]
    pub spacing: f64,
    /// Write to this path instead of overwriting the input.
    #[arg(long)]
    pub output: Option<PathBuf>,
}

/// Arguments for `muslin set-pleat-fold`.
#[derive(Debug, Args)]
pub struct SetPleatFoldArgs {
    /// Pattern file to edit.
    pub input: PathBuf,
    /// Pleat identifier.
    #[arg(long)]
    pub id: String,
    /// New pleat kind (defaults to the current kind).
    #[arg(long, value_enum)]
    pub kind: Option<PleatKindArg>,
    /// Knife fold side: 1 or -1 (defaults to the current direction).
    #[arg(long, allow_hyphen_values = true)]
    pub fold_direction: Option<i32>,
    /// Write to this path instead of overwriting the input.
    #[arg(long)]
    pub output: Option<PathBuf>,
}

/// Arguments for `muslin remove-pleat`.
#[derive(Debug, Args)]
pub struct RemovePleatArgs {
    /// Pattern file to edit.
    pub input: PathBuf,
    /// Pleat identifier.
    #[arg(long)]
    pub id: String,
    /// Write to this path instead of overwriting the input.
    #[arg(long)]
    pub output: Option<PathBuf>,
}

/// Pleat construction style accepted on the command line.
#[derive(Clone, Copy, Debug, PartialEq, Eq, ValueEnum)]
pub enum PleatKindArg {
    /// Single fold to one side of the fold line.
    Knife,
    /// Two folds that spread to both sides of the fold line.
    Box,
}

impl From<PleatKindArg> for muslin_core::PleatKind {
    fn from(value: PleatKindArg) -> Self {
        match value {
            PleatKindArg::Knife => muslin_core::PleatKind::Knife,
            PleatKindArg::Box => muslin_core::PleatKind::Box,
        }
    }
}

/// Trim kind accepted on the command line.
#[derive(Clone, Copy, Debug, PartialEq, Eq, ValueEnum)]
pub enum TrimKindArg {
    /// Round button with shank and thread stitches.
    Button,
    /// Zipper with tape and teeth.
    Zipper,
    /// Rounded piping tube.
    Piping,
}

impl From<TrimKindArg> for muslin_core::TrimKind {
    fn from(value: TrimKindArg) -> Self {
        match value {
            TrimKindArg::Button => muslin_core::TrimKind::Button,
            TrimKindArg::Zipper => muslin_core::TrimKind::Zipper,
            TrimKindArg::Piping => muslin_core::TrimKind::Piping,
        }
    }
}

/// Block kind accepted on the command line.
#[derive(Clone, Copy, Debug, PartialEq, Eq, ValueEnum)]
pub enum BlockKindArg {
    Bodice,
    Sleeve,
    Skirt,
}

impl From<BlockKindArg> for muslin_core::BlockKind {
    fn from(value: BlockKindArg) -> Self {
        match value {
            BlockKindArg::Bodice => muslin_core::BlockKind::Bodice,
            BlockKindArg::Sleeve => muslin_core::BlockKind::Sleeve,
            BlockKindArg::Skirt => muslin_core::BlockKind::Skirt,
        }
    }
}

/// Block size accepted on the command line.
#[derive(Clone, Copy, Debug, PartialEq, Eq, ValueEnum)]
pub enum BlockSizeArg {
    #[value(name = "xs")]
    Xs,
    S,
    M,
    L,
    #[value(name = "xl")]
    Xl,
}

impl From<BlockSizeArg> for muslin_core::BlockSize {
    fn from(value: BlockSizeArg) -> Self {
        match value {
            BlockSizeArg::Xs => muslin_core::BlockSize::Xs,
            BlockSizeArg::S => muslin_core::BlockSize::S,
            BlockSizeArg::M => muslin_core::BlockSize::M,
            BlockSizeArg::L => muslin_core::BlockSize::L,
            BlockSizeArg::Xl => muslin_core::BlockSize::Xl,
        }
    }
}

/// Arguments for `muslin add-trim`.
#[derive(Debug, Args)]
pub struct AddTrimArgs {
    /// Pattern file to edit.
    pub input: PathBuf,
    /// Unique trim identifier.
    #[arg(long)]
    pub id: String,
    /// Display name (defaults to the id).
    #[arg(long)]
    pub name: Option<String>,
    /// Trim type: button, zipper, or piping.
    #[arg(long, value_enum)]
    pub kind: TrimKindArg,
    /// Piece that owns the edge.
    #[arg(long)]
    pub piece: String,
    /// Seam line id on the piece that the trim follows. Cannot be combined with --line.
    #[arg(long, required_unless_present = "line", conflicts_with = "line")]
    pub seam: Option<String>,
    /// Internal line id on the piece that the trim follows. Cannot be combined with --seam.
    #[arg(long, required_unless_present = "seam", conflicts_with = "seam")]
    pub line: Option<String>,
    /// Spacing between buttons or zipper teeth in millimetres (piping sample spacing).
    #[arg(long, default_value_t = 60.0)]
    pub spacing: f64,
    /// Button diameter, zipper width, or piping diameter in millimetres.
    #[arg(long, default_value_t = 18.0)]
    pub size: f64,
    /// Offset from the edge line in millimetres.
    #[arg(long, default_value_t = 0.0, allow_hyphen_values = true)]
    pub offset: f64,
    /// Offset along the edge from its start in millimetres.
    #[arg(long, default_value_t = 0.0)]
    pub start: f64,
    /// Material preset from the fabric library.
    #[arg(long, value_enum, default_value_t = FabricArg::CottonPoplin)]
    pub material: FabricArg,
    /// Write to this path instead of overwriting the input.
    #[arg(long)]
    pub output: Option<PathBuf>,
}

/// Arguments for `muslin list-trims`.
#[derive(Debug, Args)]
pub struct ListTrimsArgs {
    /// Pattern file to read.
    pub input: PathBuf,
    /// Only show trims on this piece.
    #[arg(long)]
    pub piece: Option<String>,
    /// Print the trims as JSON.
    #[arg(long)]
    pub json: bool,
}

/// Arguments for `muslin remove-trim`.
#[derive(Debug, Args)]
pub struct RemoveTrimArgs {
    /// Pattern file to edit.
    pub input: PathBuf,
    /// Trim identifier.
    #[arg(long)]
    pub id: String,
    /// Write to this path instead of overwriting the input.
    #[arg(long)]
    pub output: Option<PathBuf>,
}

/// Arguments for `muslin move-trim`.
#[derive(Debug, Args)]
pub struct MoveTrimArgs {
    /// Pattern file to edit.
    pub input: PathBuf,
    /// Trim identifier.
    #[arg(long)]
    pub id: String,
    /// New offset from the edge line in millimetres.
    #[arg(long, allow_hyphen_values = true)]
    pub offset: Option<f64>,
    /// New offset along the edge from its start in millimetres.
    #[arg(long)]
    pub start: Option<f64>,
    /// New spacing in millimetres.
    #[arg(long)]
    pub spacing: Option<f64>,
    /// New size in millimetres.
    #[arg(long)]
    pub size: Option<f64>,
    /// New material preset from the fabric library.
    #[arg(long, value_enum)]
    pub material: Option<FabricArg>,
    /// Write to this path instead of overwriting the input.
    #[arg(long)]
    pub output: Option<PathBuf>,
}

/// Arguments for `muslin blocks`.
#[derive(Debug, Args)]
pub struct BlocksArgs {
    /// Block subcommand.
    #[command(subcommand)]
    pub command: BlocksCommand,
}

/// Block subcommands.
#[derive(Debug, Subcommand)]
pub enum BlocksCommand {
    /// List blocks, optionally filtered by kind or size.
    List(BlocksListArgs),
    /// Show one block and its measurements.
    Show(BlocksShowArgs),
}

/// Arguments for `muslin blocks list`.
#[derive(Debug, Args)]
pub struct BlocksListArgs {
    /// Filter by block kind.
    #[arg(long, value_enum)]
    pub kind: Option<BlockKindArg>,
    /// Filter by size.
    #[arg(long, value_enum)]
    pub size: Option<BlockSizeArg>,
    /// Print as JSON.
    #[arg(long)]
    pub json: bool,
}

/// Arguments for `muslin blocks show`.
#[derive(Debug, Args)]
pub struct BlocksShowArgs {
    /// Block kind: bodice, sleeve, or skirt.
    #[arg(long, value_enum)]
    pub kind: BlockKindArg,
    /// Block size: xs, s, m, l, or xl.
    #[arg(long, value_enum, default_value_t = BlockSizeArg::M)]
    pub size: BlockSizeArg,
    /// Print as JSON.
    #[arg(long)]
    pub json: bool,
}

/// Arguments for `muslin add-block`.
#[derive(Debug, Args)]
pub struct AddBlockArgs {
    /// Pattern file to edit.
    pub input: PathBuf,
    /// Block kind: bodice, sleeve, or skirt.
    #[arg(long, value_enum)]
    pub kind: BlockKindArg,
    /// Block size: xs, s, m, l, or xl.
    #[arg(long, value_enum, default_value_t = BlockSizeArg::M)]
    pub size: BlockSizeArg,
    /// X position in pattern millimetres.
    #[arg(long, default_value_t = 0.0, allow_hyphen_values = true)]
    pub x: f64,
    /// Y position in pattern millimetres.
    #[arg(long, default_value_t = 0.0, allow_hyphen_values = true)]
    pub y: f64,
    /// Piece id prefix (defaults to the block kind).
    #[arg(long)]
    pub prefix: Option<String>,
    /// Write to this path instead of overwriting the input.
    #[arg(long)]
    pub output: Option<PathBuf>,
}

fn parse_vec3_2(value: &str) -> std::result::Result<(f64, f64), String> {
    let parts: Vec<&str> = value.split(',').collect();
    if parts.len() != 2 {
        return Err("expected two comma-separated numbers: x,y".to_owned());
    }
    let parse = |part: &str, axis: &str| {
        part.trim()
            .parse::<f64>()
            .ok()
            .filter(|v| v.is_finite())
            .ok_or_else(|| format!("invalid {axis} component '{part}'"))
    };
    Ok((parse(parts[0], "x")?, parse(parts[1], "y")?))
}

/// Arguments for `muslin design`.
#[derive(Debug, Args)]
pub struct DesignArgs {
    /// Garment prompt, for example "pleated midi skirt in denim".
    pub prompt: Option<String>,
    /// Read a structured garment spec JSON file instead of a prompt.
    #[arg(long, conflicts_with_all = ["prompt", "sketch"])]
    pub spec: Option<PathBuf>,
    /// Trace an SVG or PNG sketch instead of a prompt.
    #[arg(long, conflicts_with_all = ["prompt", "spec"])]
    pub sketch: Option<PathBuf>,
    /// Draft pattern output path (default design.muslin with --accept).
    #[arg(short, long)]
    pub output: Option<PathBuf>,
    /// Accept the draft and save the validated pattern. Without this flag only a preview is printed.
    #[arg(long)]
    pub accept: bool,
    /// Overwrite an existing output file.
    #[arg(long)]
    pub force: bool,
    /// Print the draft (understanding, pattern, sewing plan) as JSON.
    #[arg(long)]
    pub json: bool,
    /// Longest sketch side in millimetres.
    #[arg(long)]
    pub target_mm: Option<f64>,
    /// Do not propose a mirrored back piece for a sketch.
    #[arg(long)]
    pub no_back: bool,
}

/// Arguments for `muslin sketch`.
#[derive(Debug, Args)]
pub struct SketchArgs {
    /// SVG or PNG sketch file.
    pub input: PathBuf,
    /// Draft pattern output path (default sketch.muslin with --accept).
    #[arg(short, long)]
    pub output: Option<PathBuf>,
    /// Accept the traced draft and save the validated pattern.
    #[arg(long)]
    pub accept: bool,
    /// Overwrite an existing output file.
    #[arg(long)]
    pub force: bool,
    /// Print the draft as JSON.
    #[arg(long)]
    pub json: bool,
    /// Longest sketch side in millimetres.
    #[arg(long)]
    pub target_mm: Option<f64>,
    /// Do not propose a mirrored back piece.
    #[arg(long)]
    pub no_back: bool,
}

/// Arguments for `muslin sewing-proposal`.
#[derive(Debug, Args)]
pub struct SewingProposalArgs {
    /// Pattern file to analyse.
    pub input: PathBuf,
    /// Write the modified pattern here when --apply is used (default: in place).
    #[arg(short, long)]
    pub output: Option<PathBuf>,
    /// Add the proposed sewing relations to the pattern.
    #[arg(long)]
    pub apply: bool,
    /// Length mismatch tolerance in percent.
    #[arg(long)]
    pub tolerance: Option<f64>,
    /// Write the sewing plan as JSON to this path.
    #[arg(long)]
    pub report: Option<PathBuf>,
    /// Print the sewing plan as JSON.
    #[arg(long)]
    pub json: bool,
}

/// Arguments for `muslin design-to-mesh`.
#[derive(Debug, Args)]
pub struct DesignToMeshArgs {
    /// Garment prompt, for example "pleated midi skirt in denim".
    pub prompt: Option<String>,
    /// Read a structured garment spec JSON file instead of a prompt.
    #[arg(long, conflicts_with_all = ["prompt", "sketch"])]
    pub spec: Option<PathBuf>,
    /// Trace an SVG or PNG sketch instead of a prompt.
    #[arg(long, conflicts_with_all = ["prompt", "spec"])]
    pub sketch: Option<PathBuf>,
    /// Output directory for pattern, result, report, renders, and meshes.
    #[arg(long, default_value = "muslin-design")]
    pub out_dir: PathBuf,
    /// Accept the design and run the simulation, critique loop, and exports.
    #[arg(long)]
    pub accept: bool,
    /// Overwrite existing files in the output directory.
    #[arg(long)]
    pub force: bool,
    /// Simulation time steps per run.
    #[arg(long)]
    pub steps: Option<usize>,
    /// Mesh target spacing in millimetres.
    #[arg(long)]
    pub spacing: Option<f64>,
    /// Solver substeps per step.
    #[arg(long)]
    pub substeps: Option<usize>,
    /// Solver constraint iterations per substep.
    #[arg(long, name = "solver-iterations")]
    pub solver_iterations: Option<usize>,
    /// Maximum automatic fit re-runs (0..=4).
    #[arg(long, default_value_t = 2)]
    pub fit_iterations: usize,
    /// Capture animation frames every N steps.
    #[arg(long, default_value_t = 0)]
    pub frames: usize,
    /// Avatar body size preset.
    #[arg(long, value_enum, default_value = "m")]
    pub body_size: BodySizeArg,
    /// Avatar pose preset.
    #[arg(long, value_enum, default_value = "a-pose")]
    pub body_pose: BodyPoseArg,
    /// Custom avatar height in centimetres (overrides the body size preset).
    #[arg(long)]
    pub height_cm: Option<f64>,
    /// Custom avatar chest circumference in centimetres.
    #[arg(long)]
    pub chest_cm: Option<f64>,
    /// Custom avatar waist circumference in centimetres.
    #[arg(long)]
    pub waist_cm: Option<f64>,
    /// Custom avatar hip circumference in centimetres.
    #[arg(long)]
    pub hip_cm: Option<f64>,
    /// Blend between two poses as FROM:TO:T, for example a-pose:t-pose:0.5.
    #[arg(long, value_name = "FROM:TO:T")]
    pub pose_blend: Option<String>,
    /// Per-piece fabric override as PIECE=FABRIC (repeatable).
    #[arg(long = "piece-fabric", value_name = "PIECE=FABRIC")]
    pub piece_fabrics: Vec<String>,
    /// Pressure integration mode.
    #[arg(long, value_enum)]
    pub pressure_mode: Option<PressureModeArg>,
    /// Constraint solver variant for evaluation.
    #[arg(long, value_enum)]
    pub solver: Option<SolverArg>,
    /// Longest sketch side in millimetres.
    #[arg(long)]
    pub target_mm: Option<f64>,
    /// Do not propose a mirrored back piece for a sketch.
    #[arg(long)]
    pub no_back: bool,
}

/// Shared options for `generate` and `generate-sketch`.
#[derive(Debug, Args)]
pub struct GeneratePipelineArgs {
    /// Output directory for pattern, preview, textures, meshes, and report.
    #[arg(long, default_value = "muslin-generate")]
    pub out_dir: PathBuf,
    /// Overwrite existing output files in the output directory.
    #[arg(long)]
    pub force: bool,
    /// Print the generation report as JSON instead of text.
    #[arg(long)]
    pub json: bool,
    /// Simulation time steps per fit iteration.
    #[arg(long)]
    pub steps: Option<usize>,
    /// Mesh target spacing in millimetres.
    #[arg(long)]
    pub spacing: Option<f64>,
    /// Solver substeps per step.
    #[arg(long)]
    pub substeps: Option<usize>,
    /// Solver constraint iterations per substep.
    #[arg(long, name = "solver-iterations")]
    pub solver_iterations: Option<usize>,
    /// Maximum automatic fit re-runs (0..=4).
    #[arg(long, default_value_t = 2)]
    pub fit_iterations: usize,
    /// Capture animation frames every N steps (0 disables).
    #[arg(long, default_value_t = 0)]
    pub frames: usize,
    /// Target quad edge length in millimetres for retopology.
    #[arg(long, default_value_t = 25.0)]
    pub retopo_edge: f64,
    /// Retopology mode: target-edge or field-aligned edge loops.
    #[arg(long, value_enum, default_value = "target-edge")]
    pub retopo_mode: RetopoModeArg,
    /// UV unwrap mode: seam-aware LSCM or legacy shelf.
    #[arg(long, value_enum, default_value = "seam-aware")]
    pub uv_mode: UvModeArg,
    /// Fabric-paint texture pattern: plain, stripes, checks, or denim_twill.
    #[arg(long, default_value = "plain")]
    pub texture_pattern: String,
    /// Base fabric colour as RRGGBB hex.
    #[arg(long, default_value = "566e94")]
    pub texture_color: String,
    /// Accent colour as RRGGBB hex for stripes, checks, and denim twill.
    #[arg(long, default_value = "e8e2d4")]
    pub texture_accent: String,
    /// Square texture size in pixels (64..=4096).
    #[arg(long, default_value_t = 1024)]
    pub texture_size: u32,
}

/// Arguments for `muslin generate`.
#[derive(Debug, Args)]
pub struct GenerateArgs {
    /// Garment prompt, for example "long sleeve wrap dress, relaxed fit, knee length, denim".
    pub prompt: Option<String>,
    /// Read a structured garment spec JSON file instead of a prompt.
    #[arg(long, conflicts_with = "prompt")]
    pub spec: Option<PathBuf>,
    /// Shared pipeline and export options.
    #[command(flatten)]
    pub pipeline: GeneratePipelineArgs,
}

/// Arguments for `muslin generate-sketch`.
#[derive(Debug, Args)]
pub struct GenerateSketchArgs {
    /// SVG or PNG sketch file (a clean line drawing; two contours are read as front and back).
    pub input: PathBuf,
    /// Longest sketch side in millimetres.
    #[arg(long)]
    pub target_mm: Option<f64>,
    /// Do not propose a mirrored back piece for a single-contour sketch.
    #[arg(long)]
    pub no_back: bool,
    /// Shared pipeline and export options.
    #[command(flatten)]
    pub pipeline: GeneratePipelineArgs,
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

/// Arguments for `muslin add-buttonhole`.
#[derive(Debug, Args)]
pub struct AddButtonholeArgs {
    /// Pattern file to edit.
    pub input: PathBuf,
    /// Buttonhole identifier.
    #[arg(long)]
    pub id: String,
    /// Display name (defaults to the id).
    #[arg(long)]
    pub name: Option<String>,
    /// Piece that owns the buttonhole.
    #[arg(long)]
    pub piece: String,
    /// Position X in pattern millimetres.
    #[arg(long)]
    pub x: f64,
    /// Position Y in pattern millimetres.
    #[arg(long)]
    pub y: f64,
    /// Rotation in degrees.
    #[arg(long, default_value_t = 0.0)]
    pub angle: f64,
    /// Buttonhole length in millimetres.
    #[arg(long, default_value_t = 22.0)]
    pub length: f64,
    /// Write to this path instead of overwriting the input.
    #[arg(long)]
    pub output: Option<PathBuf>,
}

/// Arguments for `muslin list-buttonholes`.
#[derive(Debug, Args)]
pub struct ListButtonholesArgs {
    /// Pattern file to read.
    pub input: PathBuf,
    /// Only show buttonholes on this piece.
    #[arg(long)]
    pub piece: Option<String>,
    /// Print the buttonholes as JSON.
    #[arg(long)]
    pub json: bool,
}

/// Arguments for `muslin remove-buttonhole`.
#[derive(Debug, Args)]
pub struct RemoveButtonholeArgs {
    /// Pattern file to edit.
    pub input: PathBuf,
    /// Buttonhole identifier.
    #[arg(long)]
    pub id: String,
    /// Write to this path instead of overwriting the input.
    #[arg(long)]
    pub output: Option<PathBuf>,
}

/// Arguments for `muslin fasten-button`.
#[derive(Debug, Args)]
pub struct FastenButtonArgs {
    /// Pattern file to edit.
    pub input: PathBuf,
    /// Button trim identifier.
    #[arg(long)]
    pub trim: String,
    /// Buttonhole identifier to fasten the button through.
    #[arg(long)]
    pub buttonhole: String,
    /// Write to this path instead of overwriting the input.
    #[arg(long)]
    pub output: Option<PathBuf>,
}

/// Arguments for `muslin unfasten-button`.
#[derive(Debug, Args)]
pub struct UnfastenButtonArgs {
    /// Pattern file to edit.
    pub input: PathBuf,
    /// Button trim identifier.
    #[arg(long)]
    pub trim: String,
    /// Write to this path instead of overwriting the input.
    #[arg(long)]
    pub output: Option<PathBuf>,
}

/// Arguments for `muslin set-zipper`.
#[derive(Debug, Args)]
pub struct SetZipperArgs {
    /// Pattern file to edit.
    pub input: PathBuf,
    /// Zipper trim identifier.
    #[arg(long)]
    pub trim: String,
    /// Opening fraction, 0 closed to 1 fully open.
    #[arg(long)]
    pub open: f64,
    /// Write to this path instead of overwriting the input.
    #[arg(long)]
    pub output: Option<PathBuf>,
}

/// Arguments for `muslin sew-block`.
#[derive(Debug, Args)]
pub struct SewBlockArgs {
    /// Pattern file to edit.
    pub input: PathBuf,
    /// Block piece identifier to sew.
    #[arg(long)]
    pub piece: String,
    /// Optional target piece identifier text, for example `shirt`.
    #[arg(long)]
    pub target: Option<String>,
    /// Write to this path instead of overwriting the input.
    #[arg(long)]
    pub output: Option<PathBuf>,
}

/// Arguments for `muslin unsew-block`.
#[derive(Debug, Args)]
pub struct UnsewBlockArgs {
    /// Pattern file to edit.
    pub input: PathBuf,
    /// Block piece identifier to unsew.
    #[arg(long)]
    pub piece: String,
    /// Write to this path instead of overwriting the input.
    #[arg(long)]
    pub output: Option<PathBuf>,
}

/// Arguments for `muslin sew-seams`.
#[derive(Debug, Args)]
pub struct SewSeamsArgs {
    /// Pattern file to edit.
    pub input: PathBuf,
    /// First piece identifier.
    #[arg(long)]
    pub piece_a: String,
    /// Seam line identifier on piece A.
    #[arg(long)]
    pub seam_a: String,
    /// Second piece identifier.
    #[arg(long)]
    pub piece_b: String,
    /// Seam line identifier on piece B.
    #[arg(long)]
    pub seam_b: String,
    /// Optional display name (defaults to `pieceA.seamA to pieceB.seamB`).
    #[arg(long)]
    pub name: Option<String>,
    /// Reverse seam B before pairing points.
    #[arg(long)]
    pub reverse_b: bool,
    /// Write to this path instead of overwriting the input.
    #[arg(long)]
    pub output: Option<PathBuf>,
}

/// Arguments for `muslin unsew-seams`.
#[derive(Debug, Args)]
pub struct UnsewSeamsArgs {
    /// Pattern file to edit.
    pub input: PathBuf,
    /// Sewing relation identifier to remove.
    #[arg(long)]
    pub id: String,
    /// Write to this path instead of overwriting the input.
    #[arg(long)]
    pub output: Option<PathBuf>,
}

/// Arguments for `muslin list-sewing`.
#[derive(Debug, Args)]
pub struct ListSewingArgs {
    /// Pattern file to read.
    pub input: PathBuf,
    /// Print as JSON.
    #[arg(long)]
    pub json: bool,
}

/// Arguments for `muslin rig`.
#[derive(Debug, Args)]
pub struct RigArgs {
    /// Rig subcommand.
    #[command(subcommand)]
    pub command: RigCommand,
}

/// Rig editing subcommands.
#[derive(Debug, Subcommand)]
pub enum RigCommand {
    /// List joints, IK handles, and clips.
    List(RigListArgs),
    /// Add a joint under an optional parent.
    AddJoint(RigAddJointArgs),
    /// Remove a joint and remap skin, clips, and handles.
    RemoveJoint(RigRemoveJointArgs),
    /// Move a joint to a new rest position.
    MoveJoint(RigMoveJointArgs),
    /// Rename a joint.
    RenameJoint(RigRenameJointArgs),
    /// Change a joint's parent.
    SetParent(RigSetParentArgs),
    /// Add an IK handle on a limb.
    AddIk(RigAddIkArgs),
    /// Solve an IK handle and write the pose into a clip.
    SolveIk(RigSolveIkArgs),
    /// Retarget a clip from another rig by joint names.
    Retarget(RigRetargetArgs),
}

/// Arguments for `muslin rig list`.
#[derive(Debug, Args)]
pub struct RigListArgs {
    /// Result JSON with an embedded rig, or a rig JSON file.
    pub input: PathBuf,
    /// Print as JSON.
    #[arg(long)]
    pub json: bool,
}

/// Arguments for `muslin rig add-joint`.
#[derive(Debug, Args)]
pub struct RigAddJointArgs {
    /// Result JSON or rig JSON.
    pub input: PathBuf,
    /// New joint name.
    #[arg(long)]
    pub name: String,
    /// Parent joint index (defaults to a root joint).
    #[arg(long)]
    pub parent: Option<usize>,
    /// Rest X in metres.
    #[arg(long, allow_hyphen_values = true)]
    pub x: f64,
    /// Rest Y in metres.
    #[arg(long, allow_hyphen_values = true)]
    pub y: f64,
    /// Rest Z in metres.
    #[arg(long, default_value_t = 0.0, allow_hyphen_values = true)]
    pub z: f64,
    /// Write to this path instead of overwriting the input.
    #[arg(long)]
    pub output: Option<PathBuf>,
}

/// Arguments for `muslin rig remove-joint`.
#[derive(Debug, Args)]
pub struct RigRemoveJointArgs {
    /// Result JSON or rig JSON.
    pub input: PathBuf,
    /// Joint name or index.
    #[arg(long)]
    pub joint: String,
    /// Write to this path instead of overwriting the input.
    #[arg(long)]
    pub output: Option<PathBuf>,
}

/// Arguments for `muslin rig move-joint`.
#[derive(Debug, Args)]
pub struct RigMoveJointArgs {
    /// Result JSON or rig JSON.
    pub input: PathBuf,
    /// Joint name or index.
    #[arg(long)]
    pub joint: String,
    /// New X in metres.
    #[arg(long, allow_hyphen_values = true)]
    pub x: f64,
    /// New Y in metres.
    #[arg(long, allow_hyphen_values = true)]
    pub y: f64,
    /// New Z in metres.
    #[arg(long, allow_hyphen_values = true)]
    pub z: f64,
    /// Write to this path instead of overwriting the input.
    #[arg(long)]
    pub output: Option<PathBuf>,
}

/// Arguments for `muslin rig rename-joint`.
#[derive(Debug, Args)]
pub struct RigRenameJointArgs {
    /// Result JSON or rig JSON.
    pub input: PathBuf,
    /// Joint name or index.
    #[arg(long)]
    pub joint: String,
    /// New name.
    #[arg(long)]
    pub name: String,
    /// Write to this path instead of overwriting the input.
    #[arg(long)]
    pub output: Option<PathBuf>,
}

/// Arguments for `muslin rig set-parent`.
#[derive(Debug, Args)]
pub struct RigSetParentArgs {
    /// Result JSON or rig JSON.
    pub input: PathBuf,
    /// Joint name or index.
    #[arg(long)]
    pub joint: String,
    /// New parent joint index.
    #[arg(long, conflicts_with = "root")]
    pub parent: Option<usize>,
    /// Make the joint a root.
    #[arg(long, conflicts_with = "parent")]
    pub root: bool,
    /// Write to this path instead of overwriting the input.
    #[arg(long)]
    pub output: Option<PathBuf>,
}

/// Arguments for `muslin rig add-ik`.
#[derive(Debug, Args)]
pub struct RigAddIkArgs {
    /// Result JSON or rig JSON.
    pub input: PathBuf,
    /// Handle id.
    #[arg(long)]
    pub id: String,
    /// End joint name or index.
    #[arg(long)]
    pub joint: String,
    /// Target X in metres.
    #[arg(long, allow_hyphen_values = true)]
    pub x: f64,
    /// Target Y in metres.
    #[arg(long, allow_hyphen_values = true)]
    pub y: f64,
    /// Target Z in metres.
    #[arg(long, allow_hyphen_values = true)]
    pub z: f64,
    /// Optional first joint of the IK chain.
    #[arg(long)]
    pub chain_root: Option<usize>,
    /// Write to this path instead of overwriting the input.
    #[arg(long)]
    pub output: Option<PathBuf>,
}

/// Arguments for `muslin rig solve-ik`.
#[derive(Debug, Args)]
pub struct RigSolveIkArgs {
    /// Result JSON or rig JSON.
    pub input: PathBuf,
    /// IK handle id.
    #[arg(long)]
    pub id: String,
    /// Clip to write (defaults to the first clip, or `ik`).
    #[arg(long)]
    pub clip: Option<String>,
    /// Write to this path instead of overwriting the input.
    #[arg(long)]
    pub output: Option<PathBuf>,
}

/// Arguments for `muslin rig retarget`.
#[derive(Debug, Args)]
pub struct RigRetargetArgs {
    /// Target result JSON or rig JSON.
    pub input: PathBuf,
    /// Source result JSON or rig JSON to take the clip from.
    #[arg(long)]
    pub source: PathBuf,
    /// Source clip name.
    #[arg(long)]
    pub clip: String,
    /// New clip name on the target (defaults to the source clip name).
    #[arg(long)]
    pub name: Option<String>,
    /// Write to this path instead of overwriting the input.
    #[arg(long)]
    pub output: Option<PathBuf>,
}

/// Arguments for `muslin export-rig`.
#[derive(Debug, Args)]
pub struct ExportRigArgs {
    /// Simulation result JSON previously written with `--rig-animation`.
    pub input: PathBuf,
    /// Output glTF path.
    #[arg(long)]
    pub gltf: Option<PathBuf>,
    /// Output binary glTF (.glb) path.
    #[arg(long)]
    pub glb: Option<PathBuf>,
    /// Output rig JSON path.
    #[arg(long)]
    pub json: Option<PathBuf>,
}

/// Arguments for `muslin import-pattern`.
#[derive(Debug, Args)]
pub struct ImportPatternArgs {
    /// Source SVG or DXF pattern file.
    pub input: PathBuf,
    /// Destination .muslin pattern file. Prints the report only when omitted.
    #[arg(short, long)]
    pub output: Option<PathBuf>,
    /// Pattern name override.
    #[arg(long)]
    pub name: Option<String>,
    /// Extra scale multiplier applied after the file's own unit conversion.
    #[arg(long, default_value_t = 1.0)]
    pub scale: f64,
    /// Collision layer assigned to imported pieces.
    #[arg(long, default_value_t = 0)]
    pub layer: i32,
    /// Do not create seam lines and sewing relations from matching piece edges.
    #[arg(long)]
    pub no_sew: bool,
    /// Print the import report as JSON.
    #[arg(long)]
    pub json: bool,
}

/// Arguments for `muslin grade`.
#[derive(Debug, Args)]
pub struct GradeArgs {
    /// Grading subcommand.
    #[command(subcommand)]
    pub command: GradeCommand,
}

/// Grading subcommands.
#[derive(Debug, Subcommand)]
pub enum GradeCommand {
    /// Print the size measurement table (bust, waist, hip, shoulder, back length).
    Table(GradeTableArgs),
    /// Print per-size grading rules and scale factors from a base size.
    Rules(GradeRulesArgs),
    /// Grade a pattern from a base size to a target size and save it.
    Apply(GradeApplyArgs),
    /// Build a graded nest with one copy per size and save it.
    Nest(GradeNestArgs),
}

/// Arguments for `muslin grade table`.
#[derive(Debug, Args)]
pub struct GradeTableArgs {
    /// Print the table as JSON.
    #[arg(long)]
    pub json: bool,
}

/// Arguments for `muslin grade rules`.
#[derive(Debug, Args)]
pub struct GradeRulesArgs {
    /// Base size the pattern is drafted for.
    #[arg(long, value_enum, default_value_t = GradeSizeArg::M)]
    pub base: GradeSizeArg,
    /// Print the rules as JSON.
    #[arg(long)]
    pub json: bool,
}

/// Arguments for `muslin grade apply`.
#[derive(Debug, Args)]
pub struct GradeApplyArgs {
    /// Pattern file to grade.
    pub input: PathBuf,
    /// Base size the pattern is drafted for.
    #[arg(long, value_enum, default_value_t = GradeSizeArg::M)]
    pub base: GradeSizeArg,
    /// Target size to grade to.
    #[arg(long, value_enum)]
    pub size: GradeSizeArg,
    /// Output pattern path (default: `<stem>-<size>.muslin` beside the input).
    #[arg(long)]
    pub output: Option<PathBuf>,
    /// Print the result as JSON.
    #[arg(long)]
    pub json: bool,
}

/// Arguments for `muslin grade nest`.
#[derive(Debug, Args)]
pub struct GradeNestArgs {
    /// Pattern file to grade.
    pub input: PathBuf,
    /// Base size the pattern is drafted for.
    #[arg(long, value_enum, default_value_t = GradeSizeArg::M)]
    pub base: GradeSizeArg,
    /// Comma-separated target sizes (default: xs,s,m,l,xl,xxl).
    #[arg(long)]
    pub sizes: Option<String>,
    /// Gap between size nests in millimetres.
    #[arg(long, default_value_t = 50.0)]
    pub spacing: f64,
    /// Output pattern path (default: `<stem>-nest.muslin` beside the input).
    #[arg(long)]
    pub output: Option<PathBuf>,
    /// Print the result as JSON.
    #[arg(long)]
    pub json: bool,
}

/// Size label accepted on the command line for grading.
#[derive(Clone, Copy, Debug, PartialEq, Eq, ValueEnum)]
pub enum GradeSizeArg {
    #[value(name = "xs")]
    Xs,
    S,
    M,
    L,
    #[value(name = "xl")]
    Xl,
    #[value(name = "xxl")]
    Xxl,
}

impl From<GradeSizeArg> for muslin_core::GradeSize {
    fn from(value: GradeSizeArg) -> Self {
        match value {
            GradeSizeArg::Xs => muslin_core::GradeSize::Xs,
            GradeSizeArg::S => muslin_core::GradeSize::S,
            GradeSizeArg::M => muslin_core::GradeSize::M,
            GradeSizeArg::L => muslin_core::GradeSize::L,
            GradeSizeArg::Xl => muslin_core::GradeSize::Xl,
            GradeSizeArg::Xxl => muslin_core::GradeSize::Xxl,
        }
    }
}

/// Arguments for `muslin export-pattern`.
#[derive(Debug, Args)]
pub struct ExportPatternArgs {
    /// Pattern file to export.
    pub input: PathBuf,
    /// Output path; `.svg` or `.dxf` picks the format.
    #[arg(short, long)]
    pub output: PathBuf,
}

/// Manual UV edit actions.
#[derive(Clone, Copy, Debug, PartialEq, Eq, ValueEnum)]
pub enum UvEditActionArg {
    #[value(name = "mark-seam")]
    MarkSeam,
    #[value(name = "unmark-seam")]
    UnmarkSeam,
    Islands,
    #[value(name = "move-island")]
    MoveIsland,
    #[value(name = "rotate-island")]
    RotateIsland,
    #[value(name = "scale-island")]
    ScaleIsland,
    Repack,
    Overlap,
    Undo,
    Redo,
}

impl UvEditActionArg {
    /// Stable action name.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::MarkSeam => "mark-seam",
            Self::UnmarkSeam => "unmark-seam",
            Self::Islands => "islands",
            Self::MoveIsland => "move-island",
            Self::RotateIsland => "rotate-island",
            Self::ScaleIsland => "scale-island",
            Self::Repack => "repack",
            Self::Overlap => "overlap",
            Self::Undo => "undo",
            Self::Redo => "redo",
        }
    }
}

/// Notch kind option for the notch commands.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, ValueEnum)]
pub enum NotchKindArg {
    #[default]
    Single,
    Double,
    V,
}

impl From<NotchKindArg> for muslin_core::NotchKind {
    fn from(value: NotchKindArg) -> Self {
        match value {
            NotchKindArg::Single => muslin_core::NotchKind::Single,
            NotchKindArg::Double => muslin_core::NotchKind::Double,
            NotchKindArg::V => muslin_core::NotchKind::V,
        }
    }
}

/// Arguments for `muslin uv-edit`.
#[derive(Debug, Args)]
pub struct UvEditArgs {
    /// Pattern `.muslin` file to simulate and edit. The UV edit state is saved inside it.
    pub input: PathBuf,
    /// Action to run on the manual UV edit document.
    #[arg(long, value_enum)]
    pub action: UvEditActionArg,
    /// First vertex index for mark-seam / unmark-seam.
    #[arg(long)]
    pub a: Option<u32>,
    /// Second vertex index for mark-seam / unmark-seam.
    #[arg(long)]
    pub b: Option<u32>,
    /// Island index for move-island / rotate-island / scale-island.
    #[arg(long)]
    pub island: Option<usize>,
    /// X offset in UV units for move-island.
    #[arg(long, default_value_t = 0.0, allow_hyphen_values = true)]
    pub dx: f64,
    /// Y offset in UV units for move-island.
    #[arg(long, default_value_t = 0.0, allow_hyphen_values = true)]
    pub dy: f64,
    /// Rotation in degrees for rotate-island.
    #[arg(long, allow_hyphen_values = true)]
    pub degrees: Option<f64>,
    /// Scale factor for scale-island.
    #[arg(long)]
    pub factor: Option<f64>,
    /// Simulation time steps for the mesh the seams refer to.
    #[arg(long, default_value_t = 40)]
    pub steps: usize,
    /// Mesh spacing in millimetres for the mesh the seams refer to.
    #[arg(long, default_value_t = 45.0)]
    pub spacing: f64,
    /// Solver substeps per step for the mesh the seams refer to.
    #[arg(long, default_value_t = 1)]
    pub substeps: usize,
    /// Constraint iterations per substep for the mesh the seams refer to.
    #[arg(long, default_value_t = 5)]
    pub iterations: usize,
    /// Simulate without the avatar mannequin.
    #[arg(long)]
    pub no_avatar: bool,
    /// Do not save the pattern file back after the edit.
    #[arg(long)]
    pub no_save: bool,
    /// Also write the standalone UV edit document JSON to this path.
    #[arg(long)]
    pub state_out: Option<PathBuf>,
}

/// Arguments for `muslin add-notch`.
#[derive(Debug, Args)]
pub struct AddNotchArgs {
    /// Pattern file to edit.
    pub input: PathBuf,
    /// Piece that owns the notch.
    #[arg(long)]
    pub piece: String,
    /// Outline segment id the notch sits on.
    #[arg(long)]
    pub segment: String,
    /// Position along the segment in [0, 1] measured by arc length.
    #[arg(long)]
    pub t: f64,
    /// Notch shape.
    #[arg(long, value_enum, default_value_t = NotchKindArg::Single)]
    pub kind: NotchKindArg,
    /// Slit depth into the piece in millimetres.
    #[arg(long, default_value_t = 8.0)]
    pub depth: f64,
    /// Optional matching label.
    #[arg(long)]
    pub label: Option<String>,
    /// Optional notch id (default `notch-N`).
    #[arg(long)]
    pub id: Option<String>,
    /// Write the edited pattern here instead of overwriting the input.
    #[arg(short, long)]
    pub output: Option<PathBuf>,
}

/// Arguments for `muslin set-notch`.
#[derive(Debug, Args)]
pub struct SetNotchArgs {
    /// Pattern file to edit.
    pub input: PathBuf,
    /// Notch id to change.
    #[arg(long)]
    pub id: String,
    /// New outline segment id.
    #[arg(long)]
    pub segment: Option<String>,
    /// New position along the segment in [0, 1].
    #[arg(long)]
    pub t: Option<f64>,
    /// New notch shape.
    #[arg(long, value_enum)]
    pub kind: Option<NotchKindArg>,
    /// New slit depth in millimetres.
    #[arg(long)]
    pub depth: Option<f64>,
    /// New matching label.
    #[arg(long)]
    pub label: Option<String>,
    /// Write the edited pattern here instead of overwriting the input.
    #[arg(short, long)]
    pub output: Option<PathBuf>,
}

/// Arguments for `muslin remove-notch`.
#[derive(Debug, Args)]
pub struct RemoveNotchArgs {
    /// Pattern file to edit.
    pub input: PathBuf,
    /// Notch id to remove.
    #[arg(long)]
    pub id: String,
    /// Write the edited pattern here instead of overwriting the input.
    #[arg(short, long)]
    pub output: Option<PathBuf>,
}

/// Arguments for `muslin list-notches`.
#[derive(Debug, Args)]
pub struct ListNotchesArgs {
    /// Pattern file to read.
    pub input: PathBuf,
    /// Print the marking summary as JSON.
    #[arg(long)]
    pub json: bool,
}

/// Arguments for `muslin set-seam-allowance`.
#[derive(Debug, Args)]
pub struct SetSeamAllowanceArgs {
    /// Pattern file to edit.
    pub input: PathBuf,
    /// Piece to change.
    #[arg(long)]
    pub piece: String,
    /// Outline segment id for a per-edge rule; omit for the whole piece.
    #[arg(long)]
    pub segment: Option<String>,
    /// Seam allowance in millimetres (0 removes the rule).
    #[arg(long, allow_hyphen_values = true)]
    pub mm: f64,
    /// Write the edited pattern here instead of overwriting the input.
    #[arg(short, long)]
    pub output: Option<PathBuf>,
}

/// Arguments for `muslin list-seam-allowances`.
#[derive(Debug, Args)]
pub struct ListSeamAllowancesArgs {
    /// Pattern file to read.
    pub input: PathBuf,
    /// Print the marking summary as JSON.
    #[arg(long)]
    pub json: bool,
}

/// Arguments for `muslin retopologize`.
#[derive(Debug, Args)]
pub struct RetopologizeArgs {
    /// Pattern file to simulate and retopologise.
    pub input: PathBuf,
    /// Retopology mode: target-edge or field-aligned edge loops.
    #[arg(long, value_enum, default_value = "field-aligned")]
    pub mode: RetopoModeArg,
    /// Target quad edge length in millimetres.
    #[arg(long, default_value_t = 25.0)]
    pub target_edge_mm: f64,
    /// Simulation time steps.
    #[arg(long, default_value_t = 40)]
    pub steps: usize,
    /// Mesh spacing in millimetres.
    #[arg(long, default_value_t = 45.0)]
    pub spacing: f64,
    /// Solver substeps per step.
    #[arg(long, default_value_t = 1)]
    pub substeps: usize,
    /// Constraint iterations per substep.
    #[arg(long, default_value_t = 5)]
    pub iterations: usize,
    /// Simulate without the avatar mannequin.
    #[arg(long)]
    pub no_avatar: bool,
    /// UV layout method for the output mesh.
    #[arg(long, value_enum, default_value = "seam-aware")]
    pub uv_mode: UvModeArg,
    /// Write a quad OBJ of the retopologised mesh here.
    #[arg(short, long)]
    pub out: Option<PathBuf>,
    /// Print the metrics as JSON.
    #[arg(long)]
    pub json: bool,
}

/// Shared retime options for motion commands.
#[derive(Debug, Args, Clone)]
pub struct MotionRetimeArgs {
    /// Playback speed multiplier (2.0 is twice as fast).
    #[arg(long)]
    pub speed: Option<f64>,
    /// Source start offset in seconds.
    #[arg(long)]
    pub start: Option<f64>,
    /// Output duration in seconds (default: remaining source time / speed).
    #[arg(long)]
    pub duration: Option<f64>,
    /// Output sampling rate in frames per second.
    #[arg(long)]
    pub fps: Option<f64>,
}

/// Arguments for `muslin import-motion`.
#[derive(Debug, Args)]
pub struct ImportMotionArgs {
    /// BVH or ASCII FBX motion file.
    pub input: PathBuf,
    /// Clip name override (default: file stem).
    #[arg(long)]
    pub name: Option<String>,
    /// Retime options.
    #[command(flatten)]
    pub retime: MotionRetimeArgs,
    /// Result JSON whose rig receives the retimed clip.
    #[arg(long)]
    pub rig_result: Option<PathBuf>,
    /// Write the updated result here instead of overwriting --rig-result.
    #[arg(long)]
    pub rig_output: Option<PathBuf>,
    /// Clip name on the rig (default: clip name).
    #[arg(long)]
    pub clip_name: Option<String>,
    /// Save the retimed motion clip JSON to this path.
    #[arg(long)]
    pub output: Option<PathBuf>,
    /// Print the result as JSON.
    #[arg(long)]
    pub json: bool,
}

/// Arguments for `muslin retime-motion`.
#[derive(Debug, Args)]
pub struct RetimeMotionArgs {
    /// Source clip: BVH, FBX, or clipped motion JSON.
    pub input: PathBuf,
    /// Output motion clip JSON path.
    #[arg(short, long)]
    pub output: PathBuf,
    /// Retime options.
    #[command(flatten)]
    pub retime: MotionRetimeArgs,
    /// Print the result as JSON.
    #[arg(long)]
    pub json: bool,
}

/// Arguments for `muslin blend-motion`.
#[derive(Debug, Args)]
pub struct BlendMotionArgs {
    /// First clip: BVH, FBX, or motion JSON.
    pub a: PathBuf,
    /// Second clip: BVH, FBX, or motion JSON.
    pub b: PathBuf,
    /// Blend weight from 0 (clip A) to 1 (clip B).
    #[arg(long, default_value_t = 0.5)]
    pub weight: f64,
    /// Output clip name (default: `a+b`).
    #[arg(long)]
    pub name: Option<String>,
    /// Output motion clip JSON path.
    #[arg(short, long)]
    pub output: PathBuf,
    /// Print the result as JSON.
    #[arg(long)]
    pub json: bool,
}

/// Arguments for `muslin retarget-motion`.
#[derive(Debug, Args)]
pub struct RetargetMotionArgs {
    /// Source motion clip: BVH, FBX, or motion JSON.
    pub input: PathBuf,
    /// Result JSON whose rig receives the retimed clip.
    #[arg(long)]
    pub rig_result: PathBuf,
    /// Write the updated result here instead of overwriting --rig-result.
    #[arg(long)]
    pub rig_output: Option<PathBuf>,
    /// Clip name on the rig (default: clip name).
    #[arg(long)]
    pub clip_name: Option<String>,
    /// Retime options.
    #[command(flatten)]
    pub retime: MotionRetimeArgs,
    /// Print the result as JSON.
    #[arg(long)]
    pub json: bool,
}

/// Arguments for `muslin bench`.
#[derive(Debug, Args)]
pub struct BenchArgs {
    /// Number of measured runs per scene.
    #[arg(long, default_value_t = 3)]
    pub runs: usize,
    /// Write the benchmark report JSON to this path.
    #[arg(long)]
    pub json: Option<PathBuf>,
    /// Write the markdown table to this path.
    #[arg(long)]
    pub markdown: Option<PathBuf>,
    /// Print the report JSON instead of the table.
    #[arg(long)]
    pub json_stdout: bool,
}
